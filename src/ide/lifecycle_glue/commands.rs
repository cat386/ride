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
        for c in [CM_CHECK, CM_BUILD, CM_RUN, CM_TEST, CM_TEST_HERE, CM_TEST_AGAIN, CM_CLEAN, CM_BUILD_OPTS] {
            set(app, c, has_p && !running);
        }
        set(app, CM_DEBUG, has_p && !running && self.debug_session.is_none());
        let stopped = self.debug_session.as_ref().is_some_and(|session| session.can_step());
        for command in [CM_DEBUG_CONTINUE, CM_DEBUG_NEXT, CM_DEBUG_STEP_IN, CM_DEBUG_STEP_OUT] {
            set(app, command, stopped);
        }
        set(app, CM_DEBUG_WINDOW, has_p);
        set(app, CM_DEBUG_PAUSE, self.debug_session.as_ref().is_some_and(|session| session.can_pause()));
        let stoppable = self.debug_session.as_ref().is_some_and(|session| session.state != crate::dap::State::Closing);
        set(app, CM_DEBUG_STOP, stoppable);
        set(app, CM_TEST_RESULTS, has_p);
        set(app, CM_BUILD_WINDOW, has_p || self.build_progress.is_some());
        set(app, CM_SHOW_SEARCH_RESULTS, has_p);
        set(app, CM_FOCUS_EDITOR, app.desktop().group.children.iter().any(|view| view.as_any().is::<CodeWindow>()));
        set(app, CM_TEST_FAILED, !running && self.test_run.as_ref().is_some_and(|run| run.can_retry()));
        set(app, CM_STOP, running || self.metadata.command.is_some());
        set(app, CM_CANCEL_SEARCH, self.search.is_some());
        for c in [CM_CLOSE_PROJECT, CM_FIND_FILES, CM_REPLACE_FILES, CM_GOTO_FILE, CM_DEPENDENCIES, CM_PROJECT_NOTES] {
            set(app, c, has_p);
        }
        let code = Self::current_window(app).map(|id| app.find::<CodeWindow>(id).is_some()).unwrap_or(false);
        set(app, CM_GOTO, code);
        set(app, CM_TOGGLE_FOLD, code);
        set(app, CM_FOLD_ALL, code);
        set(app, CM_UNFOLD_ALL, code);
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
        let search_source =
            self.search_results.and_then(|id| app.find::<crate::toolwins::SearchResultsWindow>(id)).is_some_and(|window| window.can_open_source());
        let test_source =
            self.test_results.and_then(|id| app.find::<crate::toolwins::TestResultsWindow>(id)).is_some_and(|window| window.can_open_source());
        crate::ide::menu::sync_status_hints(app, stopped, stoppable, search_source, test_source);
    }
}
