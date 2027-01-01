//! Команды редактора кода и LSP.

use super::imports::*;

impl Ide {
    /// Команды поиска и LSP: найти и заменить в файлах, перейти к файлу или
    /// символу, переименовать, сигнатура, дополнение.
    /// `false` — команда не из этой группы.
    pub(in crate::ide::commands_glue) fn command_editor(&mut self, app: &mut Program, c: u16, info: &Info) -> bool {
        match c {
            CM_TOGGLE_FOLD => {
                if let Some(window) = Self::current_window(app).and_then(|id| app.find_mut::<CodeWindow>(id)) {
                    let line = window.editor().fe.editor.cursor().line;
                    if window.toggle_fold(line, true) {
                        app.request_redraw();
                    }
                }
                true
            }
            CM_FOLD_ALL | CM_UNFOLD_ALL => {
                if let Some(window) = Self::current_window(app).and_then(|id| app.find_mut::<CodeWindow>(id)) {
                    if window.set_all_folds(c == CM_FOLD_ALL) {
                        app.request_redraw();
                    }
                }
                true
            }
            CM_CANCEL_SEARCH => {
                self.cancel_file_search(app);
                true
            }
            CM_SEARCH_READY => {
                self.poll_search(app);
                true
            }
            CM_DEBUG_FRAME => {
                if let Info::Id(list) = info {
                    self.goto_debug_frame(app, *list);
                }
                true
            }
            CM_TEST_GOTO => {
                if let Info::Id(list) = info {
                    self.goto_test_result(app, *list);
                }
                true
            }
            CM_SEARCH_GOTO => {
                if let Info::Id(list) = info {
                    self.goto_search_result(app, *list);
                }
                true
            }
            CM_PROJECT_NOTE_GOTO => {
                if let Info::Id(list) = info {
                    self.goto_project_note(app, *list);
                }
                true
            }
            CM_PROJECT_NOTES_READY => {
                self.poll_project_notes(app);
                true
            }
            CM_PROJECT_NOTES => {
                self.project_notes(app);
                true
            }
            CM_FIND_FILES => {
                self.find_in_files(app);
                true
            }
            CM_REPLACE_FILES => {
                self.replace_in_files(app);
                true
            }
            CM_GOTO_FILE => {
                self.quick_search(app, dialogs::SearchMode::Files);
                true
            }
            CM_SYMBOL_FILE => {
                self.lsp_file_symbols(app);
                true
            }
            CM_SYMBOL_PROJECT => {
                self.lsp_project_symbols(app);
                true
            }
            CM_RENAME => {
                self.lsp_rename(app);
                true
            }
            CM_SIGNATURE => {
                self.lsp_signature(app);
                true
            }
            CM_COMPLETE => {
                let quiet = matches!(&info, Info::Str(s) if s == crate::codeedit::AUTO_COMPLETE);
                let trigger = match info {
                    Info::Str(s) if !quiet => s.chars().last(),
                    _ => None,
                };
                self.lsp_complete(app, trigger, quiet);
                true
            }
            CM_GOTO_DEF => {
                self.lsp_goto_def(app);
                true
            }
            CM_FIND_REFS => {
                self.lsp_find_refs(app);
                true
            }
            CM_NAV_BACK => {
                self.nav_back(app);
                true
            }
            CM_DIAGNOSTICS => {
                self.list_diagnostics(app);
                true
            }
            CM_CODE_ACTIONS => {
                self.lsp_code_actions(app);
                true
            }
            CM_LSP_RESTART => {
                self.lsp_restart(app);
                true
            }
            CM_NEXT_ERR => {
                self.next_error(app, true);
                true
            }
            CM_PREV_ERR => {
                self.next_error(app, false);
                true
            }
            CM_MSG_GOTO => {
                let i = match info {
                    Info::Int(n) => *n as usize,
                    _ => self.messages.and_then(|id| app.find::<MessagesWindow>(id)).map(|m| m.focused()).unwrap_or(0),
                };
                self.goto_message(app, i);
                true
            }
            _ => false,
        }
    }
}
