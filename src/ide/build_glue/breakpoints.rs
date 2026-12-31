//! Точки останова: Ctrl+B на строке, «♦» на полосе номеров, хранение в
//! файле проекта, сдвиг при вставке и удалении строк, передача отладчику.

use crate::i18n::tr;
use super::imports::*;

impl Ide {
    /// Поставить или снять точку останова на строке курсора.
    pub(in crate::ide) fn toggle_breakpoint(&mut self, app: &mut Program) {
        let Some(w) = Self::current_window(app).and_then(|id| app.find::<CodeWindow>(id)) else {
            return self.say(app, tr("Точка останова: перейдите в окно с кодом.", "Open a source editor to toggle a breakpoint."));
        };
        let path = w.path();
        if path.as_os_str().is_empty() {
            return self.say(app, tr("Точка останова: сначала сохраните файл под именем.", "Save the file with a name before adding a breakpoint."));
        }
        let line = w.editor().fe.editor.cursor().line + 1;
        let Some(p) = self.project.as_mut() else {
            return self.say(app, tr("Точки останова хранятся в проекте — откройте проект.", "Open a project to store breakpoints."));
        };
        let rel = p.rel(&path);
        if let Some(i) = p.breakpoints.iter().position(|(f, l)| *f == rel && *l == line) {
            p.breakpoints.remove(i);
        } else {
            p.breakpoints.push((rel, line));
            p.breakpoints.sort();
        }
        if let Err(e) = p.save() {
            self.say(app, &e);
        }
        self.sync_breakpoints(app);
    }

    /// Убрать все точки останова проекта.
    pub(in crate::ide) fn clear_breakpoints(&mut self, app: &mut Program) {
        let Some(p) = self.project.as_mut() else { return };
        let n = p.breakpoints.len();
        if n == 0 {
            return self.say(app, tr("Точек останова нет.", "No breakpoints."));
        }
        p.breakpoints.clear();
        if let Err(e) = p.save() {
            self.say(app, &e);
        }
        self.sync_breakpoints(app);
        self.say(app, &crate::ui_format!("Убраны точки останова: {n}.", "Removed {n} breakpoints."));
    }

    /// Точки в окнах кода: показать на полосе номеров и сдвинуть вслед за
    /// вставкой или удалением строк (правка — у курсора: строки ниже него
    /// уезжают на столько, на сколько изменилось число строк).
    pub(in crate::ide) fn sync_breakpoints(&mut self, app: &mut Program) {
        let Some(p) = self.project.as_mut() else { return };
        for id in Self::windows::<CodeWindow>(app) {
            let Some(w) = app.find::<CodeWindow>(id) else { continue };
            let path = w.path();
            if path.as_os_str().is_empty() {
                continue;
            }
            let rel = p.rel(&path);
            let (count, cur) = (w.editor().fe.editor.line_count(), w.editor().fe.editor.cursor().line);
            if let Some(&(before, at)) = self.bp_track.get(&id).filter(|(c, _)| *c != count) {
                let delta = count as isize - before as isize;
                let pivot = at.min(cur) + 1;
                let mine: Vec<usize> = p.breakpoints.iter().filter(|(f, _)| *f == rel).map(|(_, l)| *l).collect();
                let moved = debug::shift_breakpoints(&mine, pivot, delta, count);
                if moved != mine {
                    p.breakpoints.retain(|(f, _)| *f != rel);
                    p.breakpoints.extend(moved.into_iter().map(|l| (rel.clone(), l)));
                    p.breakpoints.sort();
                }
            }
            self.bp_track.insert(id, (count, cur));
            let lines: Vec<usize> = p.breakpoints.iter().filter(|(f, _)| *f == rel).map(|(_, l)| l - 1).collect();
            if let Some(w) = app.find_mut::<CodeWindow>(id) {
                w.set_breakpoints(lines);
            }
        }
    }

    /// Точки останова для отладчика: (полный путь файла, строка с 1).
    pub(in crate::ide) fn breakpoint_list(&self) -> Vec<(PathBuf, usize)> {
        self.project.as_ref().map(|p| p.breakpoints.iter().map(|(f, l)| (p.dir.join(f), *l)).collect()).unwrap_or_default()
    }
}
