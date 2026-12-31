//! Выпадающий список открытых файлов в строке меню.

use crate::i18n::tr;
use tvision::event::{cm, Event, Key, Mods, MB_LEFT};
use tvision::widgets::window::wf;
use tvision::*;

/// Файл, который показывается в меню выбора открытого редактора.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SelectorFile {
    pub id: ViewId,
    pub name: String,
    pub path: String,
    pub modified: bool,
}

/// Подписи элементов выпадающего списка.
pub(crate) fn selector_rows(files: &[SelectorFile]) -> Vec<String> {
    files
        .iter()
        .map(|file| {
            let mark = if file.modified { "* " } else { "" };
            if file.path.is_empty() {
                format!("{mark}{}", file.name)
            } else {
                format!("{mark}{} — {}", file.name, file.path)
            }
        })
        .collect()
}

/// Кнопка выбора файла и всплывающий список с путями.
pub(crate) struct OpenFilesSelector {
    vs: ViewState,
    files: Vec<SelectorFile>,
    active: Option<ViewId>,
}

impl OpenFilesSelector {
    pub(crate) const WIDTH: i32 = 28;
    const POPUP_TAG: u16 = 1;

    pub(crate) fn new(bounds: Rect) -> Self {
        let mut vs = ViewState::new(bounds);
        vs.options |= of::SELECTABLE | of::FIRST_CLICK;
        OpenFilesSelector { vs, files: Vec::new(), active: None }
    }

    pub(crate) fn set_files(&mut self, files: Vec<SelectorFile>, active: Option<ViewId>) {
        if self.files == files && self.active == active {
            return;
        }
        self.files = files;
        self.active = active;
        if self.files.is_empty() {
            self.vs.state |= sf::DISABLED;
        } else {
            self.vs.state &= !sf::DISABLED;
        }
    }

    fn show_popup(&self, ctx: &mut Ctx) {
        Self::open_popup(ctx, self.vs.id, self.files.clone(), self.active);
    }

    pub(crate) fn open_popup(ctx: &mut Ctx, anchor: ViewId, files: Vec<SelectorFile>, active: Option<ViewId>) {
        let rows = selector_rows(&files);
        if rows.is_empty() {
            return;
        }
        let selected = active.and_then(|id| files.iter().position(|file| file.id == id)).unwrap_or(0);
        let targets = files.iter().map(|file| file.id).collect();
        ctx.with_program(move |app| {
            let screen = app.desktop().group.vs.size;
            let width = (rows.iter().map(|row| tvision::text::str_width(row) as i32).max().unwrap_or(1) + 4).clamp(12, screen.x.max(12));
            let height = (rows.len() as i32 + 2).clamp(3, 12).min(screen.y.max(3));
            let popup = FileSelectorPopup::new(Rect::new(0, 0, width, height), rows, targets, selected);
            let place = Box::new(move |r: Rect, _owner: Point| {
                let x = r.a.x.min(screen.x - width).max(0);
                let mut y = r.b.y;
                if y + height > screen.y {
                    y = (r.a.y - height).max(0);
                }
                Rect::new(x, y, x + width.min(screen.x), y + height.min(screen.y))
            });
            app.ctx.exec_placed(Box::new(popup), Some(anchor), Self::POPUP_TAG, anchor, place);
        });
    }
}

impl View for OpenFilesSelector {
    tvision::impl_view_basics!();

    fn palette(&self) -> &'static [u8] {
        tvision::color::palettes::MENU_VIEW
    }

    fn draw(&self, dc: &mut DrawCtx) {
        let width = self.vs.size.x.max(0) as usize;
        let mut row = DrawBuffer::new(width);
        row.move_char(0, ' ', dc.color(1), width);
        let label = self
            .active
            .and_then(|id| self.files.iter().find(|file| file.id == id))
            .map(|file| format!(" {}{}  ▾", if file.modified { "*" } else { "" }, file.name))
            .unwrap_or_else(|| tr(" Файлы  ▾", " Files  ▾").into());
        row.move_str(0, &label, dc.color(1));
        dc.write_line(0, 0, self.vs.size.x, 1, &row);
    }

    fn handle_event(&mut self, ev: &mut Event, ctx: &mut Ctx) {
        if matches!(ev, Event::MouseDown(m) if m.buttons & MB_LEFT != 0) {
            self.show_popup(ctx);
            ev.clear();
        }
    }

    fn exec_result(&mut self, tag: u16, command: u16, view: Box<dyn View>, ctx: &mut Ctx) {
        if tag != Self::POPUP_TAG || command != cm::OK {
            return;
        }
        if let Ok(popup) = view.into_any().downcast::<FileSelectorPopup>() {
            if let Some(id) = popup.selected_target() {
                ctx.focus(id);
            }
        }
    }
}

struct FileSelectorPopup {
    win: Window,
    list: ViewId,
    targets: Vec<ViewId>,
}

impl FileSelectorPopup {
    fn new(bounds: Rect, rows: Vec<String>, targets: Vec<ViewId>, selected: usize) -> Self {
        let mut win = Window::new(bounds, "", 0);
        win.flags = wf::GROW;
        win.palette = tvision::color::palettes::HISTORY_WINDOW;
        win.group.vs.state &= !sf::SHADOW;
        let scroll = win.standard_scroll_bar(true);
        let mut list = ListBox::new(win.interior(), 1, Some(scroll));
        list.palette = tvision::color::palettes::HISTORY_VIEWER;
        list.vs.grow_mode = gf::GROW_HI_X | gf::GROW_HI_Y;
        list.set_items(rows);
        list.focus_item(selected);
        let list = win.add(list);
        win.select(list);
        FileSelectorPopup { win, list, targets }
    }

    fn selected_target(&self) -> Option<ViewId> {
        let index = self.win.group.find::<ListBox>(self.list)?.focused;
        self.targets.get(index).copied()
    }
}

impl View for FileSelectorPopup {
    tvision::impl_group_basics!(win.group);

    fn as_window(&self) -> Option<&Window> {
        Some(&self.win)
    }

    fn as_window_mut(&mut self) -> Option<&mut Window> {
        Some(&mut self.win)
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
        match ev {
            Event::KeyDown(k) if k.key == Key::Enter && k.mods == Mods::NONE => {
                ctx.end_modal(cm::OK);
                ev.clear();
                return;
            }
            Event::KeyDown(k) if k.key == Key::Esc && k.mods == Mods::NONE => {
                ctx.end_modal(cm::CANCEL);
                ev.clear();
                return;
            }
            _ => {}
        }

        let double_click = match ev {
            Event::MouseDown(m) if m.double => {
                let local = self.win.group.vs.make_local(m.pos);
                self.win.group.child(self.list).is_some_and(|v| v.vs().bounds().contains(local))
            }
            _ => false,
        };
        self.win.handle_window_event(ev, ctx);
        if double_click {
            ctx.end_modal(cm::OK);
            ev.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selector_rows_show_modified_state_and_project_relative_path() {
        let files = vec![
            SelectorFile { id: ViewState::new(Rect::default()).id, name: "main.rs".into(), path: "src/main.rs".into(), modified: true },
            SelectorFile { id: ViewState::new(Rect::default()).id, name: "lib.rs".into(), path: "D:\\outside\\lib.rs".into(), modified: false },
        ];
        assert_eq!(selector_rows(&files), ["* main.rs — src/main.rs", "lib.rs — D:\\outside\\lib.rs"]);
    }
}
