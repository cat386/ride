use std::io;

fn label(title: &str) -> String {
    format!("[ ] {title}")
}

fn main() -> io::Result<()> {
    loop {
        println!("Название задачи (пустая строка — выход):");
        let mut input = String::new();
        io::stdin().read_line(&mut input)?;
        let title = input.trim();
        if title.is_empty() {
            break;
        }
        println!("{}", label(title));
    }
    Ok(())
}
