//! Запуск cargo в фоне: вывод приходит порциями через канал, среда
//! забирает его в простое и показывает в окне сообщений. Интерфейс при
//! этом не замирает, сборку можно остановить.

use crate::i18n::tr;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub(crate) mod process;
use process::ProcessTree;

/// Что прислал фоновый процесс.
#[derive(Debug, Clone, PartialEq)]
pub enum JobMsg {
    /// Строка вывода (stdout или stderr).
    Line(String),
    /// Процесс завершился: код возврата (None — убит или не запустился).
    Done(Option<i32>),
}

enum JobBatch {
    Lines(Vec<String>),
    Done(Option<i32>),
}

/// Что делать после успешной сборки.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum After {
    /// Только сборка.
    Nothing,
    /// Запустить программу.
    Run,
    /// Запустить отладчик.
    Debug,
}

/// Фоновая задача cargo.
pub struct Job {
    rx: Receiver<JobBatch>,
    lines: std::vec::IntoIter<String>,
    worker: Option<std::thread::JoinHandle<()>>,
    /// Описание («Сборка», «Проверка»…).
    pub what: String,
    /// Когда задача запущена (для времени в итоге).
    pub started: Instant,
    /// Что делать после успешной сборки.
    pub after: After,
    /// Процесс завершился (сообщение `Done` получено).
    pub finished: bool,
    pub(crate) cargo_progress: bool,
    /// Остановлена пользователем (итог — «остановлено», а не «с ошибками»).
    stopped: Arc<AtomicBool>,
}

/// Поток чтения вывода процесса. Отправляет прочитанные строки до
/// следующего блокирующего чтения, чтобы редкий вывод не ждал заполнения пачки.
fn pump<R: Read + Send + 'static>(r: R, tx: Sender<JobBatch>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut br = BufReader::new(r);
        let mut buf = Vec::new();
        let mut lines = Vec::new();
        loop {
            buf.clear();
            match br.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let s = String::from_utf8_lossy(&buf).trim_end_matches(['\r', '\n']).to_string();
                    lines.push(s);
                    if (lines.len() >= 256 || !br.buffer().contains(&b'\n')) && tx.send(JobBatch::Lines(std::mem::take(&mut lines))).is_err() {
                        break;
                    }
                }
            }
        }
        if !lines.is_empty() {
            let _ = tx.send(JobBatch::Lines(lines));
        }
    })
}

const CARGO_PROGRESS_WIDTH: usize = 120;

fn pump_cargo_stderr(r: impl Read + Send + 'static, tx: Sender<JobBatch>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut reader = BufReader::new(r);
        let mut frame = Vec::new();
        while let Ok(bytes) = reader.fill_buf() {
            if bytes.is_empty() {
                break;
            }
            let end = bytes.iter().position(|&b| b == b'\r' || b == b'\n');
            let len = end.unwrap_or(bytes.len());
            frame.extend_from_slice(&bytes[..len]);
            reader.consume(len + usize::from(end.is_some()));
            // Cargo pads Building frames to the configured width minus two.
            // There may be no further stderr output until a long compile finishes.
            let padded = frame.len() >= CARGO_PROGRESS_WIDTH - 2 && frame.starts_with(b"    Building [");
            if (end.is_some() || padded) && !frame.is_empty() {
                let line = String::from_utf8_lossy(&frame).into_owned();
                if tx.send(JobBatch::Lines(vec![line])).is_err() {
                    return;
                }
                frame.clear();
            }
        }
        if !frame.is_empty() {
            let _ = tx.send(JobBatch::Lines(vec![String::from_utf8_lossy(&frame).into_owned()]));
        }
    })
}

impl Job {
    /// Запустить `program args…` в каталоге `dir`.
    pub fn start(dir: &Path, program: &str, args: &[&str], what: &str, after: After) -> Result<Job, String> {
        Self::start_job(dir, program, args, what, after, false, false)
    }

    pub(crate) fn start_build(dir: &Path, program: &str, args: &[&str], what: &str, after: After) -> Result<Job, String> {
        Self::start_job(dir, program, args, what, after, false, true)
    }

    pub(crate) fn start_test(dir: &Path, program: &str, args: &[&str]) -> Result<Job, String> {
        Self::start_job(dir, program, args, tr("Тесты", "Tests"), After::Nothing, true, false)
    }

    fn start_job(dir: &Path, program: &str, args: &[&str], what: &str, after: After, merged: bool, cargo_progress: bool) -> Result<Job, String> {
        let mut cmd = Command::new(program);
        cmd.args(args).current_dir(dir).stdin(Stdio::null());
        // Cargo пишет название цели в stderr, а libtest — результаты в stdout.
        let reader = if merged {
            let (reader, writer) = std::io::pipe().map_err(|e| e.to_string())?;
            cmd.stdout(writer.try_clone().map_err(|e| e.to_string())?).stderr(writer);
            Some(reader)
        } else {
            cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
            None
        };
        // Цветной вывод в окно сообщений не нужен.
        cmd.env("CARGO_TERM_COLOR", "never");
        if cargo_progress {
            cmd.env("CARGO_TERM_PROGRESS_WHEN", "always")
                .env("CARGO_TERM_PROGRESS_WIDTH", CARGO_PROGRESS_WIDTH.to_string())
                .env("CARGO_TERM_PROGRESS_TERM_INTEGRATION", "false");
        }
        let (mut child, tree) = ProcessTree::spawn(&mut cmd).map_err(|e| crate::ui_format!("не удалось запустить «{}»: {}", "couldn't start “{}”: {}", program, e))?;
        drop(cmd);
        let (tx, rx) = channel();
        let out = if let Some(reader) = reader { Some(pump(reader, tx.clone())) } else { child.stdout.take().map(|o| pump(o, tx.clone())) };
        let err = child.stderr.take().map(|e| {
            if cargo_progress {
                pump_cargo_stderr(e, tx.clone())
            } else {
                pump(e, tx.clone())
            }
        });
        let stopped = Arc::new(AtomicBool::new(false));
        let stop = stopped.clone();
        let worker = std::thread::spawn(move || {
            let code = loop {
                if stop.load(Ordering::Relaxed) {
                    match tree.terminate(&mut child) {
                        Ok(()) => {
                            let _ = child.wait();
                        }
                        Err(e) => {
                            stop.store(false, Ordering::Relaxed);
                            let _ = tx.send(JobBatch::Lines(vec![crate::ui_format!("Не удалось остановить процесс: {e}", "Couldn't stop process: {e}")]));
                        }
                    }
                    // Потомок может удерживать канал даже после выхода cargo.
                    // Подтверждение остановки не зависит от читателей.
                    break None;
                }
                match child.try_wait() {
                    Ok(Some(st)) if out.as_ref().is_none_or(|h| h.is_finished()) && err.as_ref().is_none_or(|h| h.is_finished()) => {
                        break st.code();
                    }
                    Ok(_) => {}
                    Err(e) => {
                        let _ = tx.send(JobBatch::Lines(vec![crate::ui_format!("Не удалось дождаться процесса: {e}", "Couldn't wait for process: {e}")]));
                        break None;
                    }
                }
                std::thread::sleep(Duration::from_millis(30));
            };
            let _ = tx.send(JobBatch::Done(code));
        });
        Ok(Job {
            rx,
            lines: Vec::new().into_iter(),
            worker: Some(worker),
            what: what.into(),
            started: Instant::now(),
            after,
            finished: false,
            cargo_progress,
            stopped,
        })
    }

    /// Забрать накопившийся вывод.
    pub fn poll(&mut self) -> Vec<JobMsg> {
        std::iter::from_fn(|| self.next_message()).collect()
    }

    /// Взять одну строку без ожидания, сохранив остаток порции до следующего вызова.
    pub(crate) fn next_message(&mut self) -> Option<JobMsg> {
        if self.finished {
            return None;
        }
        if let Some(line) = self.lines.next() {
            return Some(JobMsg::Line(line));
        }
        match self.rx.try_recv().ok()? {
            JobBatch::Lines(lines) => {
                self.lines = lines.into_iter();
                self.lines.next().map(JobMsg::Line)
            }
            JobBatch::Done(code) => {
                self.finished = true;
                Some(JobMsg::Done(code))
            }
        }
    }

    /// Остановить процесс.
    pub fn kill(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    /// При выходе дождаться отправки сигнала и завершения корневого процесса.
    pub(crate) fn stop_and_wait(&mut self) {
        self.kill();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }

    /// Была ли задача остановлена через [`Job::kill`].
    pub fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }

    /// Дождаться завершения (для тестов): весь вывод.
    pub fn wait_all(&mut self, timeout: Duration) -> Vec<JobMsg> {
        let t0 = Instant::now();
        let mut all = Vec::new();
        while !self.finished && t0.elapsed() < timeout {
            all.extend(self.poll());
            std::thread::sleep(Duration::from_millis(10));
        }
        all.extend(self.poll());
        all
    }
}

/// Запустить программу проекта в терминале (среда в это время скрыта):
/// `cargo run`, затем «нажмите Enter». Возвращает код завершения.
pub fn run_foreground(dir: &Path, cargo: &str, extra: &[&str]) -> Option<i32> {
    let mut args = vec!["run", "-q"];
    args.extend_from_slice(extra);
    let st = Command::new(cargo).args(&args).current_dir(dir).status();
    let code = st.as_ref().ok().and_then(|s| s.code());
    match &st {
        Ok(_) => {
            println!("{}", crate::ui_format!("\n— Программа завершилась (код {}). Нажмите Enter, чтобы вернуться в RIDE…", "\n— Program exited (code {}). Press Enter to return to RIDE…", code.map(|c| c.to_string()).unwrap_or("?".into())))
        }
        Err(e) => println!("{}", crate::ui_format!("\n— Не удалось запустить cargo: {}. Нажмите Enter…", "\n— Couldn't start Cargo: {}. Press Enter…", e)),
    }
    let mut s = String::new();
    let _ = std::io::stdin().read_line(&mut s);
    code
}

#[cfg(test)]
mod tests;
