//! Файлы в дереве проекта: Ins — создать, Ctrl+R — переименовать, Del —
//! удалить. Для `.rs` объявление `mod имя;` в родительском модуле
//! добавляется, переименовывается и убирается само.

use crate::i18n::tr;
use super::imports::*;
use crate::modfile;

/// Что выбрано в дереве: файл или каталог.
enum Target {
    File(PathBuf),
    Dir(PathBuf),
}

impl Ide {
    /// Что выбрано в дереве проекта: файл или каталог.
    fn tree_target(&self, app: &Program) -> Option<Target> {
        let data = self.project_win.and_then(|id| app.find::<ProjectWindow>(id)).and_then(|w| w.current_data())?;
        match data.strip_prefix("file:") {
            Some(f) => Some(Target::File(PathBuf::from(f))),
            None => data.strip_prefix("dir:").map(|d| Target::Dir(PathBuf::from(d))),
        }
    }

    /// Путь для сообщений: относительно проекта, если он открыт.
    fn shown(&self, p: &Path) -> String {
        self.project.as_ref().map(|pr| pr.rel(p)).unwrap_or_else(|| p.display().to_string())
    }

    /// Поменять текст файла функцией `f` (`None` — менять нечего): открытый
    /// в редакторе — в окне (Ctrl+Z отменит), иначе — на диске.
    fn edit_file_text(&self, app: &mut Program, path: &Path, f: impl Fn(&str) -> Option<String>) -> Result<bool, String> {
        let open = Self::windows::<CodeWindow>(app)
            .into_iter()
            .find(|&id| app.find::<CodeWindow>(id).is_some_and(|w| crate::ide::same_file(&w.path(), path)));
        if let Some(w) = open.and_then(|id| app.find_mut::<CodeWindow>(id)) {
            let Some(new) = f(&w.editor().fe.editor.text()) else { return Ok(false) };
            w.editor_mut().replace_text(&new);
            return Ok(true);
        }
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let Some(new) = f(&text) else { return Ok(false) };
        crate::fileio::write_atomic(path, &new).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(true)
    }

    /// Имя файла без каталогов; для `.rs` — идентификатор Rust.
    fn check_file_name(name: &str) -> Result<(), String> {
        if name.is_empty() || name.contains(['/', '\\']) || name == "." || name == ".." {
            return Err(tr("Имя файла — без каталогов.", "Enter a file name without directories.").into());
        }
        let p = Path::new(name);
        if p.extension().is_some_and(|x| x == "rs") {
            let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            if !crate::model::is_ident(&stem) {
                return Err(crate::ui_format!("«{stem}» не годится как имя модуля: латиница, цифры, _.", "“{stem}” is not a valid module name. Use ASCII letters, digits and _."));
            }
        }
        Ok(())
    }

    /// Ins в дереве: новый файл в выбранном каталоге (или рядом с выбранным
    /// файлом); `.rs` сразу объявляется в родительском модуле.
    pub(in crate::ide::commands_glue) fn tree_new_file(&mut self, app: &mut Program) {
        let Some(base) = self.base_dir() else { return };
        let dir = match self.tree_target(app) {
            Some(Target::Dir(d)) => d,
            Some(Target::File(f)) => f.parent().map(Path::to_path_buf).unwrap_or(base.clone()),
            None if base.join("src").is_dir() => base.join("src"),
            None => base,
        };
        let title = crate::ui_format!("Новый файл в {}", "New File in {}", self.shown(&dir));
        let Some(name) = input_box(app, &title, tr("~И~мя файла", "File ~n~ame"), "", 128, tr("~С~оздать", "~C~reate")) else { return };
        let name = name.trim().to_string();
        if let Err(e) = Self::check_file_name(&name) {
            return self.say(app, &e);
        }
        let path = dir.join(&name);
        if path.exists() {
            return self.say_localized(app, crate::ui_variants!("Файл уже есть: {}", "File already exists: {}", self.shown(&path)));
        }
        if let Err(e) = crate::fileio::write_atomic(&path, "") {
            return self.say(app, &format!("{}: {e}", path.display()));
        }
        let mut note = String::new();
        if let (Some(parent), Some(stem)) = (modfile::parent_module(&path).filter(|_| name.ends_with(".rs")), path.file_stem()) {
            let stem = stem.to_string_lossy().into_owned();
            match self.edit_file_text(app, &parent, |t| modfile::add_mod(t, &stem)) {
                Ok(true) => note = crate::ui_format!("; «mod {stem};» добавлен в {}", "; added mod {stem}; to {}", self.shown(&parent)),
                Ok(false) => {}
                Err(e) => self.say(app, &e),
            }
        }
        self.tree_dirty = true;
        self.say_localized(app, crate::ui_variants!("Создан файл {}{note}.", "Created {}{note}.", self.shown(&path)));
        if let Some(id) = self.open_file(app, &path, None) {
            app.focus(id);
        }
    }

    /// Ctrl+R в дереве: переименовать файл (открытое окно, объявление
    /// модуля и точки останова — следом).
    pub(in crate::ide::commands_glue) fn tree_rename_file(&mut self, app: &mut Program) {
        let Some(Target::File(old)) = self.tree_target(app) else {
            return self.say_localized(app, crate::ui_variants!("Переименовать: выберите файл в дереве проекта.", "Select a file in the project tree to rename it."));
        };
        let current = old.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let Some(name) = input_box(app, tr("Переименовать файл", "Rename File"), tr("~Н~овое имя", "~N~ew name"), &current, 128, tr("Переимено~в~ать", "~R~ename"))
        else {
            return;
        };
        let name = name.trim().to_string();
        if name == current {
            return;
        }
        if let Err(e) = Self::check_file_name(&name) {
            return self.say(app, &e);
        }
        let new = old.with_file_name(&name);
        if new.exists() {
            return self.say_localized(app, crate::ui_variants!("Файл уже есть: {}", "File already exists: {}", self.shown(&new)));
        }
        // Файл, где объявлен модуль (`mod old;`), ищется до переименования — пока
        // старый путь ещё существует.
        let parent = modfile::parent_module(&old);
        if let Err(e) = std::fs::rename(&old, &new) {
            return self.say(app, &format!("{}: {e}", old.display()));
        }
        // Открытые окна этого файла продолжают работать уже с новым путём.
        for id in Self::windows::<CodeWindow>(app) {
            if let Some(w) = app.find_mut::<CodeWindow>(id).filter(|w| crate::ide::same_file(&w.path(), &old)) {
                w.set_path(&new);
            }
        }
        let mut note = String::new();
        let rs = |p: &Path| p.extension().is_some_and(|x| x == "rs");
        // Переименован модуль Rust: исправить `mod старое;` на `mod новое;`.
        if let (Some(parent), true) = (parent, rs(&old) && rs(&new)) {
            let (a, b) = (old.file_stem().unwrap().to_string_lossy().into_owned(), new.file_stem().unwrap().to_string_lossy().into_owned());
            match self.edit_file_text(app, &parent, |t| modfile::rename_mod(t, &a, &b)) {
                Ok(true) => note = crate::ui_format!("; объявление модуля в {} исправлено", "; updated the module declaration in {}", self.shown(&parent)),
                Ok(false) => {}
                Err(e) => self.say(app, &e),
            }
        }
        let (from, to) = (self.shown(&old), self.shown(&new));
        if let Some(p) = self.project.as_mut() {
            // Точки останова хранятся по относительному пути — перенести на новое имя.
            for b in p.breakpoints.iter_mut().filter(|b| b.0 == from) {
                b.0 = to.clone();
            }
        }
        self.tree_dirty = true;
        self.say_localized(app, crate::ui_variants!("Файл переименован: {from} → {to}{note}.", "Renamed {from} → {to}{note}."));
    }

    /// Del в дереве: удалить файл после подтверждения (окно закрывается,
    /// объявление модуля и точки останова убираются).
    pub(in crate::ide::commands_glue) fn tree_delete_file(&mut self, app: &mut Program) {
        let Some(Target::File(path)) = self.tree_target(app) else {
            return self.say_localized(app, crate::ui_variants!("Удалить: выберите файл в дереве проекта (каталоги не удаляются).", "Select a file in the project tree to delete it. Directories cannot be deleted here."));
        };
        let shown = self.shown(&path);
        let question = crate::ui_format!("Удалить файл {shown}?\n\nФайл удаляется с диска безвозвратно; открытое окно закроется.", "Delete {shown}?\n\nThis permanently removes the file from disk and closes its editor.");
        let flags = tvision::mf::CONFIRMATION | tvision::mf::YES_BUTTON | tvision::mf::NO_BUTTON;
        if dialogs::message_box_rect(app, tvision::Rect::new(0, 0, 60, 11), &question, flags, true) != cm::YES {
            return;
        }
        let parent = modfile::parent_module(&path);
        if let Err(e) = std::fs::remove_file(&path) {
            return self.say(app, &format!("{}: {e}", path.display()));
        }
        // Файла больше нет: его открытые окна закрываются без вопроса о сохранении.
        for id in Self::windows::<CodeWindow>(app) {
            if app.find::<CodeWindow>(id).is_some_and(|w| crate::ide::same_file(&w.path(), &path)) {
                app.desktop_mut().group.remove(id);
            }
        }
        let mut note = String::new();
        if let (Some(parent), Some(stem)) = (parent.filter(|_| path.extension().is_some_and(|x| x == "rs")), path.file_stem()) {
            let stem = stem.to_string_lossy().into_owned();
            match self.edit_file_text(app, &parent, |t| modfile::remove_mod(t, &stem)) {
                Ok(true) => note = crate::ui_format!("; «mod {stem};» убран из {}", "; removed mod {stem}; from {}", self.shown(&parent)),
                Ok(false) => {}
                Err(e) => self.say(app, &e),
            }
        }
        if let Some(p) = self.project.as_mut() {
            p.breakpoints.retain(|b| b.0 != shown);
        }
        self.tree_dirty = true;
        self.say_localized(app, crate::ui_variants!("Файл удалён: {shown}{note}.", "Deleted {shown}{note}."));
    }
}
