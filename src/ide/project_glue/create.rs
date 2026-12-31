//! Новый проект, открытие, недавние.

use crate::i18n::tr;
use super::imports::*;

impl Ide {
    /// Диалог «Новый проект»: создать каталог с `Cargo.toml` и `src/main.rs`
    /// и открыть его.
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
                self.say_localized(app, crate::ui_variants!("Новый проект на Rust создан. F9 — собрать, Ctrl+F9 — запустить.", "Created the Rust project. F9 builds it; Ctrl+F9 runs it."));
            }
            Err(e) => Self::error(app, &e),
        }
    }

    /// «Открыть проект»: выбрать `Cargo.toml` проекта. Окно открывается
    /// рядом с последним проектом.
    ///
    /// Шаблон `Cargo.toml` без `*` и `?`, поэтому сам диалог по выбранной
    /// папке не переходит: он закрывается с именем `папка/Cargo.toml`. Если
    /// такого файла нет, это переход в папку — окно открывается снова, уже в
    /// ней, со списком в фокусе.
    pub(in crate::ide) fn choose_project_file(&mut self, app: &mut Program) {
        let mut dir = self.cfg.default_parent();
        let mut focus_list = false;
        loop {
            let mut d = FileDialog::new("Cargo.toml", tr("Открыть проект — Cargo.toml", "Open Project — Cargo.toml"), tr("~И~мя", "~N~ame"), fd::OPEN_BUTTON | fd::NO_LOAD_DIR, 110);
            d.directory = dir.clone();
            if focus_list {
                if let Some(id) = d.dlg.win.group.children.iter().find(|c| c.as_any().is::<FileList>()).map(|c| c.vs().id) {
                    d.dlg.select(id);
                }
            }
            // После выбора фокуса: строка «Имя» берёт первую запись списка,
            // только когда она сама не в фокусе.
            d.read_directory();
            let (cmd, d) = dialogs::exec(app, d);
            if cmd == cm::CANCEL {
                return;
            }
            let f = d.file_name();
            let is_cargo = f.file_name().is_some_and(|n| n.eq_ignore_ascii_case("Cargo.toml"));
            match f.parent().filter(|p| is_cargo && !f.exists() && p.is_dir()) {
                Some(p) => {
                    dir = p.to_path_buf();
                    focus_list = true;
                }
                None => return self.open_project(app, &f),
            }
        }
    }

    /// Диалог «Недавние проекты»: открыть выбранный.
    pub(in crate::ide) fn recent(&mut self, app: &mut Program) {
        if self.cfg.recent.is_empty() {
            return Self::info_box(app, tr("\x03Недавних проектов пока нет.", "\x03No recent projects yet."));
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
