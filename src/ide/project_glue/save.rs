//! Сохранение открытых окон и проекта.

use super::imports::*;

impl Ide {
    /// Есть ли окна кода с несохранёнными правками.
    pub(in crate::ide) fn dirty_windows(app: &Program) -> bool {
        Self::windows::<CodeWindow>(app).into_iter().any(|id| app.find::<CodeWindow>(id).map(|w| w.editor().fe.editor.modified).unwrap_or(false))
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
            let _ = p.save();
        }
    }

    /// Сохранить все изменённые окна кода (с форматированием, если оно включено)
    /// и состояние проекта. Результат — тексты ошибок записи.
    pub fn save_all(&mut self, app: &mut Program) -> Vec<String> {
        let mut errs = Vec::new();
        for id in Self::windows::<CodeWindow>(app) {
            if let Some(w) = app.find_mut::<CodeWindow>(id) {
                if w.editor().fe.editor.modified {
                    w.editor_mut().format_now();
                }
                let ed = w.editor_mut();
                let fe = &mut ed.fe;
                if fe.editor.modified && !fe.file_name.as_os_str().is_empty() && !fe.save_file() {
                    errs.push(fe.last_error.take().unwrap_or_default());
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
