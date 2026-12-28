//! Всплывающие подсказки под указателем мыши: запрос `textDocument/hover`,
//! отмена при изменении текста или прокрутке и обновление по ответу.

use super::imports::*;
impl Ide {
    /// Подсказки под мышью в простое: отменить устаревшую и запросить новую,
    /// когда указатель задержался над текстом.
    pub(in crate::ide::lsp_glue) fn hover_idle(&mut self, app: &mut Program) {
        self.lsp_state.pointer.borrow_mut().expire();
        // Изменение документа и закрытие окна отменяют и видимую подсказку,
        // и ожидающий ответ. Без нового движения мыши повторного запроса нет.
        let invalid = app.modal_top().is_some()
            || self.lsp_state.hover_key.as_ref().is_some_and(|key| {
                app.find::<CodeWindow>(key.win).is_none_or(|w| {
                    let e = w.editor();
                    w.path() != key.path
                        || e.visual_top() != key.scroll
                        || e.fe.editor.delta.x != key.scroll_x
                        || e.vs().size != key.size
                        || e.fe.editor.text() != key.text
                        || e.completion.is_some()
                        || (self.lsp_state.pointer.borrow().active.is_some() && e.hover.is_none())
                })
            });
        if invalid {
            let mut p = self.lsp_state.pointer.borrow_mut();
            p.pos = None;
            p.active = None;
            p.generation = p.generation.wrapping_add(1);
        }
        let pointer = self.lsp_state.pointer.borrow().clone();
        // Подсказка уже на экране: только обновить её содержимое (диагностики
        // могли смениться), новый запрос не нужен.
        if pointer.active.is_some() {
            if let Some(key) = self.lsp_state.hover_key.clone() {
                self.refresh_hover(app, &key, None);
            }
            return;
        }
        // Что под мышью: окно кода, позиция в тексте и координаты в редакторе.
        // Ключ подсказки включает текст и прокрутку — любое их изменение даёт
        // другой ключ.
        let target = if app.modal_top().is_none() { pointer.pos.and_then(|p| crate::hover::hit(&app.group, p)) } else { None };
        let key = target.and_then(|(editor_id, pos, local)| {
            Self::windows::<CodeWindow>(app).into_iter().find_map(|id| {
                let w = app.find::<CodeWindow>(id)?;
                let e = w.editor();
                if e.vs().id != editor_id || e.completion.is_some() {
                    return None;
                }
                Some(HoverKey {
                    generation: pointer.generation,
                    win: id,
                    pos,
                    path: w.path(),
                    text: e.fe.editor.text(),
                    scroll: e.visual_top(),
                    scroll_x: e.fe.editor.delta.x,
                    size: e.vs().size,
                    local,
                })
            })
        });
        // Мышь ушла на другое место: старые подсказки и ожидающие ответы не нужны.
        if key != self.lsp_state.hover_key {
            for id in Self::windows::<CodeWindow>(app) {
                if let Some(w) = app.find_mut::<CodeWindow>(id) {
                    w.editor_mut().hover = None;
                }
            }
            self.lsp_state.hover_key = key.clone();
            self.lsp_state.hover_requested = false;
            self.lsp_state.wait.retain(|_, w| !matches!(w, Wait::Hover { .. }));
        }
        let Some(key) = key else { return };
        // Подсказка появляется, когда мышь задержалась на месте 400 мс.
        if pointer.since.elapsed() < Duration::from_millis(400) {
            return;
        }
        // Диагностика под мышью показывается сразу, ответ сервера дополнит её.
        self.refresh_hover(app, &key, None);
        if self.lsp_state.hover_requested {
            return;
        }
        let Some(w) = app.find::<CodeWindow>(key.win) else { return };
        let path = w.path();
        let Some(srv) = Srv::for_path(&path) else { return };
        if !self.client(srv).map(|c| c.ready && c.has_hover).unwrap_or(false) {
            return;
        }
        let line = w.editor().fe.editor.line(key.pos.line);
        let pos = LPos { line: key.pos.line, col: col_to_lsp(&line, key.pos.col, self.encoding(srv)) };
        // Сервер должен знать текущий текст, иначе позиция укажет не туда.
        self.sync_docs(app, true);
        let Some(c) = self.client_mut(srv) else { return };
        if !c.is_open(&path) {
            return;
        }
        let id = c.hover(&path, pos);
        self.lsp_state.wait.insert((srv, id), Wait::Hover { key });
        self.lsp_state.hover_requested = true;
    }

    /// Обновляет буквальные диагностики независимо от готовности Hover. Ответ
    /// сервера дополняет тот же Popup, не меняя фокус и исходную точку наведения.
    pub(in crate::ide::lsp_glue) fn refresh_hover(&mut self, app: &mut Program, key: &HoverKey, response: Option<(String, bool)>) {
        let pointer = self.lsp_state.pointer.clone();
        let Some(w) = app.find_mut::<CodeWindow>(key.win) else { return };
        let diagnostics = crate::hover::diagnostic_text(w.editor(), key.pos);
        let old = &w.editor().hover;
        let (text, markdown) = response.unwrap_or_else(|| old.as_ref().map(|p| (p.text.clone(), p.markdown)).unwrap_or_default());
        if diagnostics.is_empty() && text.trim().is_empty() {
            w.editor_mut().hover = None;
            pointer.borrow_mut().active = None;
            return;
        }
        let changed = old.as_ref().is_none_or(|p| p.diagnostics != diagnostics || p.text != text || p.markdown != markdown);
        crate::hover::activate(&pointer, w.editor(), key.pos, key.local);
        if changed {
            if let Some(a) = &mut pointer.borrow_mut().active {
                a.offset = 0;
            }
            w.editor_mut().hover = Some(crate::hover::Popup { pointer, generation: key.generation, at: key.local, text, markdown, diagnostics });
        }
    }

    // ------------------------------------------------------------------
}
