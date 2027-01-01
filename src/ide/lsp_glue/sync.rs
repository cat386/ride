//! Синхронизация открытых окон кода с сервером: `didOpen`, `didChange`
//! с задержкой после набора, `didClose`.

use super::imports::*;
impl Ide {
    /// Окна кода, текст которых показывается серверам (файлы `.rs` и `.toml`).
    pub(in crate::ide::lsp_glue) fn lsp_windows(app: &Program) -> Vec<(ViewId, PathBuf, Srv)> {
        Self::windows::<CodeWindow>(app)
            .into_iter()
            .filter_map(|id| app.find::<CodeWindow>(id).map(|w| (id, w.path())))
            .filter_map(|(id, p)| Srv::for_path(&p).map(|s| (id, p, s)))
            .collect()
    }

    /// Открыть, обновить и закрыть документы на серверах.
    /// `now` — отправить изменения без задержки (перед запросом).
    pub fn sync_docs(&mut self, app: &mut Program, now: bool) {
        if !self.any_lsp() {
            return;
        }
        let wins = Self::lsp_windows(app);
        let tick = Instant::now();
        for (id, path, srv) in &wins {
            let lsp = match srv {
                Srv::Rust => self.lsp.as_mut(),
                Srv::Toml => self.lsp_toml.as_mut(),
            };
            let Some(lsp) = lsp else { continue };
            let Some(w) = app.find::<CodeWindow>(*id) else { continue };
            let ed = &w.editor().fe.editor;
            let modified = ed.modified;
            let version = (*id, ed.revision());
            if !lsp.is_open(path) {
                let text = ed.text();
                lsp.did_open(path, &text);
                self.lsp_state.docs.insert(path.clone(), DocSync { sent: text, checked: Some(version), modified, ..DocSync::default() });
                if *srv == Srv::Toml {
                    self.lsp_state.inlay_want.insert(path.clone());
                }
                continue;
            }
            let doc = self.lsp_state.docs.entry(path.clone()).or_default();
            let saved = doc.modified && !modified;
            if let Some(text) = doc.update_text(version, tick, now || saved, || ed.text()) {
                lsp.did_change(path, text);
                if *srv == Srv::Toml {
                    self.lsp_state.inlay_want.insert(path.clone());
                }
            }
            // Сохранили (флаг «изменён» снялся) — сервер перепроверит файл.
            if saved {
                lsp.did_save(path);
            }
            doc.modified = modified;
            if lsp.ready && lsp.has_folding_ranges && doc.checked == Some(version) && doc.fold_revision != Some(version) {
                doc.fold_revision = Some(version);
                let rid = lsp.folding_ranges(path);
                self.lsp_state.wait.insert((*srv, rid), Wait::Folds { win: *id, path: path.clone(), revision: version.1 });
            }
        }
        // Закрытые окна.
        for lsp in [self.lsp.as_mut(), self.lsp_toml.as_mut()].into_iter().flatten() {
            for p in lsp.open_docs() {
                if !wins.iter().any(|(_, w, _)| *w == p) {
                    lsp.did_close(&p);
                    self.lsp_state.docs.remove(&p);
                }
            }
        }
    }

    // ------------------------------------------------------------------
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ide::lsp_glue::CHANGE_DELAY;

    #[test]
    fn lsp_reads_only_due_revisions_and_deduplicates_undo() {
        let id = ViewState::new(Rect::default()).id;
        let new_id = ViewState::new(Rect::default()).id;
        let start = Instant::now();
        let mut doc = DocSync { sent: "original".into(), checked: Some((id, 1)), ..DocSync::default() };
        let no_read = || panic!("не нужно копировать текст");

        assert_eq!(doc.update_text((id, 1), start, true, no_read), None);
        assert_eq!(doc.update_text((id, 2), start, false, no_read), None);
        assert_eq!(doc.update_text((id, 3), start, false, no_read), None);
        let due = start + CHANGE_DELAY;
        assert_eq!(doc.update_text((id, 3), due, false, || "original".into()), None);
        assert_eq!(doc.update_text((id, 3), due, false, no_read), None);

        assert_eq!(doc.update_text((id, 4), due, false, no_read), None);
        assert_eq!(doc.update_text((id, 4), due, true, || "changed".into()), Some("changed"));
        assert_eq!(doc.update_text((id, 4), due, true, no_read), None);
        assert_eq!(doc.update_text((new_id, 4), due, true, || "reopened".into()), Some("reopened"));
    }
}
