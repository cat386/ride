//! Открытие редактора кода и rustfmt.

use super::imports::*;

impl Ide {
    /// Применить настройки среды к редактору (подсветка, скобки, дополнение,
    /// форматирование при сохранении).
    pub(in crate::ide) fn editor_cfg(&self, e: &mut crate::codeedit::CodeEditor) {
        e.hl_line = self.cfg.hl_line;
        e.hl_col = self.cfg.hl_col;
        e.auto_close = self.cfg.auto_close;
        e.auto_complete = self.cfg.auto_complete;
        e.tab_to_spaces = self.cfg.tab_to_spaces;
        e.set_tab_width(self.cfg.tab_width);
        e.set_wrap_lines(self.cfg.wrap_lines);
        e.fmt_cmd = if self.cfg.fmt_on_save { Some(self.cfg.rustfmt.clone()) } else { None };
    }

    /// Собрать ошибки rustfmt из окон и вывести их в сообщения.
    pub(in crate::ide) fn collect_fmt_errors(&mut self, app: &mut Program) {
        let mut errs = Vec::new();
        for id in Self::windows::<CodeWindow>(app) {
            if let Some(w) = app.find_mut::<CodeWindow>(id) {
                if let Some(e) = w.editor_mut().fmt_error.take() {
                    errs.push((w.path(), e));
                }
            }
        }
        for (p, e) in errs {
            let name = self.project.as_ref().map(|pr| pr.rel(&p)).unwrap_or_else(|| p.display().to_string());
            self.say_localized(app, crate::ui_variants!("rustfmt: {} не отформатирован (сохранён как есть):", "rustfmt: couldn't format {} (saved as is):", name));
            for l in e.lines() {
                let entry = match l.trim_start().strip_prefix("--> <stdin>:") {
                    Some(rest) => {
                        let mut it = rest.split(':').map(|x| x.trim().parse::<usize>().unwrap_or(1));
                        let (ln, col) = (it.next().unwrap_or(1), it.next().unwrap_or(1));
                        MsgEntry { text: format!("  {}:{}:{}", name, ln, col), kind: MsgKind::Error, loc: Some((p.display().to_string(), ln, col)) }
                    }
                    None => parse_cargo_line(&format!("  {}", l)),
                };
                self.msgs(app).push(entry);
            }
        }
    }

    /// Открыть файл в окне кода (или перейти к уже открытому) и поставить курсор
    /// в `at` — (строка, столбец) с 0. Результат — окно.
    pub fn open_file(&mut self, app: &mut Program, path: &Path, at: Option<(usize, usize)>) -> Option<ViewId> {
        if self.start_page.is_some() {
            self.dismiss_start(app);
            self.ensure_tools(app);
        }
        let abs = if path.as_os_str().is_empty() { PathBuf::new() } else { tvision::widgets::editor::absolute(path) };
        let existing = Self::windows::<CodeWindow>(app)
            .into_iter()
            .find(|&id| !abs.as_os_str().is_empty() && app.find::<CodeWindow>(id).map(|w| same_file(&w.path(), &abs)).unwrap_or(false));
        let id = match existing {
            Some(id) => {
                app.focus(id);
                id
            }
            None => {
                let r = self.layout(app)[2];
                let r = if r.width() < 40 || r.height() < 8 { app.desktop().group.vs.extent() } else { r };
                self.win_no = self.win_no % 9 + 1;
                let mut w = CodeWindow::new(r, &abs, self.win_no, self.base_dir());
                if let Some(m) = self.marks.get(&abs) {
                    w.set_marks(m.clone());
                }
                self.editor_cfg(w.editor_mut());
                if let Some(anchors) = self.project.as_ref().and_then(|p| p.folds.get(&p.rel(&abs))) {
                    w.editor_mut().restore_folds(anchors.clone());
                }
                self.lsp_state.diags_dirty = true;
                dialogs::insert(app, w)
            }
        };
        if let Some((l, c)) = at {
            if let Some(w) = app.find_mut::<CodeWindow>(id) {
                w.goto(l, c);
            }
        }
        self.last_editor = Some(id);
        self.mark_debug_execution(app, id);
        Some(id)
    }
}
