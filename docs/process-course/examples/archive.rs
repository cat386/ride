use process_monitor::{OperatingSystem, Source, parse};
use std::{fs, io, io::Write};

fn main() -> io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    match args.as_slice() {
        [_, mode, path] if mode == "save" => {
            let rows = OperatingSystem.snapshot()?;
            let mut text = String::new();
            for row in rows {
                let kib = row.memory_kib.map(|n| n.to_string()).unwrap_or_else(|| "-".into());
                text.push_str(&format!("{} {kib} {}\n", row.pid, row.name));
            }
            // Каждый файл представляет отдельный момент наблюдения.
            // create_new защищает предыдущий снимок от случайной перезаписи.
            fs::OpenOptions::new().write(true).create_new(true).open(path)?.write_all(text.as_bytes())?;
        }
        [_, mode, path] if mode == "read" => {
            for row in parse(&fs::read_to_string(path)?)? {
                println!("{}", row.line());
            }
        }
        _ => return Err(io::Error::other("Ожидается save или read и путь к файлу")),
    }
    Ok(())
}
