use std::io;
use task_manager::store::TaskStore;
use task_manager::tasks::{self, Task};

#[derive(Default)]
struct MemoryStore(Vec<Task>);

impl TaskStore for MemoryStore {
    fn load(&self) -> io::Result<Vec<Task>> {
        Ok(self.0.clone())
    }

    fn save(&mut self, tasks: &[Task]) -> io::Result<()> {
        self.0 = tasks.to_vec();
        Ok(())
    }
}

fn add_and_save<S: TaskStore>(store: &mut S, title: &str) -> io::Result<u64> {
    let mut list = store.load()?;
    let id = tasks::add(&mut list, title).map_err(io::Error::other)?;
    store.save(&list)?;
    Ok(id)
}

fn main() -> io::Result<()> {
    let mut store = MemoryStore::default();
    let id = add_and_save(&mut store, "Проверить хранилище")?;
    println!("Добавлена задача №{id}");
    for task in store.load()? {
        println!("{}", task.line());
    }
    Ok(())
}

#[test]
fn generic_function_saves_task() {
    let mut store = MemoryStore::default();
    assert_eq!(add_and_save(&mut store, "Тест").unwrap(), 1);
    assert_eq!(store.load().unwrap()[0].title(), "Тест");
}
