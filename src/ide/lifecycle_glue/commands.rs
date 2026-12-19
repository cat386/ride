//! Доступность пунктов меню в зависимости от состояния.

use super::imports::*;

impl Ide {
    /// Включить или выключить команды меню по состоянию: открыт ли проект, идёт
    /// ли сборка, запущен ли LSP.
    pub(in crate::ide) fn update_commands(&self, app: &mut Program) {
        let has_p = self.project.is_some();
        let running = self.job.is_some();
        let set = |app: &mut Program, c: u16, on: bool| {
            if on {
                app.enable_command(c)
            } else {
                app.disable_command(c)
            }
        };
        for c in [CM_CHECK, CM_BUILD, CM_RUN, CM_DEBUG, CM_TEST, CM_TEST_HERE, CM_TEST_AGAIN, CM_CLEAN, CM_BUILD_OPTS] {
            set(app, c, has_p && !running);
        }
        set(app, CM_STOP, running);
        set(app, CM_CANCEL_SEARCH, self.search.is_some());
        for c in [CM_CLOSE_PROJECT, CM_FIND_FILES, CM_REPLACE_FILES, CM_GOTO_FILE, CM_DEPENDENCIES] {
            set(app, c, has_p);
        }
        let code = Self::current_window(app).map(|id| app.find::<CodeWindow>(id).is_some()).unwrap_or(false);
        set(app, CM_GOTO, code);
        for c in [CM_COMPLETE, CM_GOTO_DEF, CM_FIND_REFS, CM_CODE_ACTIONS, CM_SYMBOL_FILE, CM_RENAME] {
            set(app, c, code && self.any_lsp());
        }
        // Команды дерева проекта — по выбранному узлу (серые в его меню).
        let node = self.project_win.and_then(|id| app.find::<ProjectWindow>(id)).and_then(|w| w.current_data()).filter(|_| has_p).unwrap_or_default();
        crate::toolwins::set_tree_commands(&mut app.ctx, &node);
        set(app, CM_NAV_BACK, !self.lsp_state.nav.is_empty());
        set(app, CM_DIAGNOSTICS, self.any_lsp());
        set(app, CM_SYMBOL_PROJECT, self.lsp.is_some());
        let locs = self.messages.and_then(|id| app.find::<MessagesWindow>(id)).map(|m| m.entries.iter().any(|e| e.loc.is_some())).unwrap_or(false);
        set(app, CM_NEXT_ERR, locs);
        set(app, CM_PREV_ERR, locs);
    }
}
