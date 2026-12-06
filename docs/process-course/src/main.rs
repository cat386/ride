use process_monitor::{OperatingSystem, Source};
use std::{io, sync::mpsc, thread, time::Duration};
use tvision::*;

type Snapshot = io::Result<Vec<process_monitor::Process>>;

struct Monitor {
    inbox: mpsc::Receiver<Snapshot>,
    list: ViewId,
    pids: Vec<u32>,
}

impl AppHandler for Monitor {
    fn idle(&mut self, app: &mut Program) {
        // Интерфейс никогда не ждёт завершения команды ОС.
        let Ok(snapshot) = self.inbox.try_recv() else { return };
        let Some(list) = app.find_mut::<ListBox>(self.list) else { return };
        let selected = self.pids.get(list.focused).copied();
        match snapshot {
            Ok(rows) => {
                self.pids = rows.iter().map(|p| p.pid).collect();
                let lines = rows.iter().map(|p| p.line()).collect();
                list.set_items(lines);
                // Процесс может исчезнуть или переместиться при сортировке.
                if let Some(index) = self.pids.iter().position(|pid| Some(*pid) == selected) {
                    list.focus_item(index);
                }
            }
            Err(error) => {
                self.pids.clear();
                list.set_items(vec![format!("Ошибка опроса: {error}")]);
            }
        }
    }
}

fn main() -> io::Result<()> {
    let status = vec![StatusDef::all(vec![StatusItem::new("~Alt-X~ Выход", kb::ALT_X, cm::QUIT)])];
    let mut app = Program::with_terminal(None, Some(status))?;
    let mut window = Window::new(Rect::new(0, 0, 78, 21), "Процессы   |   PID   ·   Память, МиБ   ·   Имя", 1);
    window.flags &= !wf::CLOSE;
    let scrollbar = window.standard_scroll_bar(true);
    let mut list = ListBox::new(window.interior(), 1, Some(scrollbar));
    list.vs.grow_mode = gf::GROW_HI_X | gf::GROW_HI_Y;
    list.set_items(vec!["Получение списка процессов…".into()]);
    let list = window.add(list);
    app.insert_window(window);
    // Ограниченная очередь удерживает расход памяти постоянным при медленном экране.
    let (outbox, inbox) = mpsc::sync_channel(1);
    thread::spawn(move || {
        while outbox.send(OperatingSystem.snapshot()).is_ok() {
            thread::sleep(Duration::from_secs(1));
        }
    });
    app.run(&mut Monitor { inbox, list, pids: Vec::new() });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use process_monitor::parse;
    use tvision::platform::HeadlessBackend;

    #[test]
    fn refresh_replaces_exited_processes_and_keeps_selection() {
        let mut app = Program::new(Box::new(HeadlessBackend::new(80, 25)), None, None);
        let mut window = Window::new(Rect::new(0, 0, 70, 20), "Процессы", 1);
        let list = window.add(ListBox::new(window.interior(), 1, None));
        app.insert_window(window);
        let (tx, inbox) = mpsc::channel();
        let mut monitor = Monitor { inbox, list, pids: Vec::new() };
        tx.send(parse("1 300 Первый\n2 200 Второй")).unwrap();
        monitor.idle(&mut app);
        app.find_mut::<ListBox>(list).unwrap().focus_item(1);
        tx.send(parse("2 400 Второй\n3 100 Новый")).unwrap();
        monitor.idle(&mut app);
        assert_eq!(monitor.pids, [2, 3]);
        assert_eq!(app.find_mut::<ListBox>(list).unwrap().focused, 0);
    }
}
