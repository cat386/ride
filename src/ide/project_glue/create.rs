//! Новый проект, открытие, недавние.

use super::imports::*;

impl Ide {
    pub(in crate::ide) fn new_project(&mut self, app: &mut Program) {
        let (cmd, d) = dialogs::exec(app, dialogs::new_project_dialog(&self.cfg, "my_app"));
        if cmd != cm::OK {
            return;
        }
        let np = match dialogs::read_new_project(&d.get_data()) {
            Ok(n) => n,
            Err(e) => return Self::error(app, &e),
        };
        if self.project.is_some() && !self.close_project(app) {
            return;
        }
        match Project::create(&np.parent, &np.name) {
            Ok(p) => {
                let file = p.file();
                let main = p.dir.join("src").join("main.rs");
                self.open_project(app, &file);
                if let Some(id) = self.open_file(app, &main, None) {
                    app.focus(id);
                }
                self.say(app, "Новый проект на Rust создан. F9 — собрать, Ctrl+F9 — запустить.");
            }
            Err(e) => Self::error(app, &e),
        }
    }

    /// «Открыть проект»: выбрать `Cargo.toml` проекта.
    pub(in crate::ide) fn choose_project_file(&mut self, app: &mut Program) {
        let d = FileDialog::new("Cargo.toml", "Открыть проект — Cargo.toml", "~И~мя", fd::OPEN_BUTTON, 110);
        let (cmd, d) = dialogs::exec(app, d);
        if cmd != cm::CANCEL {
            let f = d.file_name();
            self.open_project(app, &f);
        }
    }

    pub(in crate::ide) fn recent(&mut self, app: &mut Program) {
        if self.cfg.recent.is_empty() {
            return Self::info_box(app, "\x03Недавних проектов пока нет.");
        }
        let (d, list) = dialogs::recent_dialog(&self.cfg.recent);
        let (cmd, d) = dialogs::exec(app, d);
        if cmd == cm::OK {
            let i = d.win.group.find::<ListBox>(list).map(|l| l.focused).unwrap_or(0);
            if let Some(f) = self.cfg.recent.get(i).cloned() {
                self.open_project(app, Path::new(&f));
            }
        }
    }
}
