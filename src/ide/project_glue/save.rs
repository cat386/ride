//! Сохранение открытых окон и проекта.

use crate::i18n::tr;
use super::imports::*;

impl Ide {
    /// Есть ли окна кода с несохранёнными правками.
    pub(in crate::ide) fn dirty_windows(app: &Program) -> bool {
        Self::windows::<CodeWindow>(app).into_iter().any(|id| app.find::<CodeWindow>(id).map(|w| w.editor().fe.editor.modified).unwrap_or(false))
    }

    pub(in crate::ide) fn sync_fold_settings(&mut self, app: &mut Program) {
        let Some(project) = &mut self.project else { return };
        let mut changed = false;
        for id in Self::windows::<CodeWindow>(app) {
            let Some(window) = app.find_mut::<CodeWindow>(id) else { continue };
            let path = window.path();
            if !path.starts_with(&project.dir) {
                continue;
            }
            let Some(anchors) = window.editor_mut().take_fold_changes() else { continue };
            let path = project.rel(&path);
            if anchors.is_empty() {
                changed |= project.folds.remove(&path).is_some();
            } else if project.folds.get(&path) != Some(&anchors) {
                project.folds.insert(path, anchors);
                changed = true;
            }
        }
        if changed {
            if let Err(error) = project.save() {
                self.say(app, &error);
            }
        }
    }

    pub(in crate::ide) fn save_open_files(&mut self, app: &Program) {
        if let Some(p) = &mut self.project {
            let files: Vec<String> = Self::windows::<CodeWindow>(app)
                .into_iter()
                .filter_map(|id| app.find::<CodeWindow>(id).map(|w| w.path()))
                .filter(|f| !f.as_os_str().is_empty())
                .map(|f| p.rel(&f))
                .collect();
            p.open_files = files;
            p.cursor = Self::current_window(app).and_then(|id| app.find::<CodeWindow>(id)).and_then(|window| {
                let path = window.path();
                if path.as_os_str().is_empty() {
                    return None;
                }
                let pos = window.editor().fe.editor.cursor();
                Some((p.rel(&path), pos.line.saturating_add(1), pos.col.saturating_add(1)))
            });
            let _ = p.save();
        }
    }

    /// Сохранить все изменённые окна кода (с форматированием, если оно включено)
    /// и состояние проекта. Результат — причины, по которым сохранение не завершилось.
    pub fn save_all(&mut self, app: &mut Program) -> Vec<String> {
        let mut errs = Vec::new();
        for id in Self::windows::<CodeWindow>(app) {
            let unnamed = app.find::<CodeWindow>(id).is_some_and(|w| w.editor().fe.editor.modified && w.path().as_os_str().is_empty());
            let path = if unnamed {
                let d = FileDialog::new("*", tr("Сохранить файл как", "Save File As"), tr("~И~мя", "~N~ame"), fd::OK_BUTTON, 101);
                let (cmd, d) = dialogs::exec(app, d);
                let path = d.file_name();
                if cmd == cm::CANCEL || path.as_os_str().is_empty() {
                    errs.push(tr("Сохранение документа без имени отменено.", "Saving the untitled document was canceled.").into());
                    return errs;
                }
                Some(path)
            } else {
                None
            };
            let editor_id = if let Some(w) = app.find_mut::<CodeWindow>(id) {
                if let Some(path) = &path {
                    w.set_path(path);
                }
                w.editor().fe.editor.modified.then_some(w.editor().fe.editor.vs.id)
            } else {
                None
            };
            if let Some(editor_id) = editor_id {
                crate::codeedit::CodeEditor::format_in(app, editor_id);
            }
            if let Some(w) = app.find_mut::<CodeWindow>(id) {
                let ed = w.editor_mut();
                let fe = &mut ed.fe;
                if fe.editor.modified && !fe.save_file() {
                    errs.push(fe.last_error.take().unwrap_or_else(|| crate::ui_format!("Не удалось сохранить {}.", "Couldn't save {}.", fe.file_name.display())));
                    if path.is_some() {
                        w.set_path(Path::new(""));
                    }
                    continue;
                }
                ed.mark_saved();
            }
        }
        if let Some(p) = &self.project {
            if let Err(e) = p.save() {
                errs.push(e);
            }
        }
        errs
    }
}
