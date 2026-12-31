//! Ограниченный обмен DAP по stdin/stdout. Интерфейс не ждёт трубы или процесса.

use crate::i18n::tr;
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    path::Path,
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    time::Duration,
};

use crate::{
    json::{self, Json},
    runner::process::ProcessTree,
};

const MAX_MESSAGE: u64 = 8 * 1024 * 1024;

pub(super) enum Input {
    Message(Json),
    Stderr(String),
    Closed(String),
}

pub(super) struct Transport {
    output: SyncSender<String>,
    input: Receiver<Input>,
    stop: mpsc::Sender<()>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Transport {
    #[cfg(test)]
    pub fn mock() -> (Self, Receiver<String>, SyncSender<Input>) {
        let (output, outgoing) = mpsc::sync_channel(128);
        let (incoming, input) = mpsc::sync_channel(256);
        let (stop, _) = mpsc::channel();
        (Self { output, input, stop, worker: None }, outgoing, incoming)
    }

    pub fn spawn(program: &str, dir: &Path) -> Result<Self, String> {
        let mut command = Command::new(program);
        command.current_dir(dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        // ProcessTree закрывает не только адаптер, но и его дочерние процессы:
        // иначе lldb-dap мог остаться живым после остановки сессии.
        let (mut child, tree) = ProcessTree::spawn(&mut command)
            .map_err(|e| crate::ui_format!("Не удалось запустить {program}: {e}. Укажите путь к lldb-dap в параметрах среды.", "Couldn't start {program}: {e}. Set the path to lldb-dap in Settings."))?;
        let (output, outgoing) = mpsc::sync_channel::<String>(128);
        let (incoming, input) = mpsc::sync_channel(256);
        let mut stdin = child.stdin.take().expect("piped stdin");
        let mut stdout = BufReader::new(child.stdout.take().expect("piped stdout"));
        let mut stderr = BufReader::new(child.stderr.take().expect("piped stderr"));
        let errors = incoming.clone();
        std::thread::spawn(move || {
            while let Ok(body) = outgoing.recv() {
                if let Err(e) = write!(stdin, "Content-Length: {}\r\n\r\n{body}", body.len()).and_then(|_| stdin.flush()) {
                    let _ = errors.send(Input::Closed(crate::ui_format!("Запись в адаптер DAP: {e}", "Writing to the DAP adapter: {e}")));
                    break;
                }
            }
        });
        let messages = incoming.clone();
        std::thread::spawn(move || loop {
            match read_message(&mut stdout) {
                Ok(message) => {
                    if messages.send(Input::Message(message)).is_err() {
                        break;
                    }
                }
                Err(error) => {
                    let _ = messages.send(Input::Closed(crate::ui_format!("Адаптер DAP закрыл соединение: {error}", "The DAP adapter closed the connection: {error}")));
                    break;
                }
            }
        });
        std::thread::spawn(move || {
            let mut chunk = [0; 4096];
            while let Ok(n) = stderr.read(&mut chunk) {
                if n == 0 || incoming.send(Input::Stderr(String::from_utf8_lossy(&chunk[..n]).into_owned())).is_err() {
                    break;
                }
            }
        });
        let (stop, halt) = mpsc::channel();
        let worker = std::thread::spawn(move || loop {
            match halt.recv_timeout(Duration::from_millis(100)) {
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if child.try_wait().is_ok_and(|status| status.is_some()) {
                        let _ = tree.terminate(&mut child);
                        break;
                    }
                }
                _ => {
                    let _ = tree.terminate(&mut child);
                    let _ = child.wait();
                    break;
                }
            }
        });
        Ok(Self { output, input, stop, worker: Some(worker) })
    }

    pub fn stop_and_wait(&mut self) {
        let _ = self.stop.send(());
        if let Some(worker) = self.worker.take() {
            let start = std::time::Instant::now();
            while !worker.is_finished() && start.elapsed() < Duration::from_millis(500) {
                std::thread::sleep(Duration::from_millis(10));
            }
            if worker.is_finished() {
                let _ = worker.join();
            }
        }
    }

    pub fn send(&self, message: Json) -> Result<(), String> {
        self.output.try_send(message.to_compact()).map_err(|e| {
            crate::ui_format!(
                "Ошибка отправки в адаптер DAP: {}", "Couldn't send a request to the DAP adapter: {}",
                match e {
                    mpsc::TrySendError::Full(_) => tr("очередь заполнена", "queue full"),
                    mpsc::TrySendError::Disconnected(_) => tr("канал закрыт", "channel closed"),
                }
            )
        })
    }

    pub fn next(&self) -> Option<Input> {
        match self.input.try_recv() {
            Ok(input) => Some(input),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Input::Closed(tr("Адаптер DAP завершился.", "The DAP adapter exited.").into())),
        }
    }
}

impl Drop for Transport {
    fn drop(&mut self) {
        let _ = self.stop.send(());
    }
}

fn read_message(reader: &mut impl BufRead) -> io::Result<Json> {
    let invalid = |message| io::Error::new(io::ErrorKind::InvalidData, message);
    let mut length: Option<u64> = None;
    let mut remaining = 8192;
    loop {
        let mut line = Vec::new();
        let size = reader.take(remaining).read_until(b'\n', &mut line)? as u64;
        if size == 0 {
            return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
        }
        remaining -= size;
        if !line.ends_with(b"\n") || remaining == 0 {
            return Err(invalid(tr("заголовок DAP превышает допустимый размер", "DAP header exceeds the size limit")));
        }
        let line = std::str::from_utf8(&line).map_err(|_| invalid(tr("некорректный заголовок DAP", "invalid DAP header")))?.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((key, value)) = line.split_once(':') {
            if key.eq_ignore_ascii_case("Content-Length") {
                if length.is_some() {
                    return Err(invalid(tr("повторный Content-Length", "duplicate Content-Length")));
                }
                length = value.trim().parse().ok().filter(|n| (1..=MAX_MESSAGE).contains(n));
                if length.is_none() {
                    return Err(invalid(tr("некорректный размер сообщения DAP", "invalid DAP message length")));
                }
            }
        }
    }
    let mut body = vec![0; length.ok_or_else(|| invalid(tr("нет Content-Length", "missing Content-Length")))? as usize];
    reader.read_exact(&mut body)?;
    let body = std::str::from_utf8(&body).map_err(|_| invalid(tr("некорректный UTF-8 в DAP", "invalid UTF-8 in DAP")))?;
    json::parse(body).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dap_frames_use_byte_lengths_and_reject_oversized_input() {
        let body = r#"{"type":"event","event":"строка"}"#;
        let input = format!("Content-Length: {}\r\n\r\n{body}Content-Length: 2\r\n\r\n{{}}", body.len());
        let mut input = input.as_bytes();
        assert_eq!(read_message(&mut input).unwrap().str("event"), "строка");
        assert_eq!(read_message(&mut input).unwrap(), Json::Obj(vec![]));
        assert!(read_message(&mut &b"Content-Length: 999999999\r\n\r\n"[..]).is_err());
    }
}
