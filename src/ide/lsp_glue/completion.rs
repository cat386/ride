//! Дополнение кода: запрос к серверу, словарь проекта без сервера, показ
//! списка, догрузка варианта (`completionItem/resolve`) и дополнительные
//! правки (`use`) после выбора.

use crate::i18n::tr;
use super::imports::*;
impl Ide {
    /// Запросить дополнение в позиции курсора.
    ///
    /// Дополнение в позиции курсора: от сервера LSP, а если его нет — из
    /// словаря проекта (крейты, модули, имена из файлов). `quiet` —
    /// автопоказ при наборе: без сообщений.
    pub fn lsp_complete(&mut self, app: &mut Program, trigger: Option<char>, quiet: bool) {
        let Some(id) = Self::current_window(app).filter(|&id| app.find::<CodeWindow>(id).is_some()) else { return };
        let path = app.find::<CodeWindow>(id).map(|w| w.path()).unwrap_or_default();
        let srv = Srv::for_path(&path).filter(|&s| self.client(s).is_some());
        let Some(srv) = srv else {
            // Без сервера — словарь (для файлов .rs; после «.» и «::» — тоже).
            if path.extension().map(|x| x == "rs").unwrap_or(false) {
                return self.word_complete(app, id, quiet);
            }
            if !quiet {
                self.lsp_target(app);
            }
            return;
        };
        let Some((id, path, pos, srv)) = self.lsp_target(app).filter(|t| t.3 == srv) else { return };
        let lp = self.lsp_pos(app, srv, id, pos);
        let Some(rid) = self.client_mut(srv).map(|c| c.completion(&path, lp, trigger)) else { return };
        // Старые запросы дополнения больше не нужны.
        self.lsp_state.wait.retain(|_, w| !matches!(w, Wait::Completion { .. }));
        self.lsp_state.wait.insert((srv, rid), Wait::Completion { win: id, at: pos, quiet });
    }

    /// Дополнение из словаря проекта (без сервера). Словарь файлов — из
    /// кэша (обновляется не чаще раза в 15 с), слова открытого текста — свежие.
    pub(in crate::ide::lsp_glue) fn word_complete(&mut self, app: &mut Program, win: ViewId, quiet: bool) {
        let Some(dir) = self.base_dir() else { return };
        let fresh = self.words_cache.as_ref().map(|(t, d, _)| *d == dir && t.elapsed() < Duration::from_secs(15)).unwrap_or(false);
        if !fresh {
            self.words_cache = Some((Instant::now(), dir.clone(), crate::words::project_words(&dir)));
        }
        let mut words = self.words_cache.as_ref().map(|(_, _, w)| w.clone()).unwrap_or_default();
        let Some(w) = app.find_mut::<CodeWindow>(win) else { return };
        let ed = w.editor_mut();
        crate::words::idents(&ed.fe.editor.text(), &mut words);
        // Само недописанное слово — не вариант.
        let start = ed.word_start();
        let cur = ed.fe.editor.cursor();
        let typed: String = ed.fe.editor.line(cur.line).chars().skip(start.col).take(cur.col - start.col).collect();
        if words.get(&typed) == Some(&1) && !ed.fe.editor.text().matches(typed.as_str()).nth(1).is_some() {
            words.remove(&typed);
        }
        ed.open_completion(crate::words::items(&words), start, false, quiet);
        if ed.completion.is_none() && !quiet {
            self.say(app, tr("Дополнение: подходящих вариантов нет (сервер LSP не запущен — варианты из файлов проекта).", "No completions found (the language server is not running; RIDE searched project files)."));
        }
    }

    /// Выбран вариант дополнения с правками (`use` …): применить их сразу или
    /// сначала догрузить у сервера (`completionItem/resolve`).
    pub(in crate::ide::lsp_glue) fn take_accepted_completions(&mut self, app: &mut Program) {
        for id in Self::windows::<CodeWindow>(app) {
            let Some(w) = app.find_mut::<CodeWindow>(id) else { continue };
            let Some(item) = w.editor_mut().accepted.take() else { continue };
            let path = w.path();
            let Some(srv) = Srv::for_path(&path).filter(|&s| self.client(s).is_some()) else { continue };
            if !item.edits.is_empty() {
                self.apply_completion_edits(app, srv, id, &item.edits);
            } else if let Some(raw) = &item.resolve {
                self.sync_docs(app, true);
                let Some(rid) = self.client_mut(srv).map(|c| c.resolve_completion(raw)) else { continue };
                self.lsp_state.wait.insert((srv, rid), Wait::Resolve { win: id });
            }
        }
    }

    /// Дополнительные правки варианта (обычно `use` в начале файла); курсор
    /// остаётся у вставленного слова.
    pub(in crate::ide::lsp_glue) fn apply_completion_edits(&mut self, app: &mut Program, srv: Srv, win: ViewId, edits: &[TextEdit]) {
        if edits.is_empty() {
            return;
        }
        let enc = self.encoding(srv);
        let Some(w) = app.find_mut::<CodeWindow>(win) else { return };
        apply_text_edits(&mut w.editor_mut().fe.editor, edits, enc);
        app.put_event(Event::Broadcast(Message::new(crate::cmds::CM_REFRESH)));
        self.sync_docs(app, true);
    }

    /// Показать список дополнения в окне `win` от позиции `at`. `quiet` — при
    /// пустом списке ничего не сообщать (автодополнение при наборе).
    #[allow(clippy::too_many_arguments)]
    pub(in crate::ide::lsp_glue) fn show_completion(
        &mut self,
        app: &mut Program,
        srv: Srv,
        win: ViewId,
        at: Pos,
        items: Vec<crate::lsp::CompletionItem>,
        incomplete: bool,
        quiet: bool,
    ) {
        let enc = self.encoding(srv);
        let Some(w) = app.find_mut::<CodeWindow>(win) else { return };
        let ed = w.editor_mut();
        let cur = ed.fe.editor.cursor();
        // Курсор ушёл на другую строку или левее места запроса — ответ устарел.
        if cur.line != at.line || cur.col < at.col {
            return;
        }
        // Начало замены: из textEdit первого варианта, иначе — начало слова.
        let line = ed.fe.editor.line(cur.line);
        let ws = ed.word_start();
        let start = items
            .iter()
            .find_map(|i| i.range)
            .filter(|r| r.start.line == cur.line)
            .map(|r| Pos::new(cur.line, col_from_lsp(&line, r.start.col, enc)))
            .filter(|p| p.col <= cur.col && p.col >= ws.col.min(at.col))
            .unwrap_or(ws);
        ed.open_completion(items, start, incomplete, quiet);
        if ed.completion.is_none() && !quiet {
            self.say(app, tr("Дополнение: подходящих вариантов нет.", "No completions found."));
        }
    }
}
