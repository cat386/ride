//! Один снимок содержит процессы, видимые текущему пользователю ОС.
use std::{io, process::Command};

#[derive(Debug, PartialEq)]
pub struct Process {
    pub pid: u32,
    // При завершении процесса во время опроса ОС может не вернуть метрику.
    pub memory_kib: Option<u64>,
    pub name: String,
}

impl Process {
    pub fn line(&self) -> String {
        let memory = self.memory_kib.map(|kb| (kb / 1024).to_string()).unwrap_or_else(|| "—".into());
        format!("{:>8} {:>9}  {}", self.pid, memory, self.name)
    }
}

pub trait Source {
    fn snapshot(&self) -> io::Result<Vec<Process>>;
}

pub struct OperatingSystem;

impl Source for OperatingSystem {
    fn snapshot(&self) -> io::Result<Vec<Process>> {
        // Формируем три поля. Имя идёт последним, поскольку может содержать пробелы.
        #[cfg(windows)]
        let output = Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command",
            "[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); Get-Process | ForEach-Object { $m=$_.WorkingSet64; if ($null -eq $m) {$k='-'} else {$k=[long][Math]::Floor($m/1024)}; '{0} {1} {2}' -f $_.Id,$k,$_.ProcessName }"]).output()?;
        #[cfg(unix)]
        let output = Command::new("ps").env("LC_ALL", "C").args(["-A", "-o", "pid=", "-o", "rss=", "-o", "comm="]).output()?;
        if !output.status.success() {
            return Err(io::Error::other(String::from_utf8_lossy(&output.stderr).trim().to_owned()));
        }
        parse(&String::from_utf8_lossy(&output.stdout))
    }
}

pub fn parse(text: &str) -> io::Result<Vec<Process>> {
    let mut rows = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let bad = || io::Error::new(io::ErrorKind::InvalidData, format!("Ошибка формата в строке {}", index + 1));
        let (pid, rest) = line.split_once(char::is_whitespace).ok_or_else(bad)?;
        let (memory, name) = rest.trim_start().split_once(char::is_whitespace).ok_or_else(bad)?;
        let memory_kib = if memory == "-" { None } else { Some(memory.parse().map_err(|_| bad())?) };
        rows.push(Process {
            pid: pid.parse().map_err(|_| bad())?,
            memory_kib,
            name: name.trim().chars().map(|c| if c.is_control() { ' ' } else { c }).collect(),
        });
    }
    // При одинаковом потреблении памяти порядок строк определяется PID.
    rows.sort_by_key(|p| (std::cmp::Reverse(p.memory_kib), p.pid));
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spaces_missing_metric_and_order() {
        let rows = parse("  41   - Service A\n  7   2048 Window Server").unwrap();
        assert_eq!(rows[0].line().trim(), "7         2  Window Server");
        assert_eq!(rows[1].memory_kib, None);
    }
    #[test]
    fn malformed_snapshot_is_an_error() {
        assert!(parse("bad row").is_err());
    }
}
