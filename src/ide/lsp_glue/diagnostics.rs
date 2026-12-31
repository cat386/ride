//! Диагностики LSP: подчёркивания и пометки в окнах кода, подсказка в строке
//! состояния, список замечаний и окно «Ошибки и предупреждения».

use crate::i18n::tr;
use super::imports::*;
impl Ide {
    // Диагностика
    // ------------------------------------------------------------------

    /// Диагностики файла `p` (если сервер о нём что-то прислал).
    pub(in crate::ide::lsp_glue) fn diags_for(&self, p: &Path) -> Option<&Vec<Diagnostic>> {
        self.lsp_state.diags.get(p).or_else(|| self.lsp_state.diags.iter().find(|(k, _)| same_file(k, p)).map(|(_, v)| v))
    }

    /// Кодировка столбцов сервера `srv`.
    pub(in crate::ide::lsp_glue) fn encoding(&self, srv: Srv) -> Encoding {
        self.client(srv).map(|c| c.encoding).unwrap_or(Encoding::Utf16)
    }

    /// Кодировка столбцов сервера, отвечающего за файл.
    pub(in crate::ide::lsp_glue) fn encoding_for(&self, p: &Path) -> Encoding {
        Srv::for_path(p).map(|s| self.encoding(s)).unwrap_or(Encoding::Utf16)
    }

    /// Разнести диагностики по окнам: полоса номеров и подсветка в тексте.
    /// Для файлов, о которых сервер прислал диагностику, она заменяет
    /// пометки последней сборки (она свежее).
    pub fn apply_diags(&mut self, app: &mut Program) {
        self.lsp_state.diags_dirty = false;
        self.problems_dirty = true;
        for id in Self::windows::<CodeWindow>(app) {
            let Some(path) = app.find::<CodeWindow>(id).map(|w| w.path()) else { continue };
            let enc = self.encoding_for(&path);
            let lsp = self.diags_for(&path).cloned();
            let build = self.marks.iter().find(|(k, _)| same_file(k, &path)).map(|(_, v)| v.clone()).unwrap_or_default();
            let Some(w) = app.find_mut::<CodeWindow>(id) else { continue };
            match lsp {
                Some(list) => {
                    let mut marks: Vec<(usize, MsgKind)> = Vec::new();
                    let mut under = Vec::new();
                    let mut hover_diags = Vec::new();
                    for d in list.iter().filter(|d| d.severity <= Severity::Warning) {
                        let error = d.severity == Severity::Error;
                        let kind = if error { MsgKind::Error } else { MsgKind::Warning };
                        match marks.iter_mut().find(|(l, _)| *l == d.range.start.line) {
                            Some(m) if error => m.1 = MsgKind::Error,
                            Some(_) => {}
                            None => marks.push((d.range.start.line, kind)),
                        }
                        let diagnostic = crate::hover::Diagnostic::new(w.editor(), d, enc);
                        under.extend(diagnostic.spans.iter().copied());
                        hover_diags.push(diagnostic);
                    }
                    w.set_marks(marks);
                    w.editor_mut().diags = under;
                    w.editor_mut().hover_diags = hover_diags;
                }
                None => {
                    w.set_marks(build);
                    w.editor_mut().diags.clear();
                    w.editor_mut().hover_diags.clear();
                }
            }
        }
    }

    /// Сообщение диагностики строки под курсором — в строку состояния.
    pub(in crate::ide::lsp_glue) fn update_diag_hint(&mut self, app: &mut Program) {
        let mut text = String::new();
        if let Some(w) = Self::current_window(app).and_then(|id| app.find::<CodeWindow>(id)) {
            let line = w.editor().fe.editor.cursor().line;
            if let Some(list) = self.diags_for(&w.path()) {
                let mut on: Vec<&Diagnostic> = list.iter().filter(|d| d.range.start.line <= line && line <= d.range.end.line).collect();
                on.sort_by_key(|d| d.severity);
                if let Some(d) = on.first() {
                    let mark = if d.severity == Severity::Error { "■" } else { "▲" };
                    text = format!("{} {}", mark, d.message.lines().next().unwrap_or(""));
                }
            }
        }
        // Подсказка сигнатуры важнее: она нужна, пока набираются аргументы.
        if let Some(sig) = self.signature_hint(app) {
            text = sig;
        }
        let mut h = self.lsp_state.hint.borrow_mut();
        if *h != text {
            *h = text;
        }
    }

    /// Все диагностики сервера — в окно сообщений (Enter — к месту).
    pub fn list_diagnostics(&mut self, app: &mut Program) {
        if !self.any_lsp() {
            return self.say_localized(app, crate::ui_variants!("Сервер LSP не запущен.", "The language server is not running."));
        }
        let mut all: Vec<(PathBuf, Diagnostic)> =
            self.lsp_state.diags.iter().flat_map(|(p, v)| v.iter().map(move |d| (p.clone(), d.clone()))).collect();
        all.sort_by(|a, b| (a.1.severity, &a.0, a.1.range.start).cmp(&(b.1.severity, &b.0, b.1.range.start)));
        let base = self.base_dir();
        self.msgs(app).clear();
        self.say(
            app,
            &crate::ui_format!("— Диагностика сервера LSP: {}", "— Language server diagnostics: {}", if all.is_empty() { tr("замечаний нет", "no issues").to_string() } else { crate::ui_format!("{} шт.", "{} issues", all.len()) }),
        );
        for (p, d) in all {
            let line_text = self.line_text(app, &p, d.range.start.line);
            let col = col_from_lsp(&line_text, d.range.start.col, self.encoding_for(&p)) + 1;
            let shown =
                base.as_ref().and_then(|b| p.strip_prefix(b).ok()).map(|r| r.display().to_string()).unwrap_or_else(|| p.display().to_string());
            let sev = match d.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
                Severity::Info => "info",
                Severity::Hint => "hint",
            };
            let code = if d.code.is_empty() { String::new() } else { format!("[{}]", d.code) };
            let kind = match d.severity {
                Severity::Error => MsgKind::Error,
                Severity::Warning => MsgKind::Warning,
                _ => MsgKind::Note,
            };
            let msg = d.message.lines().next().unwrap_or("").to_string();
            self.msgs(app).push(MsgEntry {
                text: format!("{}:{}:{}: {}{}: {}", shown, d.range.start.line + 1, col, sev, code, msg),
                kind,
                loc: Some((p.display().to_string(), d.range.start.line + 1, col)),
            });
        }
        if let Some(id) = self.messages {
            app.focus(id);
        }
    }

    /// Все ошибки и предупреждения для окна «Ошибки и предупреждения»:
    /// диагностика сервера LSP и (для остальных файлов) последней сборки.
    pub(in crate::ide) fn collect_problems(&self, app: &Program) -> Vec<Problem> {
        let mut v = self.build_problems();
        let base = self.base_dir();
        for (p, list) in &self.lsp_state.diags {
            let mut text_cache: HashMap<usize, String> = HashMap::new();
            for d in list {
                let kind = match d.severity {
                    Severity::Error => MsgKind::Error,
                    Severity::Warning => MsgKind::Warning,
                    _ => continue,
                };
                let lt = text_cache.entry(d.range.start.line).or_insert_with(|| self.line_text(app, p, d.range.start.line));
                let col = col_from_lsp(lt, d.range.start.col, self.encoding_for(p)) + 1;
                let shown = base
                    .as_ref()
                    .and_then(|b| p.strip_prefix(b).ok())
                    .map(|r| r.display().to_string())
                    .unwrap_or_else(|| p.display().to_string())
                    .replace('\\', "/");
                let code = if d.code.is_empty() { String::new() } else { format!("[{}] ", d.code) };
                let msg = d.message.lines().next().unwrap_or("").to_string();
                v.push(Problem { kind, path: p.clone(), shown, line: d.range.start.line + 1, col, text: format!("{}{}", code, msg), source: "LSP" });
            }
        }
        v
    }

    /// Строка файла: из открытого редактора, иначе с диска.
    pub(in crate::ide::lsp_glue) fn line_text(&self, app: &Program, p: &Path, line: usize) -> String {
        for id in Self::windows::<CodeWindow>(app) {
            if let Some(w) = app.find::<CodeWindow>(id) {
                if same_file(&w.path(), p) {
                    let e = &w.editor().fe.editor;
                    return if line < e.line_count() { e.line(line) } else { String::new() };
                }
            }
        }
        std::fs::read_to_string(p).ok().and_then(|s| s.lines().nth(line).map(|l| l.to_string())).unwrap_or_default()
    }

    // ------------------------------------------------------------------
}
