//! Диспетчер команд меню и горячих клавиш.

mod build;
mod deps;
mod editor;
mod files;
mod imports;
mod notes;
mod project;
mod quick_search;
mod search;
mod tree;
mod ui;

pub(super) use search::SearchTask;
pub(super) use notes::NotesTask;

use imports::*;

impl Ide {
    /// Обработать команду. `true` — команда наша.
    pub(super) fn command(&mut self, app: &mut Program, c: u16, info: &Info) -> bool {
        self.remember_editor(app);
        if self.git_command(app, c) {
            return true;
        }
        if self.command_project(app, c, info)
            || self.command_files(app, c, info)
            || self.command_editor(app, c, info)
            || self.debug_command(app, c)
            || self.command_build(app, c)
            || self.command_ui(app, c)
        {
            return true;
        }
        false
    }
}
