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
        for (id, path, srv) in &wins {
            let lsp = match srv {
                Srv::Rust => self.lsp.as_mut(),
                Srv::Toml => self.lsp_toml.as_mut(),
            };
            let Some(lsp) = lsp else { continue };
            let Some(w) = app.find::<CodeWindow>(*id) else { continue };
            let ed = &w.editor().fe.editor;
            let modified = ed.modified;
            if !lsp.is_open(path) {
                let text = ed.text();
                lsp.did_open(path, &text);
                self.lsp_state.docs.insert(path.clone(), DocSync { sent: text, changed: None, modified });
                if *srv == Srv::Toml {
                    self.lsp_state.inlay_want.insert(path.clone());
                }
                continue;
            }
            let doc = self.lsp_state.docs.entry(path.clone()).or_default();
            let text = ed.text();
            if text != doc.sent {
                let t0 = *doc.changed.get_or_insert_with(Instant::now);
                if now || t0.elapsed() >= CHANGE_DELAY {
                    lsp.did_change(path, &text);
                    doc.sent = text;
                    doc.changed = None;
                    if *srv == Srv::Toml {
                        self.lsp_state.inlay_want.insert(path.clone());
                    }
                }
            } else {
                doc.changed = None;
            }
            // Сохранили (флаг «изменён» снялся) — сервер перепроверит файл.
            if doc.modified && !modified && doc.changed.is_none() {
                lsp.did_save(path);
            }
            doc.modified = modified;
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
