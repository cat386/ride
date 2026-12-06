//! Окно сообщений и переход к месту ошибки.

use super::imports::*;

impl Ide {
    pub(in crate::ide) fn msgs<'a>(&mut self, app: &'a mut Program) -> &'a mut MessagesWindow {
        if !Self::alive(app, self.messages) {
            let current = Self::current_window(app);
            let l = self.layout(app);
            let id = dialogs::insert(app, MessagesWindow::new(l[1]));
            self.messages = Some(id);
            if let Some(current) = current.filter(|id| Some(*id) != self.start_page) {
                app.focus(current);
            }
        }
        app.find_mut::<MessagesWindow>(self.messages.unwrap()).unwrap()
    }

    pub fn say(&mut self, app: &mut Program, text: &str) {
        self.msgs(app).info(text);
    }

    pub(in crate::ide) fn error(app: &mut Program, text: &str) {
        message_box(app, &format!("\x03{}", text.replace('\n', "\n\x03")), mf::ERROR | mf::OK_BUTTON);
    }

    pub(in crate::ide) fn info_box(app: &mut Program, text: &str) {
        message_box(app, text, mf::INFORMATION | mf::OK_BUTTON);
    }

    pub(in crate::ide) fn goto_message(&mut self, app: &mut Program, index: usize) {
        let Some(id) = self.messages else { return };
        let Some(e) = app.find::<MessagesWindow>(id).and_then(|m| m.entries.get(index).cloned()) else { return };
        let Some((f, l, c)) = e.loc else { return };
        let dir = self.base_dir().unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
        let path = resolve(&dir, &f);
        if !path.exists() {
            return Self::error(app, &format!("Файл не найден: {}", path.display()));
        }
        self.open_file(app, &path, Some((l, c)));
    }

    pub(in crate::ide) fn next_error(&mut self, app: &mut Program, forward: bool) {
        let Some(id) = self.messages else { return };
        let Some(i) = app.find::<MessagesWindow>(id).and_then(|m| m.next_location(forward)) else { return };
        if let Some(m) = app.find_mut::<MessagesWindow>(id) {
            m.focus(i);
        }
        self.goto_message(app, i);
    }
}
