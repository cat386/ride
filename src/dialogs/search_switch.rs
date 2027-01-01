//! Диалог быстрого поиска с независимым запросом для каждого режима.

use crate::i18n::tr;
use tvision::*;

use super::{PickItem, QuickList};
use crate::cmds::HC_QUICK_SEARCH;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SearchMode {
    Files,
    FileSymbols,
    ProjectSymbols,
    Commands,
}

impl SearchMode {
    const ALL: [Self; 4] = [Self::Files, Self::FileSymbols, Self::ProjectSymbols, Self::Commands];

    pub fn index(self) -> usize {
        self as usize
    }
}

pub(crate) const PREVIEW_LINES: usize = 5;

struct PreviewPane {
    vs: ViewState,
    lines: Vec<String>,
}

impl View for PreviewPane {
    tvision::impl_view_basics!();

    fn draw(&self, dc: &mut DrawCtx) {
        let width = self.vs.size.x.max(0) as usize;
        let mut row = DrawBuffer::new(width);
        for y in 0..self.vs.size.y {
            let text = self.lines.get(y as usize).map_or("", String::as_str);
            let color = dc.color(1);
            row.move_char(0, ' ', color, width);
            row.move_str(0, text, color);
            dc.write_line(0, y, self.vs.size.x, 1, &row);
        }
    }
}

pub(crate) struct QuickSearch {
    dialog: Dialog,
    pub mode: SearchMode,
    lists: [ViewId; 4],
    header: ViewId,
    footer: ViewId,
    preview: ViewId,
    pub(crate) preview_enabled: bool,
    loading: [bool; 4],
    pub accept_when_ready: bool,
}

impl QuickSearch {
    pub fn new(area: Rect, mode: SearchMode, word: &str, preview_enabled: bool) -> Self {
        let w = (area.width() - 4).clamp(38, 100);
        let h = (area.height() - 2).clamp(9, 24);
        let mut dialog = Dialog::centered(w, h, tr("Быстрый поиск", "Quick Search"));
        dialog.win.group.vs.help_ctx = HC_QUICK_SEARCH;
        let header = dialog.add(StaticText::new(Rect::new(1, 1, w - 1, 2), ""));
        let lists = SearchMode::ALL.map(|kind| {
            let query = if kind == SearchMode::ProjectSymbols { word } else { "" };
            let mut list = QuickList::new(Vec::new(), query);
            list.vs.set_bounds(Rect::new(1, 2, w - 1, h - 2));
            if kind == SearchMode::ProjectSymbols {
                list.server_filtered(!word.is_empty());
            }
            list.set_source(Vec::new(), tr("Загрузка…", "Loading…"));
            dialog.add(list)
        });
        let footer = dialog.add(StaticText::new(Rect::new(1, h - 2, w - 1, h - 1), ""));
        let preview = dialog.add(PreviewPane { vs: ViewState::new(Rect::default()), lines: Vec::new() });
        let mut view = Self { dialog, mode, lists, header, footer, preview, preview_enabled, loading: [true; 4], accept_when_ready: false };
        view.show(mode);
        view
    }

    fn show(&mut self, mode: SearchMode) {
        self.mode = mode;
        self.accept_when_ready = false;
        let names = [tr("Файлы", "Files"), tr("Символы файла", "File symbols"), tr("Символы проекта", "Project symbols"), tr("Команды", "Commands")];
        if let Some(header) = self.dialog.win.group.find_mut::<StaticText>(self.header) {
            header.text = names
                .iter()
                .enumerate()
                .map(|(i, name)| if i == mode.index() { format!("[{name}]") } else { (*name).into() })
                .collect::<Vec<_>>()
                .join("  ");
        }
        for (i, &id) in self.lists.iter().enumerate() {
            if let Some(list) = self.dialog.win.group.find_mut::<QuickList>(id) {
                list.set_state(sf::VISIBLE, i == mode.index());
            }
        }
        self.dialog.select(self.lists[mode.index()]);
        self.layout_preview();
    }

    pub(crate) fn previews_selection(&self) -> bool {
        self.preview_enabled && self.mode != SearchMode::Commands
    }

    fn layout_preview(&mut self) {
        let show = self.previews_selection();
        let size = self.dialog.vs().size;
        let bottom = size.y - 2;
        let split = if show { (bottom - PREVIEW_LINES as i32 - 1).max(5) } else { bottom };
        if let Some(list) = self.dialog.win.group.find_mut::<QuickList>(self.lists[self.mode.index()]) {
            list.change_bounds(Rect::new(1, 2, size.x - 1, split));
            list.fit_selection();
        }
        if let Some(pane) = self.dialog.win.group.find_mut::<PreviewPane>(self.preview) {
            pane.change_bounds(Rect::new(1, split, size.x - 1, bottom));
            pane.set_state(sf::VISIBLE, show);
        }
        if let Some(footer) = self.dialog.win.group.find_mut::<StaticText>(self.footer) {
            footer.text = if self.mode == SearchMode::Commands {
                tr("Tab / Shift+Tab — режим   Enter — выбрать   Esc — закрыть", "Tab / Shift+Tab — mode   Enter — select   Esc — close")
            } else if self.mode == SearchMode::FileSymbols {
                tr("Tab / Shift+Tab — режим  ←/→ ветви  Enter — переход  Esc — закрыть  F4 вид", "Tab / Shift+Tab — mode  ←/→ branches  Enter — go  Esc — close  F4 preview")
            } else {
                tr("Tab / Shift+Tab — режим  Enter — выбрать  Esc — закрыть  F4 — просмотр", "Tab / Shift+Tab — mode  Enter — select  Esc — close  F4 — preview")
            }.into();
        }
    }

    pub(crate) fn set_preview(&mut self, lines: Vec<String>) -> bool {
        let Some(pane) = self.dialog.win.group.find_mut::<PreviewPane>(self.preview) else { return false };
        if pane.lines == lines {
            return false;
        }
        pane.lines = lines;
        true
    }

    pub fn query(&self, mode: SearchMode) -> &str {
        &self.dialog.win.group.find::<QuickList>(self.lists[mode.index()]).unwrap().query
    }

    pub fn selected(&self) -> Option<usize> {
        self.dialog.win.group.find::<QuickList>(self.lists[self.mode.index()])?.selected()
    }

    pub fn set_outline(&mut self, items: Vec<PickItem>, parents: Vec<Option<usize>>, active: Option<usize>) {
        let mode = SearchMode::FileSymbols;
        self.loading[mode.index()] = false;
        if let Some(list) = self.dialog.win.group.find_mut::<QuickList>(self.lists[mode.index()]) {
            list.set_outline(items, parents, active, tr("Символы не найдены.", "No symbols found."));
        }
    }

    pub fn set_source(&mut self, mode: SearchMode, items: Vec<PickItem>, empty: &str, loading: bool) {
        self.loading[mode.index()] = loading;
        if let Some(list) = self.dialog.win.group.find_mut::<QuickList>(self.lists[mode.index()]) {
            list.set_source(items, empty);
        }
    }
}

impl View for QuickSearch {
    tvision::impl_group_basics!(dialog.win.group);

    fn as_window(&self) -> Option<&Window> {
        Some(&self.dialog.win)
    }

    fn as_window_mut(&mut self) -> Option<&mut Window> {
        Some(&mut self.dialog.win)
    }

    fn draw(&self, dc: &mut DrawCtx) {
        self.dialog.draw(dc);
    }

    fn palette(&self) -> &'static [u8] {
        self.dialog.palette()
    }

    fn set_state(&mut self, flag: u16, enable: bool) {
        self.dialog.set_state(flag, enable);
    }

    fn handle_event(&mut self, ev: &mut Event, ctx: &mut Ctx) {
        if let Event::KeyDown(key) = ev {
            if self.mode != SearchMode::Commands && key.is(kb::f(4)) {
                self.preview_enabled = !self.preview_enabled;
                self.layout_preview();
                ev.clear();
                return;
            }
            let direct = [
                (kb::ctrl('P'), SearchMode::Files),
                (kb::ctrl_f(12), SearchMode::FileSymbols),
                (kb::ctrl('N'), SearchMode::ProjectSymbols),
                (kb::ctrl_f(10), SearchMode::Commands),
            ]
            .into_iter()
            .find(|(shortcut, _)| key.is(*shortcut));
            if let Some((_, mode)) = direct {
                self.show(mode);
                ev.clear();
                return;
            }
        }
        if let Event::KeyDown(key) = ev {
            let backwards = key.is(KeyEvent::new(Key::Tab, Mods::SHIFT));
            if backwards || key.is(kb::key(Key::Tab)) {
                let step = if backwards { SearchMode::ALL.len() - 1 } else { 1 };
                self.show(SearchMode::ALL[(self.mode.index() + step) % SearchMode::ALL.len()]);
                ev.clear();
                return;
            }
        }
        if matches!(ev, Event::KeyDown(k) if k.key == Key::Enter && k.mods == Mods::NONE) || ev.command() == Some(cm::OK) {
            if self.loading[self.mode.index()] {
                self.accept_when_ready = true;
            } else if self.selected().is_some() {
                ctx.end_modal(cm::OK);
            }
            ev.clear();
            return;
        }
        let edit = matches!(ev, Event::KeyDown(k) if !k.mods.ctrl && !k.mods.alt && matches!(k.key, Key::Char(_) | Key::Backspace));
        let before = (edit && self.mode == SearchMode::ProjectSymbols).then(|| self.query(self.mode).to_owned());
        self.dialog.handle_event(ev, ctx);
        if edit {
            self.accept_when_ready = false;
            if before.is_some_and(|query| query.trim() != self.query(self.mode).trim()) {
                self.set_source(self.mode, Vec::new(), tr("Поиск символов…", "Searching for symbols…"), true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tvision::platform::HeadlessBackend;

    #[test]
    fn quick_search_dialog_remembers_each_query_and_fits_80x24() {
        let mut backend = HeadlessBackend::new(80, 24);
        backend.esc_budget = 0;
        let mut app = Program::new(Box::new(backend), Some(crate::ide::menu_bar()), Some(crate::ide::status_line()));
        let extent = app.desktop().group.vs.extent();
        let start = QuickSearch::new(extent, SearchMode::Files, "", false);
        for key in [
            kb::key(Key::Char('m')),
            kb::key(Key::Tab),
            kb::key(Key::Char('s')),
            kb::key(Key::BackTab),
            kb::ctrl_f(10),
            kb::key(Key::Char('c')),
            kb::ctrl('p'),
            kb::key(Key::Esc),
        ] {
            app.put_event(Event::KeyDown(key));
        }
        let mut modes = Vec::new();
        let (command, window) = app.exec_dialog_idle(crate::dialogs::flat(start), |app, id| {
            let mode = app.find::<QuickSearch>(id).unwrap().mode;
            if modes.last() != Some(&mode) {
                modes.push(mode);
            }
            app.redraw();
            let screen = app.screen_text();
            assert!(screen.contains("Tab / Shift+Tab"), "{screen}");
            assert!(screen.contains(tr("Esc — закрыть", "Esc — close")), "{screen}");
            None
        });
        assert!(command == cm::CANCEL);
        assert!(modes == [SearchMode::Files, SearchMode::FileSymbols, SearchMode::Files, SearchMode::Commands, SearchMode::Files]);
        assert_eq!(window.query(SearchMode::Files), "m");
        assert_eq!(window.query(SearchMode::FileSymbols), "s");
        assert_eq!(window.query(SearchMode::Commands), "c");
    }
}
