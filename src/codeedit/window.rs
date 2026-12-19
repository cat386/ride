//! Окно редактора кода: редактор, полосы прокрутки, номера строк.

use tvision::*;

use std::path::{Path, PathBuf};

use crate::toolwins::MsgKind;

use super::{disk_stamp, CodeEditor, Gutter, GUTTER_W};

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
        let hsb = win.add(ScrollBar::new(Rect::new(18, size.y - 1, size.x - 2, size.y)));
        let vsb = win.standard_scroll_bar(true);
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

    /// Обновить полосу номеров и заголовок.
    fn sync(&mut self) {
        let (top, count, cur, title) = {
            let ce = self.editor();
            let e = &ce.fe.editor;
            let path = &ce.fe.file_name;
            let title = if path.as_os_str().is_empty() {
                "Без имени".to_string()
            } else {
                match &self.base {
                    Some(b) => path.strip_prefix(b).map(|p| p.display().to_string()).unwrap_or_else(|_| path.display().to_string()),
                    None => path.display().to_string(),
                }
            };
            (e.delta.y.max(0) as usize, e.line_count(), e.cursor().line, title)
        };
        let gid = self.gutter_id;
        if let Some(g) = self.win.group.find_mut::<Gutter>(gid) {
            g.top = top;
            g.count = count;
            g.cur = cur;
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
        self.win.handle_window_event(ev, ctx);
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
