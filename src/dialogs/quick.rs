//! Быстрый выбор из длинного списка: набор сразу фильтрует его (файлы
//! проекта, символы). Строка запроса и список — одно представление, чтобы
//! фильтр срабатывал на каждую букву без связки «строка ввода → список».
//!
//! Буквы — в запрос, Backspace — стереть, ↑↓ PgUp PgDn — выбор,
//! Enter (или двойной щелчок) — выбрать, Esc — отмена.

use crate::i18n::tr;
use tvision::layout::{item, HBox, VBox};
use tvision::*;

use super::exec;

/// Строка списка: что показывать и по чему в первую очередь искать
/// (имя файла или символа — совпадение в нём важнее, чем в пути).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickItem {
    /// Что показывать в списке (обычно — путь).
    pub text: String,
    /// Главное для поиска (имя файла или символа).
    pub key: String,
}

impl PickItem {
    /// Строка списка с текстом `text` и ключом поиска `key`.
    pub fn new(text: impl Into<String>, key: impl Into<String>) -> Self {
        PickItem { text: text.into(), key: key.into() }
    }
}

/// Все буквы запроса встречаются в тексте по порядку (не обязательно подряд).
fn subsequence(query: &str, text: &str) -> bool {
    let mut t = text.chars();
    query.chars().all(|q| t.any(|c| c == q))
}

/// Насколько строка подходит к запросу (меньше — лучше; `None` — не
/// подходит). Регистр не важен. Начало имени лучше вхождения в имя, имя —
/// лучше пути, сплошное вхождение — лучше букв вразбивку.
pub fn score(query: &str, it: &PickItem) -> Option<u32> {
    if query.is_empty() {
        return Some(0);
    }
    let q = query.to_lowercase();
    let key = it.key.to_lowercase();
    let text = it.text.to_lowercase();
    if key.starts_with(&q) {
        Some(0)
    } else if key.contains(&q) {
        Some(1)
    } else if text.contains(&q) {
        Some(2)
    } else if subsequence(&q, &key) {
        Some(3)
    } else if subsequence(&q, &text) {
        Some(4)
    } else {
        None
    }
}

/// Тот же текст в другой раскладке (ЙЦУКЕН ↔ QWERTY).
pub fn other_layout(s: &str) -> String {
    s.chars().map(tvision::text::swap_layout).collect()
}

#[derive(Default)]
struct OutlineNode {
    parent: Option<usize>,
    depth: usize,
    branch: bool,
    expanded: bool,
}

/// Строка запроса и отфильтрованный список.
pub struct QuickList {
    /// Состояние представления.
    pub vs: ViewState,
    items: Vec<PickItem>,
    /// Набранный запрос.
    pub query: String,
    /// Номера подходящих строк `items`, лучшие — первыми.
    shown: Vec<usize>,
    focused: usize,
    top: usize,
    empty: String,
    replace_query: bool,
    server_filtered: bool,
    outline: Option<Vec<OutlineNode>>,
}

impl QuickList {
    /// Список из `items`, отфильтрованный по начальному запросу `query`.
    pub fn new(items: Vec<PickItem>, query: &str) -> Self {
        let mut vs = ViewState::new(Rect::default());
        vs.options |= of::SELECTABLE | of::FIRST_CLICK;
        let mut l = QuickList {
            vs,
            items,
            query: query.into(),
            shown: Vec::new(),
            focused: 0,
            top: 0,
            empty: tr("Ничего не найдено", "No results").into(),
            replace_query: false,
            server_filtered: false,
            outline: None,
        };
        l.refilter();
        l
    }

    /// Перестроить список по запросу: лучшие совпадения первыми; если ничего
    /// не нашлось — повторить в другой раскладке.
    fn refilter(&mut self) {
        if self.outline.is_some() {
            self.refilter_outline(self.selected());
            return;
        }
        if self.server_filtered {
            self.shown = (0..self.items.len()).collect();
            self.focused = 0;
            self.top = 0;
            return;
        }
        let matches = |q: &str| -> Vec<(u32, usize)> { self.items.iter().enumerate().filter_map(|(i, it)| score(q, it).map(|s| (s, i))).collect() };
        let mut v = matches(&self.query);
        // Ничего не нашлось — возможно, набрано в другой раскладке («ьфшт» → «main»).
        if v.is_empty() && !self.query.is_empty() {
            v = matches(&other_layout(&self.query));
        }
        // При равенстве — короче и по алфавиту; порядок без запроса — как дали.
        if !self.query.is_empty() {
            v.sort_by(|a, b| (a.0, self.items[a.1].text.len(), &self.items[a.1].text).cmp(&(b.0, self.items[b.1].text.len(), &self.items[b.1].text)));
        }
        self.shown = v.into_iter().map(|(_, i)| i).collect();
        self.focused = 0;
        self.top = 0;
    }

    pub(super) fn set_source(&mut self, items: Vec<PickItem>, empty: &str) {
        self.outline = None;
        self.items = items;
        self.empty = empty.into();
        self.refilter();
    }

    pub(super) fn set_outline(&mut self, items: Vec<PickItem>, parents: Vec<Option<usize>>, active: Option<usize>, empty: &str) {
        let mut nodes: Vec<OutlineNode> = Vec::with_capacity(parents.len());
        for parent in parents {
            let depth = parent.map_or(0, |parent| {
                nodes[parent].branch = true;
                nodes[parent].depth + 1
            });
            nodes.push(OutlineNode { parent, depth, ..OutlineNode::default() });
        }
        let mut selected = active;
        while let Some(index) = selected {
            nodes[index].expanded = true;
            selected = nodes[index].parent;
        }
        self.items = items;
        self.empty = empty.into();
        self.outline = Some(nodes);
        self.refilter_outline(active);
    }

    fn refilter_outline(&mut self, mut preferred: Option<usize>) {
        let Some(nodes) = &self.outline else { return };
        if self.query.is_empty() {
            let mut visible = Vec::with_capacity(nodes.len());
            for node in nodes {
                visible.push(node.parent.is_none_or(|parent| visible[parent] && nodes[parent].expanded));
            }
            self.shown = visible.iter().enumerate().filter_map(|(i, &show)| show.then_some(i)).collect();
            while let Some(i) = preferred.filter(|&i| !visible[i]) {
                preferred = nodes[i].parent;
            }
        } else {
            let scores = |query: &str| self.items.iter().map(|item| score(query, item)).collect::<Vec<_>>();
            let mut matches = scores(&self.query);
            if matches.iter().all(Option::is_none) {
                matches = scores(&other_layout(&self.query));
            }
            let best = matches.iter().flatten().min().copied();
            if best.is_some() && preferred.is_none_or(|i| matches[i] != best) {
                preferred = matches.iter().position(|&score| score == best);
            }
            let mut visible: Vec<_> = matches.iter().map(Option::is_some).collect();
            for (i, node) in nodes.iter().enumerate().rev() {
                if let Some(parent) = node.parent.filter(|_| visible[i]) {
                    visible[parent] = true;
                }
            }
            self.shown = visible.iter().enumerate().filter_map(|(i, &show)| show.then_some(i)).collect();
        }
        self.top = self.top.min(self.shown.len().saturating_sub(self.rows()));
        let row = preferred.and_then(|i| self.shown.iter().position(|&visible| visible == i)).unwrap_or(0);
        self.focused = 0;
        self.move_to(row as isize);
    }

    fn outline_arrow(&mut self, right: bool) {
        let Some(index) = self.selected() else { return };
        let Some(nodes) = &mut self.outline else { return };
        let node = &mut nodes[index];
        if self.query.is_empty() && node.branch && node.expanded != right {
            node.expanded = right;
            self.refilter_outline(Some(index));
        } else if right {
            let next = self.focused + 1;
            if self.shown.get(next).is_some_and(|&child| nodes[child].parent == Some(index)) {
                self.move_to(next as isize);
            }
        } else if let Some(row) = node.parent.and_then(|parent| self.shown.iter().position(|&i| i == parent)) {
            self.move_to(row as isize);
        }
    }

    pub(super) fn server_filtered(&mut self, replace_query: bool) {
        self.server_filtered = true;
        self.replace_query = replace_query;
    }

    fn clear_selected_query(&mut self) -> bool {
        if std::mem::take(&mut self.replace_query) {
            self.query.clear();
            true
        } else {
            false
        }
    }

    pub(super) fn fit_selection(&mut self) {
        self.move_to(self.focused as isize);
    }

    /// Подходящие строки по порядку (номера в исходном списке).
    pub fn shown(&self) -> &[usize] {
        &self.shown
    }

    /// Выбранная строка (номер в исходном списке).
    pub fn selected(&self) -> Option<usize> {
        self.shown.get(self.focused).copied()
    }

    /// Число видимых строк списка.
    fn rows(&self) -> usize {
        (self.vs.size.y - 2).max(1) as usize
    }

    /// Выбрать строку `i` (с ограничением по краям) и прокрутить к ней.
    fn move_to(&mut self, i: isize) {
        if self.shown.is_empty() {
            return;
        }
        self.focused = i.clamp(0, self.shown.len() as isize - 1) as usize;
        let rows = self.rows();
        if self.focused < self.top {
            self.top = self.focused;
        } else if self.focused >= self.top + rows {
            self.top = self.focused + 1 - rows;
        }
    }
}

impl View for QuickList {
    tvision::impl_view_basics!();

    fn draw(&self, dc: &mut DrawCtx) {
        let w = self.vs.size.x.max(1) as usize;
        let active = self.vs.is_focused();
        let (normal, focused, divider) = (dc.color(1), if active { dc.color(3) } else { dc.color(4) }, dc.color(5));
        let mut b = DrawBuffer::new(w);
        b.move_char(0, ' ', normal, w);
        let count = crate::ui_format!("{} из {}", "{} of {}", self.shown.len(), self.items.len());
        b.move_str(0, &format!("› {}▏", self.query), normal);
        let cw = tvision::text::cstr_width(&count);
        if cw + 2 < w {
            b.move_str(w - cw, &count, divider);
        }
        dc.write_line(0, 0, self.vs.size.x, 1, &b);
        let mut b = DrawBuffer::new(w);
        b.move_char(0, '─', divider, w);
        dc.write_line(0, 1, self.vs.size.x, 1, &b);
        for row in 0..self.rows() {
            let i = self.top + row;
            let mut b = DrawBuffer::new(w);
            let attr = if i == self.focused && i < self.shown.len() { focused } else { normal };
            b.move_char(0, ' ', attr, w);
            if let Some(&k) = self.shown.get(i) {
                let mut x = 1;
                if let Some(nodes) = &self.outline {
                    let node = &nodes[k];
                    x += 2 * node.depth.min(w / 6);
                    let next_is_child = self.shown.get(i + 1).is_some_and(|&next| {
                        nodes[next].parent == Some(k)
                    });
                    let marker = if next_is_child { "▾" } else if node.branch { "▸" } else { " " };
                    b.move_str(x, marker, attr);
                    x += 2;
                }
                b.move_str(x, &self.items[k].text, attr);
            } else if i == 0 {
                b.move_str(1, &self.empty, normal);
            }
            dc.write_line(0, row as i32 + 2, self.vs.size.x, 1, &b);
        }
    }

    fn palette(&self) -> &'static [u8] {
        tvision::color::palettes::LIST_VIEWER
    }

    fn handle_event(&mut self, ev: &mut Event, ctx: &mut Ctx) {
        tvision::view::default_handle_event(&self.vs, ev, ctx);
        let page = self.rows() as isize;
        match ev {
            Event::KeyDown(k) if self.vs.is_focused() => {
                let f = self.focused as isize;
                match (k.key, k.mods.ctrl || k.mods.alt) {
                    (Key::Char(c), false) => {
                        self.clear_selected_query();
                        self.query.push(c);
                        self.refilter();
                    }
                    (Key::Backspace, _) => {
                        if !self.clear_selected_query() {
                            self.query.pop();
                        }
                        self.refilter();
                    }
                    (Key::Left | Key::Right, false) if self.outline.is_some() => self.outline_arrow(k.key == Key::Right),
                    (Key::Up, _) => self.move_to(f - 1),
                    (Key::Down, _) => self.move_to(f + 1),
                    (Key::PgUp, _) => self.move_to(f - page),
                    (Key::PgDn, _) => self.move_to(f + page),
                    (Key::Home, true) => self.move_to(0),
                    (Key::End, true) => self.move_to(isize::MAX / 2),
                    // Enter — кнопке по умолчанию, Esc — диалогу.
                    _ => return,
                }
                ev.clear();
            }
            Event::MouseDown(m) => {
                let p = self.vs.make_local(m.pos);
                if p.y >= 2 {
                    self.move_to(self.top as isize + p.y as isize - 2);
                    if m.double {
                        ctx.post_command(cm::OK, Info::None);
                    }
                }
                ev.clear();
            }
            Event::MouseWheel(m) => {
                self.move_to(self.focused as isize + if m.wheel < 0 { -3 } else { 3 });
                ev.clear();
            }
            _ => {}
        }
    }
}

/// Выбор из `items` с фильтром по набору; `query` — начальный запрос.
/// `Some(номер)` в `items`.
pub fn quick_pick(app: &mut Program, title: &str, items: Vec<PickItem>, query: &str) -> Option<usize> {
    let area = app.desktop().group.vs.extent();
    let w = (area.width() - 4).clamp(40, 100);
    let h = (area.height() - 2).clamp(10, 24);
    let mut dialog = Dialog::centered(w, h, title);
    let list = dialog.add(QuickList::new(items, query));
    let choose = dialog.add(Button::new(Rect::default(), tr("~В~ыбрать", "~S~elect"), cm::OK, bf::DEFAULT));
    let cancel = dialog.add(Button::new(Rect::default(), tr("Отмена", "Cancel"), cm::CANCEL, bf::NORMAL));
    dialog.set_layout(VBox::new().add(item(list).expand().stretch(1)).add(HBox::new().spacing(1).add(choose).add(cancel)));
    dialog.select(list);
    let (command, dialog) = exec(app, dialog);
    if command != cm::OK {
        return None;
    }
    dialog.win.group.find::<QuickList>(list)?.selected()
}
