use std::io;
use task_manager::tasks::{self, Task, TaskError};

fn change(tasks: &mut Vec<Task>, command: &str, id: u64) -> Result<(), TaskError> {
    if command == "done" { tasks::toggle(tasks, id) } else { tasks::delete(tasks, id) }
}

fn main() -> io::Result<()> {
    let mut tasks = Vec::new();
    println!("Команды: add НАЗВАНИЕ, list, done НОМЕР, del НОМЕР, quit");
    for line in io::stdin().lines() {
        let line = line?;
        let (command, argument) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
        let result = match command {
            "add" => tasks::add(&mut tasks, argument).map(|_| ()),
            "list" => {
                for task in &tasks {
                    println!("{}", task.line());
                }
                Ok(())
            }
            "done" | "del" => {
                let Ok(id) = argument.trim().parse::<u64>() else {
                    println!("Введите целый положительный номер задачи");
                    continue;
                };
                change(&mut tasks, command, id)
            }
            "quit" => break,
            _ => {
                println!("Неизвестная команда");
                continue;
            }
        };
        if let Err(error) = result {
            println!("{error}");
        }
    }
    Ok(())
}
