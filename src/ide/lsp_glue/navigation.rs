//! Переходы: к определению, назад и список ссылок на символ.

use super::imports::*;
impl Ide {
    /// Перейти к определению символа под курсором.
    pub fn lsp_goto_def(&mut self, app: &mut Program) {
        let Some((id, path, pos, srv)) = self.lsp_target(app) else { return };
        let lp = self.lsp_pos(app, srv, id, pos);
        let Some(rid) = self.client_mut(srv).map(|c| c.definition(&path, lp)) else { return };
        self.lsp_state.wait.insert((srv, rid), Wait::Definition { from: (path, pos.line + 1, pos.col + 1) });
    }

    /// Открыть файл места и поставить курсор (столбец сервера `srv` → символы).
    pub(in crate::ide) fn open_location(&mut self, app: &mut Program, srv: Srv, loc: &Location) {
        let enc = self.encoding(srv);
        if let Some(id) = self.open_file(app, &loc.path, None) {
            if let Some(w) = app.find_mut::<CodeWindow>(id) {
                let line = loc.range.start.line;
                let text = if line < w.editor().fe.editor.line_count() { w.editor().fe.editor.line(line) } else { String::new() };
                let col = col_from_lsp(&text, loc.range.start.col, enc);
                w.goto(line + 1, col + 1);
            }
            app.focus(id);
        }
    }

    /// Перейти к определению (запомнив, откуда — для «Назад»); если мест
    /// несколько — выбрать из списка.
    pub(in crate::ide::lsp_glue) fn show_definition(&mut self, app: &mut Program, srv: Srv, from: (PathBuf, usize, usize), items: Vec<Location>) {
        match items.len() {
            0 => self.say_localized(app, crate::ui_variants!("Определение не найдено.", "Definition not found.")),
            n => {
                self.lsp_state.nav.push(from);
                if self.lsp_state.nav.len() > 50 {
                    self.lsp_state.nav.remove(0);
                }
                if n > 1 {
                    // Несколько определений (например, макрос, типаж) — список и переход к первому.
                    self.show_locations(app, srv, &crate::ui_format!("— Определения: {}", "— Definitions: {}", n), &items);
                }
                self.open_location(app, srv, &items[0]);
            }
        }
    }

    /// Вернуться туда, откуда ушли переходом к определению.
    pub fn nav_back(&mut self, app: &mut Program) {
        let Some((p, l, c)) = self.lsp_state.nav.pop() else {
            return self.say_localized(app, crate::ui_variants!("Возвращаться некуда.", "No previous location."));
        };
        if let Some(id) = self.open_file(app, &p, Some((l, c))) {
            app.focus(id);
        }
    }

    /// Найти все ссылки на символ под курсором.
    pub fn lsp_find_refs(&mut self, app: &mut Program) {
        let Some((id, path, pos, srv)) = self.lsp_target(app) else { return };
        let word = app.find::<CodeWindow>(id).map(|w| w.editor().word_at_cursor().0).unwrap_or_default();
        let lp = self.lsp_pos(app, srv, id, pos);
        let Some(rid) = self.client_mut(srv).map(|c| c.references(&path, lp)) else { return };
        self.lsp_state.wait.insert((srv, rid), Wait::References { word });
    }

    /// Вывести ссылки в окно сообщений и выделить первую.
    pub(in crate::ide::lsp_glue) fn show_references(&mut self, app: &mut Program, srv: Srv, word: &str, items: Vec<Location>) {
        if items.is_empty() {
            return self.say_localized(app, crate::ui_variants!("Ссылок на «{}» не найдено.", "No references to “{}” found.", word));
        }
        self.msgs(app).clear();
        self.show_locations(app, srv, &crate::ui_format!("— Ссылки на «{}»: {}", "— References to “{}”: {}", word, items.len()), &items);
        if let Some(id) = self.messages {
            if let Some(m) = app.find_mut::<MessagesWindow>(id) {
                m.focus(1);
            }
            app.focus(id);
        }
    }

    /// Места — строками в окне сообщений: «файл:строка:столбец: текст строки».
    pub(in crate::ide::lsp_glue) fn show_locations(&mut self, app: &mut Program, srv: Srv, title: &str, items: &[Location]) {
        let enc = self.encoding(srv);
        let base = self.base_dir();
        self.say(app, title);
        let mut sorted = items.to_vec();
        sorted.sort_by(|a, b| (&a.path, a.range.start).cmp(&(&b.path, b.range.start)));
        for loc in sorted {
            let text = self.line_text(app, &loc.path, loc.range.start.line);
            let col = col_from_lsp(&text, loc.range.start.col, enc) + 1;
            let shown = base
                .as_ref()
                .and_then(|b| loc.path.strip_prefix(b).ok())
                .map(|r| r.display().to_string())
                .unwrap_or_else(|| loc.path.display().to_string());
            self.msgs(app).push(MsgEntry {
                text: format!("{}:{}:{}: {}", shown, loc.range.start.line + 1, col, text.trim()),
                kind: MsgKind::Found,
                loc: Some((loc.path.display().to_string(), loc.range.start.line + 1, col)),
            });
        }
    }
}
