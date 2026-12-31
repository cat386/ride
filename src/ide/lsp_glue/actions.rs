//! Быстрые исправления (`textDocument/codeAction`) и применение правок
//! сервера по файлам.

use crate::i18n::tr;
use super::imports::*;
impl Ide {
    // Быстрые исправления
    // ------------------------------------------------------------------

    /// Запросить быстрые исправления для места под курсором (или выделения).
    pub fn lsp_code_actions(&mut self, app: &mut Program) {
        let Some((id, path, pos, srv)) = self.lsp_target(app) else { return };
        if !self.client(srv).map(|c| c.has_code_actions).unwrap_or(false) {
            return self.say_localized(app, crate::ui_variants!("Сервер {} не предлагает быстрых исправлений.", "Server {} does not offer quick fixes.", srv.title()));
        }
        let sel = app.find::<CodeWindow>(id).and_then(|w| w.editor().fe.editor.selection());
        let (a, b) = sel.unwrap_or((pos, pos));
        let r = LRange { start: self.lsp_pos(app, srv, id, a), end: self.lsp_pos(app, srv, id, b) };
        // Диагностики, задевающие строки запроса.
        let diags: Vec<Diagnostic> = self
            .diags_for(&path)
            .map(|v| v.iter().filter(|d| d.range.start.line <= r.end.line && d.range.end.line >= r.start.line).cloned().collect())
            .unwrap_or_default();
        let Some(rid) = self.client_mut(srv).map(|c| c.code_actions(&path, r, &diags)) else { return };
        self.lsp_state.wait.insert((srv, rid), Wait::Actions);
    }

    /// Показать список исправлений и применить выбранное.
    pub(in crate::ide::lsp_glue) fn show_code_actions(&mut self, app: &mut Program, srv: Srv, items: Vec<CodeAction>) {
        if items.is_empty() {
            return self.say_localized(app, crate::ui_variants!("Быстрых исправлений здесь нет.", "No quick fixes here."));
        }
        let titles: Vec<String> = items.iter().map(|a| a.title.clone()).collect();
        let Some(i) = crate::dialogs::choose(app, tr("Быстрые исправления", "Quick Fixes"), &titles) else { return };
        let action = items[i].clone();
        self.apply_workspace_edit(app, srv, &action.edits);
        self.say_localized(app, crate::ui_variants!("Исправление: {}", "Fix: {}", action.title));
    }

    /// Применить правки сервера: файлы открываются в редакторе (если ещё не
    /// открыты), правки делаются там же — сохранить их можно как обычно.
    pub fn apply_workspace_edit(&mut self, app: &mut Program, srv: Srv, edits: &[(PathBuf, Vec<TextEdit>)]) {
        let enc = self.encoding(srv);
        for (path, list) in edits {
            let open = Self::windows::<CodeWindow>(app)
                .into_iter()
                .find(|&id| app.find::<CodeWindow>(id).map(|w| same_file(&w.path(), path)).unwrap_or(false));
            let Some(id) = open.or_else(|| self.open_file(app, path, None)) else { continue };
            let Some(w) = app.find_mut::<CodeWindow>(id) else { continue };
            apply_text_edits(&mut w.editor_mut().fe.editor, list, enc);
        }
        // Полосы прокрутки и индикатор обновятся по «пустому» оповещению.
        app.put_event(Event::Broadcast(Message::new(crate::cmds::CM_REFRESH)));
        self.sync_docs(app, true);
    }
}
