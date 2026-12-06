use std::io;
use task_manager::store::{FileStore, TaskStore};
use task_manager::tasks::{self, Task};
use tvision::*;

const ADD: u16 = 100;
const TOGGLE: u16 = 101;
const DELETE: u16 = 102;

struct App<S> {
    store: S,
    tasks: Vec<Task>,
    list: ViewId,
}

fn status() -> Vec<StatusDef> {
    vec![StatusDef::all(vec![
        StatusItem::new("~Ins~ Добавить", kb::key(Key::Ins), ADD),
        StatusItem::new("~F4~ Статус", kb::f(4), TOGGLE),
        StatusItem::new("~Del~ Удалить", kb::key(Key::Del), DELETE),
        StatusItem::new("~Alt-X~ Выход", kb::ALT_X, cm::QUIT),
    ])]
}

fn insert_list(program: &mut Program, tasks: &[Task]) -> ViewId {
    let mut window = Window::new(Rect::new(1, 1, 63, 18), "Менеджер задач", 1);
    window.flags &= !wf::CLOSE;
    let scrollbar = window.standard_scroll_bar(true);
    let mut list = ListBox::new(window.interior(), 1, Some(scrollbar));
    list.vs.grow_mode = gf::GROW_HI_X | gf::GROW_HI_Y;
    list.set_items(tasks.iter().map(Task::line).collect());
    let id = window.add(list);
    program.insert_window(window);
    id
}

impl<S: TaskStore> AppHandler for App<S> {
    fn handle_event(&mut self, program: &mut Program, event: &mut Event) {
        let Some(command @ (ADD | TOGGLE | DELETE)) = event.command() else {
            return;
        };
        event.clear();
        let Some(selected) = program.find_mut::<ListBox>(self.list).map(|list| list.focused) else {
            return;
        };
        let mut updated = self.tasks.clone();
        let mut focus = selected;
        let result = match command {
            ADD => {
                let Some(title) = input_box(program, "Новая задача", "Название", "", 80) else {
                    return;
                };
                focus = updated.len();
                tasks::add(&mut updated, &title).map(|_| ())
            }
            _ => {
                let Some(task) = updated.get(selected) else { return };
                let id = task.id();
                if command == TOGGLE { tasks::toggle(&mut updated, id) } else { tasks::delete(&mut updated, id) }
            }
        };
        if let Err(error) = result {
            message_box(program, &error.to_string(), mf::ERROR | mf::OK_BUTTON);
            return;
        }
        if let Err(error) = self.store.save(&updated) {
            message_box(program, &format!("Ошибка сохранения: {error}"), mf::ERROR | mf::OK_BUTTON);
            return;
        }
        self.tasks = updated;
        if let Some(list) = program.find_mut::<ListBox>(self.list) {
            list.set_items(self.tasks.iter().map(Task::line).collect());
            if !self.tasks.is_empty() {
                list.focus_item(focus.min(self.tasks.len() - 1));
            }
        }
    }
}

fn main() -> io::Result<()> {
    let store = FileStore("tasks.tsv".into());
    let tasks = store.load().map_err(|error| io::Error::new(error.kind(), format!("Не удалось прочитать tasks.tsv: {error}")))?;
    locale::set_language(locale::Language::Ru);
    let mut program = Program::with_terminal(None, Some(status()))?;
    let list = insert_list(&mut program, &tasks);
    program.run(&mut App { store, tasks, list });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tvision::platform::HeadlessBackend;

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

    #[test]
    fn add_toggle_and_delete_through_ui() {
        let mut backend = HeadlessBackend::new(80, 25);
        backend.push_key(kb::key(Key::Ins));
        for c in "Купить хлеб".chars() {
            backend.push_key(KeyEvent::new(Key::Char(c), Mods::NONE));
        }
        backend.push_key(kb::ENTER);
        backend.push_key(kb::f(4));
        let mut program = Program::new(Box::new(backend), None, Some(status()));
        let list = insert_list(&mut program, &[]);
        let mut app = App { store: MemoryStore::default(), tasks: Vec::new(), list };
        program.pump(&mut app);
        assert_eq!(app.store.load().unwrap()[0].line(), "[x] 1. Купить хлеб");
        assert!(program.screen_text().contains("[x] 1. Купить хлеб"));

        program.put_event(Event::command_event(DELETE));
        program.pump(&mut app);
        assert!(app.store.load().unwrap().is_empty());
    }
}
