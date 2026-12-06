use std::io;
use task_manager::store::{FileStore, TaskStore};
use task_manager::tasks;

fn main() -> io::Result<()> {
    let mut store = FileStore("tasks.tsv".into());
    let mut list = store.load()?;
    if let Some(title) = std::env::args().nth(1) {
        tasks::add(&mut list, &title).map_err(io::Error::other)?;
        store.save(&list)?;
    }
    for task in list {
        println!("{}", task.line());
    }
    Ok(())
}
