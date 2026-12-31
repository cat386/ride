//! Окна инструментов, справка, раскладка.

use super::imports::*;

impl Ide {
    /// Команды интерфейса: палитра команд, окна, справка, параметры.
    /// `false` — команда не из этой группы.
    pub(in crate::ide::commands_glue) fn command_ui(&mut self, app: &mut Program, c: u16) -> bool {
        match c {
            cm::COMMAND_PALETTE => {
                self.quick_search(app, dialogs::SearchMode::Commands);
                true
            }
            CM_GOTO_OPEN_WINDOW => {
                self.goto_open_window(app);
                true
            }
            CM_FOCUS_EDITOR => {
                self.focus_editor(app);
                true
            }
            CM_SHOW_SEARCH_RESULTS => {
                self.show_search_results(app);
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
                        Self::error(app, &crate::ui_format!("Файл не найден: {}", "File not found: {}", p.path.display()));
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
