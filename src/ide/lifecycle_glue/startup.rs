//! Запуск и завершение среды.

use super::imports::*;

impl Ide {
    /// Начало работы: окна-инструменты, проект или файлы из командной строки.
    pub fn startup(&mut self, app: &mut Program, args: Vec<String>) {
        app.palette = self.cfg.palette();
        self.reload_language(app);
        MenuClock::install(app);
        let diag_hint = self.lsp_state.hint.clone();
        let hint: Box<dyn Fn(u16) -> String> = Box::new(move |ctx| match ctx {
            HC_EDITOR => diag_hint.borrow().clone(),
            _ => String::new(),
        });
        if let Some(sl) = app.status_line_mut() {
            sl.hint = Some(hint);
        }
        self.ensure_tools(app);
        let mut opened = false;
        for a in &args {
            let p = PathBuf::from(a);
            if Project::is_project_file(&p) || p.file_name().is_some_and(|n| n == "Cargo.toml") {
                self.open_project(app, &p);
                opened = true;
            } else if p.is_dir() {
                if p.join("Cargo.toml").is_file() || find_project_file(&p).is_some() {
                    self.open_project(app, &p);
                    opened = true;
                } else {
                    self.say_localized(app, crate::ui_variants!("Это не исходники Rust: в каталоге {} нет Cargo.toml.", "Not a Rust project: {} has no Cargo.toml.", p.display()));
                }
            } else {
                self.open_file(app, &p, None);
                opened = true;
            }
        }
        if !opened && !self.headless {
            if let Some(f) = self.cfg.recent.first().cloned().filter(|f| Path::new(f).exists()) {
                self.open_project(app, Path::new(&f));
                opened = true;
            }
        }
        if !opened && args.is_empty() {
            self.show_start(app);
        }
        self.idle(app);
    }

    /// Завершение: запомнить открытые файлы и настройки.
    pub fn shutdown(&mut self, app: &mut Program) {
        self.search = None;
        self.notes_task = None;
        if let Some(session) = self.debug_session.take() {
            session.shutdown();
        }
        if let Some(job) = &mut self.job {
            job.stop_and_wait();
        }
        for c in [self.lsp.take(), self.lsp_toml.take()].into_iter().flatten() {
            c.stop();
        }
        self.sync_fold_settings(app);
        self.save_open_files(app);
        if !self.headless {
            self.cfg.save();
        }
    }
}
