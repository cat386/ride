//! Открытие и закрытие проекта.

use crate::i18n::tr;
use super::imports::*;

impl Ide {
    /// Закрыть проект, спросив о несохранённых файлах. `false` — пользователь
    /// отказался или сохранение не удалось: проект остаётся открытым.
    pub fn close_project(&mut self, app: &mut Program) -> bool {
        if Self::dirty_windows(app) {
            let r = message_box(app, tr("\x03Есть несохранённые изменения.\n\x03Сохранить их?", "\x03There are unsaved changes.\n\x03Save them?"), mf::CONFIRMATION | mf::YES_NO_CANCEL);
            match r {
                cm::YES => {
                    let e = self.save_all(app);
                    if !e.is_empty() {
                        Self::error(app, &e.join("\n"));
                        return false;
                    }
                }
                cm::NO => {}
                _ => return false,
            }
        }
        self.sync_fold_settings(app);
        self.save_open_files(app);
        self.search = None;
        if let Some(id) = self.build_window.take() {
            app.desktop_mut().group.remove(id);
        }
        self.build_progress = None;
        if let Some(job) = self.job.as_ref().filter(|job| job.cargo_progress) {
            job.kill();
        }
        self.notes_task = None;
        self.search_entries = Default::default();
        self.search_captions = None;
        self.last_editor = None;
        if let Some(id) = self.notes_window.take() {
            app.desktop_mut().group.remove(id);
        }
        if let Some(id) = self.search_results.take() {
            app.desktop_mut().group.remove(id);
        }
        for id in Self::windows::<CodeWindow>(app) {
            app.desktop_mut().group.remove(id);
        }
        self.lsp_stop(app);
        self.close_debugger(app);
        self.project = None;
        self.metadata = Default::default();
        self.launch = None;
        self.last_test = None;
        self.test_counts = None;
        if self.test_run.as_ref().is_some_and(|run| !run.finished) {
            if let Some(job) = &self.job {
                job.kill();
            }
        }
        self.test_run = None;
        if let Some(id) = self.test_results.take() {
            app.desktop_mut().group.remove(id);
        }
        self.git.reset_panel(app);
        self.marks.clear();
        self.tree_dirty = true;
        true
    }

    /// Открыть проект: `file` — файл `.ride/project.yaml`, `Cargo.toml`
    /// или каталог проекта.
    pub fn open_project(&mut self, app: &mut Program, file: &Path) {
        if self.project.is_some() && !self.close_project(app) {
            return;
        }
        match Project::open(file) {
            Ok(p) => {
                self.dismiss_start(app);
                let f = p.dir.display().to_string();
                let files: Vec<PathBuf> = p.open_files.iter().map(|r| p.dir.join(r)).collect();
                let cursor = p.cursor.clone();
                let name = p.name.clone();
                self.git.reset_panel(app);
                self.project = Some(p);
                self.poll_metadata(app);
                self.cfg.add_recent(&f);
                if !self.headless {
                    self.cfg.save();
                }
                self.tree_dirty = true;
                self.ensure_tools(app);
                self.say_localized(app, crate::ui_variants!("Открыт проект {} ({})", "Opened project {} ({})", name, f));
                self.lsp_start(app);
                for path in files {
                    if path.exists() {
                        self.open_file(app, &path, None);
                    }
                }
                if let Some((file, line, col)) = cursor {
                    let path = self.project.as_ref().map(|p| p.dir.join(&file)).unwrap_or_default();
                    if path.is_file() {
                        self.open_file(app, &path, Some((line, col)));
                    }
                }
                if Self::is_compact(app) && Self::windows::<CodeWindow>(app).is_empty() {
                    if let Some(tree) = self.project_win {
                        app.focus(tree);
                    }
                }
            }
            Err(e) => Self::error(app, &e),
        }
    }
}
