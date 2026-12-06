fn main() {
    let first_title: &str = "Установить Rust";
    let second_title = "Запустить первую программу";
    let first_done: bool = true;
    let second_done = false;
    let total: u32 = 2;
    let mut remaining = total;

    if first_done {
        remaining -= 1;
    }
    if second_done {
        remaining -= 1;
    }

    let first_mark = if first_done { "x" } else { " " };
    let second_mark = if second_done { "x" } else { " " };
    println!("Менеджер задач");
    println!("[{first_mark}] {first_title}");
    println!("[{second_mark}] {second_title}");
    println!("Осталось: {remaining} из {total}");
}
