//! Подсказки в тексте (`textDocument/inlayHint`) от сервера `.toml`
//! (crates-lsp): запрос для открытых файлов и вывод серым в конце строк.

use super::imports::*;
impl Ide {
    // Подсказки в тексте
    // ------------------------------------------------------------------

    /// Подсказки в тексте берутся только у сервера Cargo.toml: у crates-lsp
    /// они стоят в конце строки зависимости. Подсказки rust-analyzer (типы
    /// посреди строки) в конце строки только путали бы.
    pub(in crate::ide::lsp_glue) fn hints_server(&self) -> Option<&LspClient> {
        self.lsp_toml.as_ref().filter(|c| c.ready && c.has_inlay_hints)
    }

    /// Запросить подсказки для файлов из `inlay_want` (по одному запросу
    /// на файл за раз: новый — когда придёт ответ на прежний).
    pub(in crate::ide::lsp_glue) fn request_hints(&mut self, app: &Program) {
        if self.lsp_state.inlay_want.is_empty() || self.hints_server().is_none() {
            return;
        }
        let waiting: Vec<PathBuf> =
            self.lsp_state.wait.values().filter_map(|w| if let Wait::Hints { path } = w { Some(path.clone()) } else { None }).collect();
        let want: Vec<PathBuf> = self.lsp_state.inlay_want.iter().filter(|p| !waiting.contains(p)).cloned().collect();
        for path in want {
            self.lsp_state.inlay_want.remove(&path);
            let lines = Self::lsp_windows(app)
                .iter()
                .find(|(_, p, _)| *p == path)
                .and_then(|(id, _, _)| app.find::<CodeWindow>(*id))
                .map(|w| w.editor().fe.editor.line_count())
                .unwrap_or(0);
            let Some(c) = self.lsp_toml.as_mut() else { return };
            if !c.is_open(&path) {
                continue;
            }
            let rid = c.inlay_hints(&path, lines + 1);
            self.lsp_state.wait.insert((Srv::Toml, rid), Wait::Hints { path });
        }
    }

    /// Подсказки — в редакторы: по строке, через два пробела.
    pub(in crate::ide::lsp_glue) fn apply_hints(&mut self, app: &mut Program) {
        self.lsp_state.inlay_dirty = false;
        for id in Self::windows::<CodeWindow>(app) {
            let Some(path) = app.find::<CodeWindow>(id).map(|w| w.path()) else { continue };
            let list = self.lsp_state.inlay.get(&path).or_else(|| self.lsp_state.inlay.iter().find(|(k, _)| same_file(k, &path)).map(|(_, v)| v));
            let mut by_line: Vec<(usize, String)> = Vec::new();
            for h in list.into_iter().flatten() {
                match by_line.iter_mut().find(|(l, _)| *l == h.pos.line) {
                    Some((_, t)) => {
                        t.push_str("  ");
                        t.push_str(&h.label);
                    }
                    None => by_line.push((h.pos.line, h.label.clone())),
                }
            }
            if let Some(w) = app.find_mut::<CodeWindow>(id) {
                w.editor_mut().hints = by_line;
            }
        }
    }

    // ------------------------------------------------------------------
}
