//! Цикл простоя: сборка, Git, LSP, синхронизация UI.

use super::imports::*;

impl Ide {
    /// Работа в простое: фоновые задачи, сверка с диском, LSP, обновление окон.
    pub(in crate::ide) fn idle(&mut self, app: &mut Program) {
        self.remember_editor(app);
        MenuClock::sync(app);
        self.sync_layout(app);
        if Self::current_window(app).and_then(|id| app.find_mut::<CodeWindow>(id)).is_some_and(CodeWindow::poll_folds) {
            app.request_redraw();
        }
        self.sync_fold_settings(app);
        self.poll_job(app);
        self.refresh_build_window(app);
        self.poll_metadata(app);
        self.poll_git(app);
        self.poll_search(app);
        self.poll_project_notes(app);
        self.collect_fmt_errors(app);
        self.check_disk(app, false);
        self.sync_breakpoints(app);
        self.poll_debugger(app);
        self.lsp_idle(app);
        self.sync_windows(app);
        self.update_problems(app);
        self.update_commands(app);
        let files = self
            .open_files(app)
            .into_iter()
            .map(|file| crate::file_selector::SelectorFile { id: file.id, name: file.name, path: file.path, modified: file.modified })
            .collect::<Vec<_>>();
        let active = Self::current_window(app).filter(|id| app.find::<CodeWindow>(*id).is_some()).or_else(|| files.first().map(|file| file.id));
        MenuClock::set_open_files(app, files, active);
    }
}
