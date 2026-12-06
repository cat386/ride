use process_monitor::{Process, parse};
use std::io;

// Срез разрешает читать таблицу, не забирая её у вызывающего кода.
fn largest(rows: &[Process]) -> Option<&Process> {
    rows.iter().filter(|row| row.memory_kib.is_some()).max_by_key(|row| row.memory_kib)
}

fn main() -> io::Result<()> {
    let rows = parse("42 12288 Редактор\n7 2048 Часы")?;
    if let Some(row) = largest(&rows) {
        println!("Больше всего памяти: {}", row.line());
    }
    println!("Строк в снимке: {}", rows.len());
    Ok(())
}
