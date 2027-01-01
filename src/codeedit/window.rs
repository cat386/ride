//! Окно редактора кода: редактор, полосы прокрутки, номера строк.

use crate::i18n::tr;
use tvision::*;

use std::path::{Path, PathBuf};

use crate::toolwins::MsgKind;

use super::{disk_stamp, gutter::fold_columns, CodeEditor, Gutter, GUTTER_W};

/// Окно редактора кода.
pub struct CodeWindow {
    /// Окно tvision: рамка, заголовок, номер.
    pub win: Window,
    /// Редактор кода внутри окна.
    pub editor_id: ViewId,
    /// Полоса номеров строк слева от редактора.
    pub gutter_id: ViewId,
    /// Каталог проекта — заголовок окна показывается относительно него.
    pub base: Option<PathBuf>,
}

impl CodeWindow {
    /// Окно для файла `path` с номером `number` (Alt+цифра): полосы прокрутки,
    /// индикатор позиции, полоса номеров и редактор.
    pub fn new(bounds: Rect, path: &Path, number: i16, base: Option<PathBuf>) -> Self {
        let mut win = Window::new(bounds, "", number);
        win.group.vs.options |= of::TILEABLE;
        let size = win.group.vs.size;
        let vsb = win.standard_scroll_bar(true);
        let mut hsb = ScrollBar::new(Rect::new(18, size.y - 1, size.x - 2, size.y));
        hsb.vs.state &= !sf::VISIBLE;
        let hsb = win.add(hsb);
        let ind = win.add(Indicator::new(Rect::new(2, size.y - 1, 16, size.y)));
        let gutter_id = win.add(Gutter::new(Rect::new(1, 1, 1 + GUTTER_W, size.y - 1)));
        let ed = CodeEditor::new(Rect::new(1 + GUTTER_W, 1, size.x - 1, size.y - 1), Some(hsb), Some(vsb), Some(ind), path);
        let editor_id = win.add(ed);
        let mut w = CodeWindow { win, editor_id, gutter_id, base };
        w.sync();
        w
    }

    /// Редактор окна.
    pub fn editor(&self) -> &CodeEditor {
        self.win.group.find::<CodeEditor>(self.editor_id).unwrap()
    }

    /// Редактор окна для изменения.
    pub fn editor_mut(&mut self) -> &mut CodeEditor {
        let id = self.editor_id;
        self.win.group.find_mut::<CodeEditor>(id).unwrap()
    }

    /// Путь файла (пустой — безымянный).
    pub fn path(&self) -> PathBuf {
        self.editor().fe.file_name.clone()
    }

    /// Перейти к строке и столбцу (нумерация с 1).
    pub fn goto(&mut self, line: usize, col: usize) {
        let e = &mut self.editor_mut().fe.editor;
        let p = Pos::new(line.saturating_sub(1), col.saturating_sub(1));
        e.set_select(p, p);
        e.track_cursor(true);
        let editor = self.editor_mut();
        editor.wrap.sync(&mut editor.fe.editor, true);
        self.sync();
    }

    pub(crate) fn toggle_fold(&mut self, line: usize, nearest: bool) -> bool {
        let changed = self.editor_mut().toggle_fold(line, nearest);
        if changed {
            self.sync();
        }
        changed
    }

    pub(crate) fn set_all_folds(&mut self, close: bool) -> bool {
        let changed = self.editor_mut().set_all_folds(close);
        if changed {
            self.sync();
        }
        changed
    }

    pub(crate) fn poll_folds(&mut self) -> bool {
        if self.editor_mut().poll_folds() {
            self.sync();
            return true;
        }
        false
    }

    pub(crate) fn apply_folding_ranges(&mut self, ranges: Vec<(usize, usize)>) {
        self.editor_mut().apply_folding_ranges(ranges);
        self.sync();
    }

    /// Пометки ошибок и предупреждений.
    pub fn set_marks(&mut self, marks: Vec<(usize, MsgKind)>) {
        let id = self.gutter_id;
        if let Some(g) = self.win.group.find_mut::<Gutter>(id) {
            g.marks = marks;
        }
    }

    /// Файл переименован на диске: окно показывает новый путь.
    pub fn set_path(&mut self, p: &Path) {
        let e = self.editor_mut();
        e.fe.file_name = p.to_path_buf();
        e.disk = disk_stamp(p);
        self.sync();
    }

    /// Точки останова (номера строк с 0).
    pub fn set_breakpoints(&mut self, lines: Vec<usize>) {
        let id = self.gutter_id;
        if let Some(g) = self.win.group.find_mut::<Gutter>(id) {
            if g.breaks != lines {
                g.breaks = lines;
            }
        }
    }

    /// Отметить строку остановки отладчика (с 0).
    pub(crate) fn set_execution_line(&mut self, line: Option<usize>) -> bool {
        let Some(gutter) = self.win.group.find_mut::<Gutter>(self.gutter_id) else { return false };
        if gutter.execution == line {
            return false;
        }
        gutter.execution = line;
        true
    }

    /// Обновить полосу номеров и заголовок.
    fn sync(&mut self) {
        let (top, count, cur, page, scroll, horizontal, wrap, title) = {
            let ce = self.editor();
            let e = &ce.fe.editor;
            let path = &ce.fe.file_name;
            let title = if path.as_os_str().is_empty() {
                tr("Без имени", "Untitled").to_string()
            } else {
                match &self.base {
                    Some(b) => path.strip_prefix(b).map(|p| p.display().to_string()).unwrap_or_else(|_| path.display().to_string()),
                    None => path.display().to_string(),
                }
            };
            (e.delta.y.max(0) as usize, e.line_count(), e.cursor().line, e.vs.size.y, ce.wrap_scroll, ce.horizontal_scroll, ce.wrap.enabled, title)
        };
        let gid = self.gutter_id;
        if let Some(g) = self.win.group.find_mut::<Gutter>(gid) {
            g.top = top;
            g.count = count;
            g.cur = cur;
        }
        if let Some(scroll) = scroll.and_then(|id| self.win.group.find_mut::<ScrollBar>(id)) {
            scroll.set_params(top as i32, 0, count.saturating_sub(1) as i32, (page - 1).max(1), 1);
        }
        if let Some(bar) = horizontal.and_then(|id| self.win.group.find_mut::<ScrollBar>(id)) {
            bar.set_state(sf::VISIBLE, !wrap);
        }
        if self.win.title != title {
            self.win.title = title;
        }
    }
}

impl View for CodeWindow {
    tvision::impl_group_basics!(win.group);

    fn as_window(&self) -> Option<&Window> {
        Some(&self.win)
    }

    fn draw(&self, dc: &mut DrawCtx) {
        if let Some(gutter) = self.win.group.find::<Gutter>(self.gutter_id) {
            let rows = self.editor().visual_rows();
            gutter.visual.replace(rows.into_iter().map(|row| (row.line, row.part == 0, self.editor().fold_mark(row.line))).collect());
        }
        self.win.draw_window(dc);
    }

    fn palette(&self) -> &'static [u8] {
        self.win.palette
    }

    fn set_state(&mut self, flag: u16, enable: bool) {
        self.win.set_window_state(flag, enable);
    }

    fn handle_event(&mut self, ev: &mut Event, ctx: &mut Ctx) {
        let id = self.vs().id;
        if matches!(ev, Event::Command(m) if m.command == cm::CLOSE && (m.info == Info::None || m.info == Info::Id(id)))
            && self.editor().fe.editor.modified
            && self.editor_mut().defer_format(ctx, cm::CLOSE, Some(id))
        {
            ev.clear();
            return;
        }
        if let Event::MouseDown(mouse) = ev {
            if mouse.buttons & tvision::event::MB_LEFT != 0 && self.vs().is_active() {
                let local = self.vs().make_local(mouse.pos);
                if fold_columns(GUTTER_W).contains(&(local.x - 1)) && local.y > 0 {
                    if let Some(row) = self.editor().visual_rows().get((local.y - 1) as usize) {
                        if row.part == 0 && self.toggle_fold(row.line, false) {
                            ev.clear();
                            return;
                        }
                    }
                }
            }
        }
        let width = self.editor().vs().size.x;
        self.win.handle_window_event(ev, ctx);
        if !self.editor().wrap.enabled && self.editor().vs().size.x != width {
            self.editor_mut().resync(ctx);
        }
        self.sync();
    }

    fn valid(&mut self, command: u16, ctx: &mut Ctx) -> bool {
        if command == cm::QUIT && self.editor().fe.editor.modified && self.editor_mut().defer_format(ctx, command, None) {
            return false;
        }
        self.win.group.valid(command, ctx)
    }

    fn size_limits(&self, owner_size: Point) -> (Point, Point) {
        (Point::new(24, 6), owner_size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tvision::platform::HeadlessBackend;

    #[test]
    fn execution_marker_overlays_breakpoint_and_is_independent_of_cursor_at_80x24() {
        let mut app = Program::new(Box::new(HeadlessBackend::new(80, 24)), Some(crate::ide::menu_bar()), Some(crate::ide::status_line()));
        let mut window = CodeWindow::new(app.desktop().group.vs.extent(), Path::new(""), 1, None);
        window.editor_mut().fe.editor.insert_text("first\nsecond\nthird\nfourth\n", false);
        window.goto(4, 1);
        window.set_breakpoints(vec![1]);
        assert!(window.set_execution_line(Some(1)));
        let id = crate::dialogs::insert(&mut app, window);
        let marker_is_on_second_row = |app: &mut Program, marker: char| {
            app.redraw();
            app.screen_text().lines().any(|line| {
                line.split_once(marker)
                    .and_then(|(_, tail)| tail.split_once('│'))
                    .is_some_and(|(number, text)| number.trim() == "2" && text.contains("second"))
            })
        };
        assert!(marker_is_on_second_row(&mut app, '▶'));
        let window = app.find_mut::<CodeWindow>(id).unwrap();
        assert_eq!(window.editor().fe.editor.cursor().line, 3);
        assert!(window.set_execution_line(None));
        assert!(marker_is_on_second_row(&mut app, '♦'));
        assert!(!app.screen_text().contains('▶'));
    }
}
