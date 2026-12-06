//! Окна инструментов, справка, раскладка.

use super::imports::*;

impl Ide {
    /// Команды интерфейса: палитра команд, окна, справка, параметры.
    /// `false` — команда не из этой группы.
    pub(in crate::ide::commands_glue) fn command_ui(&mut self, app: &mut Program, c: u16) -> bool {
        match c {
            cm::COMMAND_PALETTE => {
                self.command_palette(app);
                true
            }
            CM_GOTO_OPEN_WINDOW => {
                self.goto_open_window(app);
                true
            }
            CM_SHOW_PROJECT | CM_SHOW_MESSAGES => {
                self.ensure_tools(app);
                let id = if c == CM_SHOW_PROJECT { self.project_win } else { self.messages };
                if let Some(id) = id {
                    app.focus(id);
                }
                true
            }
            CM_SHOW_PROBLEMS => {
                self.show_problems(app);
                true
            }
            CM_PROB_GOTO => {
                let p = self.problems.and_then(|id| app.find::<ProblemsWindow>(id)).and_then(|w| w.current().cloned());
                if let Some(p) = p {
                    if !p.path.exists() {
                        Self::error(app, &format!("Файл не найден: {}", p.path.display()));
                        return true;
                    }
                    self.open_file(app, &p.path, Some((p.line, p.col)));
                }
                true
            }
            CM_LAYOUT => {
                self.apply_layout(app);
                true
            }
            CM_OPTIONS => {
                self.options(app);
                true
            }
            CM_ABOUT => {
                Self::about(app);
                true
            }
            CM_KEYS => {
                self.show_help(app, HC_KEYS);
                true
            }
            cm::HELP => {
                let ctx = app.help_ctx();
                self.show_help(app, ctx);
                true
            }
            _ => false,
        }
    }
}

impl Ide {
    /// Палитра команд (Ctrl+F10): все доступные сейчас команды меню и строки
    /// состояния с клавишами; набор фильтрует (буквы по порядку, другая
    /// раскладка тоже подходит), Enter выполняет. Окно — как остальные
    /// диалоги среды (без тени), поэтому не библиотечное `open`.
    fn command_palette(&mut self, app: &mut Program) {
        let commands = tvision::CommandPalette::collect(app);
        let screen = app.desktop().group.vs.size;
        let (w, h) = (64.min(screen.x - 4).max(30), 20.min(screen.y - 2).max(8));
        let x = (screen.x - w) / 2;
        let mut d = tvision::Dialog::new(tvision::Rect::new(x, 1, x + w, 1 + h), "Палитра команд");
        let id = d.add(tvision::CommandPalette::new(tvision::Rect::new(1, 1, w - 1, h - 1), commands));
        let (code, d) = dialogs::exec(app, d);
        let chosen = d.win.group.find::<tvision::CommandPalette>(id).and_then(|p| p.selected()).map(|c| c.command);
        if let (cm::OK, Some(c)) = (code, chosen) {
            app.put_event(Event::command_event(c));
        }
    }
}
