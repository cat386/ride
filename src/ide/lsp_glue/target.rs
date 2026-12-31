//! Цель запроса LSP: текущее окно кода, файл, позиция курсора и сервер;
//! перевод позиции в единицы сервера.

use crate::i18n::tr;
use super::imports::*;
impl Ide {
    // Запросы
    // ------------------------------------------------------------------

    /// Текущее окно кода с файлом `.rs` или `.toml`: id, путь, курсор, сервер.
    pub(in crate::ide::lsp_glue) fn lsp_target(&mut self, app: &mut Program) -> Option<(ViewId, PathBuf, Pos, Srv)> {
        let id = Self::current_window(app)?;
        let w = app.find::<CodeWindow>(id)?;
        let path = w.path();
        let pos = w.editor().fe.editor.cursor();
        let Some(srv) = Srv::for_path(&path) else {
            self.say_localized(app, crate::ui_variants!("Сервер LSP работает с файлами .rs и .toml (сохраните файл с именем).", "LSP supports .rs and .toml files. Save the document with a name."));
            return None;
        };
        if self.client(srv).is_none() {
            let why = if !self.cfg.lsp_enabled {
                tr("Сервер LSP выключен (Настройки → Параметры среды).", "LSP is disabled in Settings.").to_string()
            } else if self.project.is_none() {
                tr("Сервер LSP работает с открытым проектом.", "LSP requires an open project.").to_string()
            } else if self.server_command(srv).is_empty() {
                crate::ui_format!("Сервер {} не задан (Настройки → Параметры среды).", "Server {} is not configured in Settings.", srv.title())
            } else {
                crate::ui_format!("Сервер {} не запущен (Поиск → Перезапустить сервер LSP).", "Server {} is not running. Restart it from Code → LSP servers.", srv.title())
            };
            self.say(app, &why);
            return None;
        }
        // Сервер должен видеть текущий текст.
        self.sync_docs(app, true);
        Some((id, path, pos, srv))
    }

    /// Позиция для сервера.
    pub(in crate::ide::lsp_glue) fn lsp_pos(&self, app: &Program, srv: Srv, id: ViewId, pos: Pos) -> LPos {
        let line = app.find::<CodeWindow>(id).map(|w| w.editor().fe.editor.line(pos.line)).unwrap_or_default();
        LPos { line: pos.line, col: col_to_lsp(&line, pos.col, self.encoding(srv)) }
    }
}
