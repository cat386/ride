//! Окно сообщений и переход к месту ошибки.

use super::imports::*;

impl Ide {
    /// Окно «Сообщения» (создаётся, если закрыто; фокус остаётся на прежнем окне).
    pub(in crate::ide) fn msgs<'a>(&mut self, app: &'a mut Program) -> &'a mut MessagesWindow {
        if !Self::alive(app, self.messages) {
            let current = Self::current_window(app);
            let l = self.layout(app);
            let id = dialogs::insert(app, MessagesWindow::new(l[1]));
            self.messages = Some(id);
            if let Some(current) = current.filter(|id| Self::is_compact(app) || Some(*id) != self.start_page) {
                app.focus(current);
            }
        }
        app.find_mut::<MessagesWindow>(self.messages.unwrap()).unwrap()
    }

    /// Вывести сведения в окно «Сообщения» (создаётся при необходимости).
    pub fn say(&mut self, app: &mut Program, text: &str) {
        self.msgs(app).info(text);
    }

    pub(in crate::ide) fn say_localized(&mut self, app: &mut Program, text: [String; 2]) {
        self.msgs(app).info_localized(text);
    }

    /// Окно ошибки по размеру текста: длинный путь не обрезается.
    pub(in crate::ide) fn error(app: &mut Program, text: &str) {
        // Текст окна сообщения — с 3-го столбца до w-2, со 2-й строки до h-3.
        let max_w = (app.desktop().group.vs.size.x - 2).clamp(40, 76);
        let widest = text.lines().map(tvision::text::str_width).max().unwrap_or(0) as i32;
        let w = (widest + 7).clamp(40, max_w);
        let inner = (w - 5).max(1);
        let rows: i32 = text.lines().map(|l| (tvision::text::str_width(l) as i32 + inner - 1).max(inner) / inner).sum();
        let h = (rows + 5).clamp(9, 20);
        let msg = format!("\x03{}", text.replace('\n', "\n\x03"));
        dialogs::message_box_rect(app, tvision::Rect::new(0, 0, w, h), &msg, mf::ERROR | mf::OK_BUTTON, true);
    }

    /// Окно-сообщение со сведениями и кнопкой OK.
    pub(in crate::ide) fn info_box(app: &mut Program, text: &str) {
        message_box(app, text, mf::INFORMATION | mf::OK_BUTTON);
    }

    /// Перейти к месту из строки сообщений `index`: открыть файл и поставить курсор.
    pub(in crate::ide) fn goto_message(&mut self, app: &mut Program, index: usize) {
        let Some(id) = self.messages else { return };
        let Some(e) = app.find::<MessagesWindow>(id).and_then(|m| m.entries.get(index).cloned()) else { return };
        let Some((f, l, c)) = e.loc else { return };
        let dir = self.base_dir().unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
        let path = resolve(&dir, &f);
        if !path.exists() {
            return Self::error(app, &crate::ui_format!("Файл не найден: {}", "File not found: {}", path.display()));
        }
        self.open_file(app, &path, Some((l, c)));
    }

    /// Следующее (`forward`) или предыдущее место в сообщениях (F8 / Shift+F8).
    pub(in crate::ide) fn next_error(&mut self, app: &mut Program, forward: bool) {
        let Some(id) = self.messages else { return };
        let Some(i) = app.find::<MessagesWindow>(id).and_then(|m| m.next_location(forward)) else { return };
        if let Some(m) = app.find_mut::<MessagesWindow>(id) {
            m.focus(i);
        }
        self.goto_message(app, i);
    }
}
