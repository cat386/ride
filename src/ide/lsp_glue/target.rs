//! Цель запроса LSP: текущее окно кода, файл, позиция курсора и сервер;
//! перевод позиции в единицы сервера.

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
            self.say(app, "Сервер LSP работает с файлами .rs и .toml (сохраните файл с именем).");
            return None;
        };
        if self.client(srv).is_none() {
            let why = if !self.cfg.lsp_enabled {
                "Сервер LSP выключен (Настройки → Параметры среды).".to_string()
            } else if self.project.is_none() {
                "Сервер LSP работает с открытым проектом.".to_string()
            } else if self.server_command(srv).is_empty() {
                format!("Сервер {} не задан (Настройки → Параметры среды).", srv.title())
            } else {
                format!("Сервер {} не запущен (Поиск → Перезапустить сервер LSP).", srv.title())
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
