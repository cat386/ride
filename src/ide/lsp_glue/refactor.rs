//! Символы файла и проекта, переименование и подсказка сигнатуры.

use super::imports::*;
use super::SignatureShown;
use crate::dialogs::{self, PickItem};
use crate::lsp::Symbol;

/// Столбец открывающей скобки вызова, внутри которого стоит курсор
/// (`col` — позиция курсора в символах); `None` — курсор не в скобках.
pub(in crate::ide::lsp_glue) fn open_paren(line: &str, col: usize) -> Option<usize> {
    let mut depth = 0i32;
    let chars: Vec<char> = line.chars().take(col).collect();
    for (i, c) in chars.iter().enumerate().rev() {
        match c {
            ')' => depth += 1,
            '(' if depth == 0 => return Some(i),
            '(' => depth -= 1,
            _ => {}
        }
    }
    None
}

impl Ide {
    /// Символы текущего файла (Ctrl+F12): список с фильтром, Enter — к месту.
    pub fn lsp_file_symbols(&mut self, app: &mut Program) {
        let Some((_, path, _, srv)) = self.lsp_target(app) else { return };
        let Some(rid) = self.client_mut(srv).map(|c| c.document_symbols(&path)) else { return };
        self.lsp_state.wait.insert((srv, rid), Wait::Symbols { project: false });
    }

    /// Символ проекта по имени (Ctrl+N): имя спрашивается (по умолчанию —
    /// слово под курсором), сервер ищет, список — с фильтром.
    pub fn lsp_project_symbols(&mut self, app: &mut Program) {
        if self.lsp.as_ref().is_none_or(|c| !c.ready) {
            return self.say(app, "Сервер LSP не запущен или ещё не готов.");
        }
        let word = Self::current_window(app).and_then(|id| app.find::<CodeWindow>(id)).map(|w| w.editor().word_at_cursor().0).unwrap_or_default();
        let Some(query) = dialogs::input_box(app, "Символ в проекте", "~И~мя символа", &word, 128, "~Н~айти") else {
            return;
        };
        self.sync_docs(app, true);
        let Some(rid) = self.lsp.as_mut().map(|c| c.workspace_symbols(query.trim())) else { return };
        self.lsp_state.wait.insert((Srv::Rust, rid), Wait::Symbols { project: true });
    }

    /// Список символов файла (`project` — всего проекта) с переходом к выбранному.
    pub(in crate::ide::lsp_glue) fn show_symbols(&mut self, app: &mut Program, srv: Srv, items: Vec<Symbol>, project: bool) {
        if items.is_empty() {
            return self.say(app, "Символы не найдены.");
        }
        let base = self.base_dir();
        let rows: Vec<PickItem> = items
            .iter()
            .map(|s| {
                let place = if project {
                    let rel = base
                        .as_ref()
                        .and_then(|b| s.location.path.strip_prefix(b).ok())
                        .map(|r| r.display().to_string())
                        .unwrap_or_else(|| s.location.path.display().to_string());
                    format!("{}:{}", rel, s.location.range.start.line + 1)
                } else {
                    format!("строка {}", s.location.range.start.line + 1)
                };
                let container = if s.container.is_empty() { String::new() } else { format!(" — {}", s.container) };
                PickItem::new(format!("{:<7} {}{}   {}", s.kind, s.name, container, place), s.name.clone())
            })
            .collect();
        let title = if project { "Символ в проекте" } else { "Символ в файле" };
        let Some(i) = dialogs::quick_pick(app, title, rows, "") else { return };
        // Alt+← вернёт туда, откуда ушли.
        if let Some(w) = Self::current_window(app).and_then(|id| app.find::<CodeWindow>(id)) {
            let c = w.editor().fe.editor.cursor();
            self.lsp_state.nav.push((w.path(), c.line + 1, c.col + 1));
        }
        self.open_location(app, srv, &items[i].location);
    }

    /// Переименовать символ под курсором (Ctrl+F6): новое имя — в диалоге,
    /// правки сервера — во всех затронутых файлах (открываются, не сохраняются).
    pub fn lsp_rename(&mut self, app: &mut Program) {
        let Some((id, path, pos, srv)) = self.lsp_target(app) else { return };
        let word = app.find::<CodeWindow>(id).map(|w| w.editor().word_at_cursor().0).unwrap_or_default();
        if word.is_empty() {
            return self.say(app, "Переименование: поставьте курсор на имя.");
        }
        let Some(new) = dialogs::input_box(app, "Переименовать", "~Н~овое имя", &word, 128, "Переимено~в~ать")
        else {
            return;
        };
        let new = new.trim().to_string();
        if new.is_empty() || new == word {
            return;
        }
        if !crate::model::is_ident(new.trim_start_matches("r#")) {
            return self.say(app, &format!("«{new}» не годится как имя: нужен идентификатор Rust (латиница, цифры, _)."));
        }
        let lp = self.lsp_pos(app, srv, id, pos);
        let Some(rid) = self.client_mut(srv).map(|c| c.rename(&path, lp, &new)) else { return };
        self.lsp_state.wait.insert((srv, rid), Wait::Rename { from: word, to: new });
    }

    /// Применить правки переименования и сообщить, сколько мест и файлов изменено.
    pub(in crate::ide::lsp_glue) fn apply_rename(&mut self, app: &mut Program, srv: Srv, from: &str, to: &str, edits: Vec<(PathBuf, Vec<TextEdit>)>) {
        if edits.is_empty() {
            return self.say(app, &format!("Переименование «{from}»: сервер не нашёл, что менять."));
        }
        let places: usize = edits.iter().map(|(_, e)| e.len()).sum();
        self.apply_workspace_edit(app, srv, &edits);
        self.say(app, &format!("Переименовано «{from}» → «{to}»: мест {places}, файлов {}. Сохранить — Shift+F2.", edits.len()));
    }

    /// Подсказка сигнатуры: редактор просит её после «(» и «,». Курсор не в
    /// скобках вызова или сервера нет — тихо ничего.
    pub fn lsp_signature(&mut self, app: &mut Program) {
        let Some(id) = Self::current_window(app) else { return };
        let Some(w) = app.find::<CodeWindow>(id) else { return };
        let path = w.path();
        if Srv::for_path(&path) != Some(Srv::Rust) || self.lsp.as_ref().is_none_or(|c| !c.ready) {
            return;
        }
        let pos = w.editor().fe.editor.cursor();
        let Some(open) = open_paren(&w.editor().fe.editor.line(pos.line), pos.col) else { return };
        self.sync_docs(app, true);
        let lp = self.lsp_pos(app, Srv::Rust, id, pos);
        let Some(rid) = self.lsp.as_mut().map(|c| c.signature_help(&path, lp)) else { return };
        self.lsp_state.wait.insert((Srv::Rust, rid), Wait::Signature { win: id, line: pos.line, open });
    }

    /// Подсказка сигнатуры для строки состояния, пока курсор в тех же
    /// скобках; вышел из них — подсказка снимается.
    pub(in crate::ide::lsp_glue) fn signature_hint(&mut self, app: &Program) -> Option<String> {
        let s = self.lsp_state.signature.as_ref()?;
        let still = Self::current_window(app).filter(|id| *id == s.win).and_then(|id| app.find::<CodeWindow>(id)).is_some_and(|w| {
            let c = w.editor().fe.editor.cursor();
            c.line == s.line && c.col > s.open && open_paren(&w.editor().fe.editor.line(c.line), c.col) == Some(s.open)
        });
        if !still {
            self.lsp_state.signature = None;
            return None;
        }
        Some(format!("ƒ {}", s.text))
    }

    /// Запомнить подсказку сигнатуры для строки состояния (пусто — скрыть).
    pub(in crate::ide::lsp_glue) fn show_signature(&mut self, win: ViewId, line: usize, open: usize, text: String) {
        self.lsp_state.signature = (!text.is_empty()).then_some(SignatureShown { win, line, open, text });
    }
}

#[cfg(test)]
mod tests {
    use super::open_paren;

    #[test]
    fn open_paren_finds_the_enclosing_call() {
        assert_eq!(open_paren("foo(a, b", 8), Some(3));
        assert_eq!(open_paren("foo(bar(1), ", 12), Some(3));
        assert_eq!(open_paren("foo(bar(1", 9), Some(7));
        assert_eq!(open_paren("foo(a)", 6), None);
        assert_eq!(open_paren("let x = 1", 9), None);
    }
}
