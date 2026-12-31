//! Операции, меняющие рабочее дерево (switch, pull, merge, rebase, откат):
//! проверка несохранённых окон до, после — перечитывание изменённых файлов
//! и закрытие окон удалённых.

use super::imports::*;

impl Ide {
    /// Git работает с диском. Изменённый буфер мог бы остаться открытым
    /// поверх новой версии файла и впоследствии её перезаписать.
    pub(in crate::ide::git_glue) fn git_worktree_ready(&mut self, app: &mut Program) -> bool {
        if self.job.is_some() {
            self.say_localized(app, crate::ui_variants!("Git: дождитесь завершения сборки.", "Git: wait for the build to finish."));
            return false;
        }
        if Self::dirty_windows(app) {
            self.say_localized(app, crate::ui_variants!("Git: сохраните изменения в редакторах перед сменой файлов.", "Git: save editor changes before changing project files."));
            return false;
        }
        true
    }

    /// Итог операции над рабочим деревом: перечитать изменённые файлы,
    /// обновить панель и вывести сообщение.
    pub(in crate::ide::git_glue) fn git_worktree_done(&mut self, app: &mut Program, result: git::Result<WorktreeUpdate>, message: &str) {
        match result {
            Ok(update) => {
                self.git_reload_files(app, &update);
                let window = self.git.panel(app);
                window.set(app, update.snapshot);
                app.focus(window.window);
                self.say(app, message);
            }
            Err(error) => self.git_error(app, error),
        }
    }

    /// Перечитываем только затронутые окна. При удалении файла его
    /// старое окно закрывается, чтобы случайно не вернуть файл при сохранении.
    pub(in crate::ide::git_glue) fn git_reload_files(&mut self, app: &mut Program, update: &WorktreeUpdate) {
        let changed_paths = update.changed.as_ref().map(|paths| paths.iter().map(|path| update.snapshot.root.join(path)).collect::<Vec<_>>());
        let affected = |path: &Path| {
            !path.as_os_str().is_empty()
                && changed_paths.as_ref().is_none_or(|paths| {
                    paths.iter().any(|candidate| {
                        same_file(candidate, path)
                            || (cfg!(windows)
                                && crate::model::cargo_path(&candidate.to_string_lossy())
                                    .eq_ignore_ascii_case(&crate::model::cargo_path(&path.to_string_lossy())))
                    })
                })
        };

        let project_file = self.project.as_ref().map(Project::file).filter(|path| affected(path));
        if changed_paths.as_ref().is_some_and(Vec::is_empty) {
            return;
        }
        // Сначала обновляем модель проекта, затем запускаем анализаторы
        // с новой конфигурацией и открываем перечитанные документы.
        self.lsp_stop(app);
        if let Some(file) = project_file {
            match Project::load(&file) {
                Ok(project) => self.project = Some(project),
                Err(error) => {
                    self.project = None;
                    self.say_localized(app, crate::ui_variants!("Git: проект не удалось открыть после смены файлов — {error}", "Git: couldn't reopen the project after files changed — {error}"));
                }
            }
        }
        self.tree_dirty = true;
        self.words_cache = None;
        self.build_diags.clear();
        self.marks.clear();
        self.problems_dirty = true;
        self.ensure_tools(app);
        self.lsp_start(app);

        for id in Self::windows::<CodeWindow>(app) {
            let path = app.find::<CodeWindow>(id).unwrap().path();
            if affected(&path) {
                app.desktop_mut().group.remove(id);
                if path.is_file() {
                    self.open_file(app, &path, None);
                } else {
                    self.say_localized(app, crate::ui_variants!("Git: закрыт исчезнувший файл {}", "Git: closed missing file {}", path.display()));
                }
            }
        }
    }
}
