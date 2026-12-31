//! Форматирование исходного кода Rust программой rustfmt.
//!
//! Текст подаётся rustfmt через stdin, результат читается из stdout —
//! файл на диске не трогается (его потом сохраняет редактор). rustfmt
//! запускается в каталоге файла, поэтому находит `rustfmt.toml` /
//! `.rustfmt.toml` проекта; редакция языка берётся из ближайшего
//! `Cargo.toml` (иначе 2021).

use crate::i18n::tr;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::runner::process::ProcessTree;

const FORMAT_TIMEOUT: Duration = Duration::from_secs(10);

/// Редакция Rust из ближайшего (вверх по каталогам) `Cargo.toml`.
pub fn edition_for(file: &Path) -> String {
    let mut dir = file.parent();
    while let Some(d) = dir {
        if let Ok(t) = std::fs::read_to_string(d.join("Cargo.toml")) {
            for line in t.lines() {
                let l = line.trim();
                if let Some(rest) = l.strip_prefix("edition") {
                    let v = rest.trim_start().trim_start_matches('=').trim().trim_matches('"');
                    if !v.is_empty() && v.chars().all(|c| c.is_ascii_digit()) {
                        return v.to_string();
                    }
                }
            }
            return "2021".into();
        }
        dir = d.parent();
    }
    "2021".into()
}

/// Отформатировать текст `src` файла `file` командой `cmd` (обычно `rustfmt`).
/// Ошибка — текст rustfmt (например, синтаксическая ошибка в коде).
pub fn format(src: &str, file: &Path, cmd: &str) -> Result<String, String> {
    format_cancellable(src, file, cmd, &AtomicBool::new(false))
}

pub(crate) fn format_cancellable(src: &str, file: &Path, cmd: &str, cancelled: &AtomicBool) -> Result<String, String> {
    let mut parts = cmd.split_whitespace();
    let prog = parts.next().ok_or(tr("не задана программа форматирования", "no formatter configured"))?;
    let dir = file.parent().filter(|d| d.is_dir()).map(|d| d.to_path_buf()).unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
    let mut command = Command::new(prog);
    command.args(parts).args(["--edition", &edition_for(file), "--emit", "stdout", "--quiet"]).current_dir(dir);
    run_formatter(command, src, cancelled, FORMAT_TIMEOUT)
}

fn read_stream(mut stream: impl Read + Send + 'static) -> std::thread::JoinHandle<std::io::Result<String>> {
    std::thread::spawn(move || {
        let mut text = String::new();
        stream.read_to_string(&mut text)?;
        Ok(text)
    })
}

fn run_formatter(mut command: Command, src: &str, cancelled: &AtomicBool, timeout: Duration) -> Result<String, String> {
    if cancelled.load(Ordering::Relaxed) {
        return Err(tr("форматирование отменено", "formatting canceled").into());
    }
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let (mut child, tree) = ProcessTree::spawn(&mut command).map_err(|e| crate::ui_format!("не удалось запустить {:?}: {e}", "couldn't start {:?}: {e}", command.get_program()))?;
    let mut stdin = child.stdin.take().expect("stdin is piped");
    let input = src.to_string();
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let stdout = read_stream(child.stdout.take().expect("stdout is piped"));
    let stderr = read_stream(child.stderr.take().expect("stderr is piped"));
    let started = Instant::now();
    let status = loop {
        let stopped = cancelled.load(Ordering::Relaxed);
        if stopped || started.elapsed() >= timeout {
            let reason = if stopped {
                tr("форматирование отменено", "formatting canceled").into()
            } else {
                crate::ui_format!("форматтер не завершился за {} с", "formatter did not finish within {} s", timeout.as_secs_f32())
            };
            if let Err(e) = tree.terminate(&mut child) {
                return Err(crate::ui_format!("{reason}. Не удалось остановить форматтер: {e}", "{reason}. Couldn't stop formatter: {e}"));
            }
            let _ = child.wait();
            return Err(reason);
        }
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            if writer.is_finished() && stdout.is_finished() && stderr.is_finished() {
                break status;
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let out = stdout.join().map_err(|_| tr("сбой чтения stdout", "couldn't read stdout"))?.map_err(|e| e.to_string())?;
    let err = stderr.join().map_err(|_| tr("сбой чтения stderr", "couldn't read stderr"))?.map_err(|e| e.to_string())?;
    // При ошибке rustfmt мог закрыть stdin раньше времени. Сначала
    // показываем его диагностику, а ошибку записи учитываем при успехе.
    let written = writer.join().map_err(|_| tr("сбой записи stdin", "couldn't write stdin"))?;
    if status.success() {
        written.map_err(|e| e.to_string())?;
    }
    if !status.success() || out.is_empty() && !src.trim().is_empty() {
        let msg = err.lines().filter(|l| !l.trim().is_empty()).take(6).collect::<Vec<_>>().join("\n");
        return Err(if msg.is_empty() { crate::ui_format!("rustfmt завершился с кодом {:?}", "rustfmt exited with code {:?}", status.code()) } else { msg });
    }
    Ok(same_newlines(src, out))
}

/// Переводы строк результата — как у исходного текста. rustfmt по
/// умолчанию (`newline_style = "Auto"`) для текста без переводов строк или
/// с одними `\n` на Windows пишет `\r\n`, а редактор держит `\n`: без
/// этого каждое сохранение «меняло» весь файл.
fn same_newlines(src: &str, out: String) -> String {
    if src.contains("\r\n") || !out.contains('\r') {
        out
    } else {
        out.replace("\r\n", "\n")
    }
}

#[cfg(test)]
mod tests;
