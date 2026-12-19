//! Запуск cargo в фоне: вывод построчно приходит через канал, среда
//! забирает его в простое и показывает в окне сообщений. Интерфейс при
//! этом не замирает, сборку можно остановить.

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
    rx: Receiver<JobMsg>,
    worker: Option<std::thread::JoinHandle<()>>,
    /// Описание («Сборка», «Проверка»…).
    pub what: String,
    /// Когда задача запущена (для времени в итоге).
    pub started: Instant,
    /// Что делать после успешной сборки.
    pub after: After,
    /// Процесс завершился (сообщение `Done` получено).
    pub finished: bool,
    /// Остановлена пользователем (итог — «остановлено», а не «с ошибками»).
    stopped: Arc<AtomicBool>,
}

/// Поток чтения вывода процесса: каждая строка (без `\r\n`, с заменой
/// неверного UTF-8) уходит в канал как `JobMsg::Line`.
fn pump<R: Read + Send + 'static>(r: R, tx: Sender<JobMsg>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut br = BufReader::new(r);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match br.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let s = String::from_utf8_lossy(&buf).trim_end_matches(['\r', '\n']).to_string();
                    if tx.send(JobMsg::Line(s)).is_err() {
                        break;
                    }
                }
            }
        }
    })
}

impl Job {
    /// Запустить `program args…` в каталоге `dir`.
    pub fn start(dir: &Path, program: &str, args: &[&str], what: &str, after: After) -> Result<Job, String> {
        let mut cmd = Command::new(program);
        cmd.args(args).current_dir(dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        // Цветной вывод в окно сообщений не нужен.
        cmd.env("CARGO_TERM_COLOR", "never");
        let (mut child, tree) = ProcessTree::spawn(&mut cmd).map_err(|e| format!("не удалось запустить «{}»: {}", program, e))?;
        let (tx, rx) = channel();
        let out = child.stdout.take().map(|o| pump(o, tx.clone()));
        let err = child.stderr.take().map(|e| pump(e, tx.clone()));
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
                            let _ = tx.send(JobMsg::Line(format!("Не удалось остановить процесс: {e}")));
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
                        let _ = tx.send(JobMsg::Line(format!("Не удалось дождаться процесса: {e}")));
                        break None;
                    }
                }
                std::thread::sleep(Duration::from_millis(30));
            };
            let _ = tx.send(JobMsg::Done(code));
        });
        Ok(Job { rx, worker: Some(worker), what: what.into(), started: Instant::now(), after, finished: false, stopped })
    }

    /// Забрать накопившийся вывод.
    pub fn poll(&mut self) -> Vec<JobMsg> {
        let mut v = Vec::new();
        if self.finished {
            return v;
        }
        while let Ok(m) = self.rx.try_recv() {
            if matches!(m, JobMsg::Done(_)) {
                self.finished = true;
                v.push(m);
                break;
            }
            v.push(m);
        }
        v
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
            println!("\n— Программа завершилась (код {}). Нажмите Enter, чтобы вернуться в RIDE…", code.map(|c| c.to_string()).unwrap_or("?".into()))
        }
        Err(e) => println!("\n— Не удалось запустить cargo: {}. Нажмите Enter…", e),
    }
    let mut s = String::new();
    let _ = std::io::stdin().read_line(&mut s);
    code
}

#[cfg(test)]
mod tests;
