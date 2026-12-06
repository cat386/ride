//! Пометки ошибок сборки в редакторе.

use super::imports::*;

impl Ide {
    /// Пометки ошибок и предупреждений сборки в полосах номеров окон кода (по
    /// одной на строку; ошибка важнее предупреждения).
    pub(in crate::ide::build_glue) fn update_marks(&mut self, app: &mut Program) {
        let Some(dir) = self.base_dir() else { return };
        let mut marks: HashMap<PathBuf, Vec<(usize, MsgKind)>> = HashMap::new();
        if let Some(m) = self.messages.and_then(|id| app.find::<MessagesWindow>(id)) {
            for e in &m.entries {
                if let (Some((f, l, _)), MsgKind::Error | MsgKind::Warning) = (&e.loc, e.kind) {
                    let p = resolve(&dir, f);
                    let v = marks.entry(p).or_default();
                    if let Some(x) = v.iter_mut().find(|(ln, _)| *ln == l - 1) {
                        if e.kind == MsgKind::Error {
                            x.1 = MsgKind::Error;
                        }
                    } else {
                        v.push((l.saturating_sub(1), e.kind));
                    }
                }
            }
        }
        for id in Self::windows::<CodeWindow>(app) {
            if let Some(w) = app.find_mut::<CodeWindow>(id) {
                let p = w.path();
                let m = marks.iter().find(|(k, _)| same_file(k, &p)).map(|(_, v)| v.clone()).unwrap_or_default();
                w.set_marks(m);
            }
        }
        self.marks = marks;
        self.lsp_state.diags_dirty = true;
    }
}
