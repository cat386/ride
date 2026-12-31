//! Символы файла и проекта, переименование и подсказка сигнатуры.

use crate::i18n::tr;
use super::imports::*;
use super::SignatureShown;
use crate::dialogs;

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
    pub fn lsp_file_symbols(&mut self, app: &mut Program) {
        self.quick_search(app, dialogs::SearchMode::FileSymbols);
    }

    pub fn lsp_project_symbols(&mut self, app: &mut Program) {
        self.quick_search(app, dialogs::SearchMode::ProjectSymbols);
    }

    /// Переименовать символ под курсором (Ctrl+F6): новое имя — в диалоге,
    /// правки сервера — во всех затронутых файлах (открываются, не сохраняются).
    pub fn lsp_rename(&mut self, app: &mut Program) {
        let Some((id, path, pos, srv)) = self.lsp_target(app) else { return };
        let word = app.find::<CodeWindow>(id).map(|w| w.editor().word_at_cursor().0).unwrap_or_default();
        if word.is_empty() {
            return self.say_localized(app, crate::ui_variants!("Переименование: поставьте курсор на имя.", "Place the cursor on a name to rename it."));
        }
        let Some(new) = dialogs::input_box(app, tr("Переименовать", "Rename"), tr("~Н~овое имя", "~N~ew name"), &word, 128, tr("Переимено~в~ать", "~R~ename"))
        else {
            return;
        };
        let new = new.trim().to_string();
        if new.is_empty() || new == word {
            return;
        }
        if !crate::model::is_ident(new.trim_start_matches("r#")) {
            return self.say_localized(app, crate::ui_variants!("«{new}» не годится как имя: нужен идентификатор Rust (латиница, цифры, _).", "“{new}” is not a valid Rust identifier. Use ASCII letters, digits and _."));
        }
        let lp = self.lsp_pos(app, srv, id, pos);
        let Some(rid) = self.client_mut(srv).map(|c| c.rename(&path, lp, &new)) else { return };
        self.lsp_state.wait.insert((srv, rid), Wait::Rename { from: word, to: new });
    }

    /// Применить правки переименования и сообщить, сколько мест и файлов изменено.
    pub(in crate::ide::lsp_glue) fn apply_rename(&mut self, app: &mut Program, srv: Srv, from: &str, to: &str, edits: Vec<(PathBuf, Vec<TextEdit>)>) {
        if edits.is_empty() {
            return self.say_localized(app, crate::ui_variants!("Переименование «{from}»: сервер не нашёл, что менять.", "Rename “{from}”: the server found nothing to change."));
        }
        let places: usize = edits.iter().map(|(_, e)| e.len()).sum();
        self.apply_workspace_edit(app, srv, &edits);
        self.say_localized(app, crate::ui_variants!("Переименовано «{from}» → «{to}»: мест {places}, файлов {}. Сохранить — Shift+F2.", "Renamed “{from}” to “{to}”: {places} places in {} files. Shift+F2 saves all.", edits.len()));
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
