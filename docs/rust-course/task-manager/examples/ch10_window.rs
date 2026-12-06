use std::io;
use task_manager::store::{FileStore, TaskStore};
use task_manager::tasks::Task;
use tvision::*;

fn main() -> io::Result<()> {
    let tasks = FileStore("tasks.tsv".into()).load()?;
    let status = vec![StatusDef::all(vec![StatusItem::new("~Alt-X~ Выход", kb::ALT_X, cm::QUIT)])];
    let mut program = Program::with_terminal(None, Some(status))?;
    let mut window = Window::new(Rect::new(1, 1, 63, 18), "Менеджер задач", 1);
    window.flags &= !wf::CLOSE;
    let scroll = window.standard_scroll_bar(true);
    let mut list = ListBox::new(window.interior(), 1, Some(scroll));
    list.set_items(tasks.iter().map(Task::line).collect());
    window.add(list);
    program.insert_window(window);
    program.run(&mut program::NoHandler);
    Ok(())
}
