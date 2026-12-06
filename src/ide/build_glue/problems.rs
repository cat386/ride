//! Окно «Ошибки и предупреждения».

use super::imports::*;

impl Ide {
    /// Показать окно «Ошибки и предупреждения» (создать, если закрыто).
    pub(in crate::ide) fn show_problems(&mut self, app: &mut Program) {
        if !Self::alive(app, self.problems) {
            let l = self.layout(app);
            self.problems = Some(dialogs::insert(app, ProblemsWindow::new(l[1])));
            self.problems_dirty = true;
            self.update_problems(app);
        }
        if let Some(id) = self.problems {
            app.focus(id);
        }
    }

    /// Перестроить список окна ошибок, если с прошлого раза что-то изменилось.
    pub(in crate::ide) fn update_problems(&mut self, app: &mut Program) {
        if !self.problems_dirty || !Self::alive(app, self.problems) {
            return;
        }
        self.problems_dirty = false;
        let list = self.collect_problems(app);
        if let Some(w) = self.problems.and_then(|id| app.find_mut::<ProblemsWindow>(id)) {
            w.set_problems(list);
        }
    }

    /// Замечания последней сборки cargo. Файлы, для которых есть диагностика
    /// LSP, пропускаются: она свежее.
    pub(in crate::ide) fn build_problems(&self) -> Vec<Problem> {
        let dir = self.base_dir().unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
        let mut v: Vec<Problem> = Vec::new();
        for e in &self.build_diags {
            let Some((f, l, c)) = &e.loc else { continue };
            let path = resolve(&dir, f);
            if self.lsp_state.diags.keys().any(|k| same_file(k, &path)) {
                continue;
            }
            let text = e.text.trim().strip_prefix(&format!("{}:{}:{}:", f, l, c)).unwrap_or(&e.text).trim();
            let text = ["error", "warning"].iter().find_map(|w| text.strip_prefix(w)).unwrap_or(text);
            let text = match text.split_once(':') {
                Some((code, rest)) if code.is_empty() || (code.starts_with('[') && code.ends_with(']')) => {
                    format!("{}{}{}", code, if code.is_empty() { "" } else { " " }, rest.trim())
                }
                _ => text.trim().to_string(),
            };
            let p = Problem { kind: e.kind, shown: f.replace('\\', "/"), path, line: *l, col: *c, text, source: "cargo" };
            if !v.contains(&p) {
                v.push(p);
            }
        }
        v
    }
}
