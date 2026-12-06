//! Открытие и закрытие проекта.

use super::imports::*;

impl Ide {
    /// Закрыть проект, спросив о несохранённых файлах. `false` — пользователь
    /// отказался или сохранение не удалось: проект остаётся открытым.
    pub fn close_project(&mut self, app: &mut Program) -> bool {
        if Self::dirty_windows(app) {
            let r = message_box(app, "\x03Есть несохранённые изменения.\n\x03Сохранить их?", mf::CONFIRMATION | mf::YES_NO_CANCEL);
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
        if let Some(p) = &mut self.project {
            let files: Vec<String> = Self::windows::<CodeWindow>(app)
                .into_iter()
                .filter_map(|id| app.find::<CodeWindow>(id).map(|w| w.path()))
                .filter(|f| !f.as_os_str().is_empty())
                .map(|f| p.rel(&f))
                .collect();
            p.open_files = files;
            let _ = p.save();
        }
        for id in Self::windows::<CodeWindow>(app) {
            app.desktop_mut().group.remove(id);
        }
        self.lsp_stop(app);
        self.project = None;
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
                let name = p.name.clone();
                self.git.reset_panel(app);
                self.project = Some(p);
                self.cfg.add_recent(&f);
                if !self.headless {
                    self.cfg.save();
                }
                self.tree_dirty = true;
                self.ensure_tools(app);
                self.say(app, &format!("Открыт проект {} ({})", name, f));
                self.lsp_start(app);
                for path in files {
                    if path.exists() {
                        self.open_file(app, &path, None);
                    }
                }
            }
            Err(e) => Self::error(app, &e),
        }
    }
}
