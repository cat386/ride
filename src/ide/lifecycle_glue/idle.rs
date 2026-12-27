//! Цикл простоя: сборка, Git, LSP, синхронизация UI.

use super::imports::*;

impl Ide {
    /// Работа в простое: фоновые задачи, сверка с диском, LSP, обновление окон.
    pub(in crate::ide) fn idle(&mut self, app: &mut Program) {
        self.remember_editor(app);
        MenuClock::sync(app);
        self.sync_layout(app);
        self.poll_job(app);
        self.poll_metadata(app);
        self.poll_git(app);
        self.poll_search(app);
        self.collect_fmt_errors(app);
        self.check_disk(app, false);
        self.sync_breakpoints(app);
        self.poll_debugger(app);
        self.lsp_idle(app);
        self.sync_windows(app);
        self.update_problems(app);
        self.update_commands(app);
    }
}
