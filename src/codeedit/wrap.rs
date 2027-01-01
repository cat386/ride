//! Перенос в экранных ячейках. Все позиции редактирования остаются
//! индексами символов исходной строки.

use std::{cell::RefCell, collections::HashMap, ops::Range, rc::Rc};

use tvision::{
    text::{grapheme_ranges, grapheme_width},
    Editor, Point, Pos,
};

use crate::highlight::{highlight_line, Class, Lang, State};

use super::{folds::Folds, CodeEditor};

pub(super) struct Cluster {
    pub cols: Range<usize>,
    pub x: usize,
    pub width: usize,
}

pub(super) struct Fragment {
    pub clusters: Range<usize>,
    pub x: usize,
    pub width: usize,
    pub indent: usize,
    pub cols: Range<usize>,
}

impl Fragment {
    pub fn screen_x(&self, cluster: &Cluster) -> usize {
        self.indent + cluster.x - self.x
    }

    pub fn screen_end(&self) -> usize {
        self.indent + self.width
    }
}

pub(super) struct WrappedLine {
    pub chars: Vec<char>,
    pub clusters: Vec<Cluster>,
    pub fragments: Vec<Fragment>,
}

impl WrappedLine {
    fn new(text: &str, width: usize, tab: usize, lang: Lang) -> Self {
        let chars: Vec<char> = text.chars().collect();
        let mut x = 0;
        let clusters: Vec<_> = grapheme_ranges(&chars)
            .map(|cols| {
                let w = match chars[cols.start] {
                    '\t' => tab - x % tab,
                    c if c.is_ascii() && cols.len() == 1 => 1,
                    _ => grapheme_width(&chars[cols.clone()].iter().collect::<String>()).max(1),
                };
                let cell = Cluster { cols, x, width: w };
                x += w;
                cell
            })
            .collect();

        let basic_indent = clusters.iter().find(|c| !chars[c.cols.start].is_whitespace()).map_or(0, |c| c.x) + tab;
        // Reserve room for text even when the opening delimiter is near the edge.
        let max_indent = width.saturating_sub(12);
        let fallback = basic_indent.min(max_indent);
        let classes = (x > width && max_indent > 0 && chars.iter().any(|c| matches!(c, '(' | '[' | '{'))).then(|| {
            let lang = if lang == Lang::Plain { Lang::Rust } else { lang };
            highlight_line(&chars, &mut State::Normal, lang)
        });
        let mut groups = Vec::new();
        let mut continuation = 0usize;
        let mut fragments = Vec::new();
        let mut start = 0;
        while start < clusters.len() {
            let left = clusters[start].x;
            // Literal whitespace at the wrap point already occupies screen cells.
            let existing = clusters[start..]
                .iter()
                .take_while(|c| c.x - left < continuation && chars[c.cols.start].is_whitespace())
                .last()
                .map_or(0, |c| c.x + c.width - left);
            let indent = continuation.saturating_sub(existing);
            let mut end = start + 1;
            let mut word = None;
            while end < clusters.len() && clusters[end].x + clusters[end].width - left <= width - indent {
                let previous = chars[clusters[end - 1].cols.start];
                let next = chars[clusters[end].cols.start];
                // Сохраняем группы букв/цифр и последовательности знаков.
                // Для токена шире окна остаётся граница ближайшей графемы.
                if previous.is_whitespace() || (!next.is_whitespace() && identifier(previous) != identifier(next)) {
                    word = Some(end);
                }
                end += 1;
            }
            if end < clusters.len() {
                let last = chars[clusters[end - 1].cols.start];
                let next = chars[clusters[end].cols.start];
                let boundary = last.is_whitespace() || next.is_whitespace() || identifier(last) != identifier(next);
                if !boundary {
                    end = word.unwrap_or(end);
                }
            }
            let right = &clusters[end - 1];
            let fragment = Fragment {
                clusters: start..end,
                x: left,
                width: right.x + right.width - left,
                indent,
                cols: clusters[start].cols.start..right.cols.end,
            };
            if let Some(classes) = &classes {
                for cluster in &clusters[fragment.clusters.clone()] {
                    let col = cluster.cols.start;
                    groups_at(&mut groups, chars[col], classes[col], fragment.screen_x(cluster));
                }
            }
            continuation = groups.last().map_or(fallback, |group| group.first.unwrap_or(group.after_open));
            if continuation > max_indent {
                continuation = fallback;
            }
            fragments.push(fragment);
            start = end;
        }
        if fragments.is_empty() {
            fragments.push(Fragment { clusters: 0..0, x: 0, width: 0, indent: 0, cols: 0..0 });
        }
        Self { chars, clusters, fragments }
    }

    fn fragment_at(&self, col: usize) -> usize {
        self.fragments.partition_point(|part| part.cols.end <= col).min(self.fragments.len() - 1)
    }

    pub(super) fn x_at(&self, fragment: &Fragment, col: usize) -> usize {
        let cells = &self.clusters[fragment.clusters.clone()];
        let i = cells.partition_point(|c| c.cols.end <= col);
        cells.get(i).map_or(fragment.screen_end(), |c| fragment.screen_x(c))
    }

    fn col_at(&self, fragment: &Fragment, x: usize) -> usize {
        let cells = &self.clusters[fragment.clusters.clone()];
        let at = fragment.x + x.saturating_sub(fragment.indent);
        let index = cells.partition_point(|c| c.x + c.width <= at);
        cells.get(index).map_or(fragment.cols.end, |c| c.cols.start)
    }
}

struct Group {
    close: char,
    after_open: usize,
    first: Option<usize>,
}

fn groups_at(groups: &mut Vec<Group>, ch: char, class: Class, x: usize) {
    if ch.is_whitespace() || class == Class::Comment {
        return;
    }
    if class != Class::Str && groups.last().is_some_and(|group| group.close == ch) {
        groups.pop();
        return;
    }
    if let Some(group) = groups.last_mut() {
        group.first.get_or_insert(x);
    }
    if class != Class::Str {
        let close = match ch {
            '(' => ')',
            '[' => ']',
            '{' => '}',
            _ => return,
        };
        groups.push(Group { close, after_open: x + 1, first: None });
    }
}

fn identifier(ch: char) -> bool {
    ch == '_' || ch.is_alphanumeric()
}

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct VisualRow {
    pub line: usize,
    pub part: usize,
}

#[derive(Default)]
struct LineCache {
    key: Option<(u64, usize, usize)>,
    lines: HashMap<usize, Rc<WrappedLine>>,
}

pub(super) struct Wrap {
    pub enabled: bool,
    lang: Lang,
    cache: RefCell<LineCache>,
    folds: RefCell<Folds>,
    anchor: VisualRow,
    pub resize_top: Option<Pos>,
    pub drag: Option<Pos>,
    pub goal: Option<usize>,
}

impl Wrap {
    pub fn new(lang: Lang) -> Self {
        Self { enabled: true, lang, cache: RefCell::default(), folds: RefCell::default(), anchor: VisualRow::default(), resize_top: None, drag: None, goal: None }
    }

    pub fn line(&self, editor: &Editor, index: usize) -> Rc<WrappedLine> {
        let width = if self.enabled { editor.vs.size.x.max(1) as usize } else { usize::MAX };
        let key = (editor.revision(), width, editor.tab_width());
        let mut cache = self.cache.borrow_mut();
        if cache.key != Some(key) {
            cache.key = Some(key);
            cache.lines.clear();
        }
        if cache.lines.len() >= 128 && !cache.lines.contains_key(&index) {
            cache.lines.clear();
        }
        cache.lines.entry(index).or_insert_with(|| Rc::new(WrappedLine::new(&editor.line(index), width, editor.tab_width(), self.lang))).clone()
    }

    fn top(&self, editor: &Editor) -> VisualRow {
        let line = (editor.delta.y.max(0) as usize).min(editor.line_count() - 1);
        let mut folds = self.folds.borrow_mut();
        folds.ensure(editor, self.lang);
        let line = folds.header(line);
        let part = if self.anchor.line == line { self.anchor.part.min(self.line(editor, line).fragments.len() - 1) } else { 0 };
        VisualRow { line, part }
    }

    fn row_at_pos(&self, editor: &Editor, pos: Pos) -> VisualRow {
        VisualRow { line: pos.line, part: self.line(editor, pos.line).fragment_at(pos.col) }
    }

    fn next(&self, editor: &Editor, row: VisualRow) -> Option<VisualRow> {
        if row.part + 1 < self.line(editor, row.line).fragments.len() {
            Some(VisualRow { part: row.part + 1, ..row })
        } else {
            let line = self.folds.borrow().next(row.line);
            (line < editor.line_count()).then_some(VisualRow { line, part: 0 })
        }
    }

    fn previous(&self, editor: &Editor, row: VisualRow) -> Option<VisualRow> {
        if row.part > 0 {
            Some(VisualRow { part: row.part - 1, ..row })
        } else if row.line > 0 {
            let line = self.folds.borrow().header(row.line - 1);
            Some(VisualRow { line, part: self.line(editor, line).fragments.len() - 1 })
        } else {
            None
        }
    }

    fn shifted(&self, editor: &Editor, mut row: VisualRow, offset: i32) -> VisualRow {
        for _ in 0..offset.unsigned_abs() {
            let next = if offset < 0 { self.previous(editor, row) } else { self.next(editor, row) };
            let Some(next) = next else { break };
            row = next;
        }
        row
    }

    fn set_top(&mut self, editor: &mut Editor, row: VisualRow) {
        self.anchor = row;
        editor.delta.y = row.line as i32;
        if self.enabled {
            editor.delta.x = 0;
        }
    }

    fn rows(&self, editor: &Editor) -> Vec<VisualRow> {
        let mut row = Some(self.top(editor));
        let mut rows = Vec::new();
        for _ in 0..editor.vs.size.y {
            let Some(current) = row else { break };
            rows.push(current);
            row = self.next(editor, current);
        }
        rows
    }

    pub fn sync(&mut self, editor: &mut Editor, reveal: bool) {
        if reveal {
            let folds = self.folds.get_mut();
            folds.ensure(editor, self.lang);
            folds.reveal(editor.cursor().line);
        }
        if reveal && !self.enabled {
            editor.track_cursor(false);
        }
        let caret = self.row_at_pos(editor, editor.cursor());
        let top = self.top(editor);
        let height = editor.vs.size.y.max(1);
        if reveal && caret < top {
            self.set_top(editor, caret);
        } else if reveal && caret > self.shifted(editor, top, height - 1) {
            let top = self.shifted(editor, caret, 1 - height);
            self.set_top(editor, top);
        } else {
            self.set_top(editor, top);
        }
        let pos = self.point(editor, editor.cursor()).unwrap_or(Point::new(-1, -1));
        editor.vs.set_cursor(pos.x, pos.y);
    }

    fn point(&self, editor: &Editor, pos: Pos) -> Option<Point> {
        let visual = self.row_at_pos(editor, pos);
        let y = self.rows(editor).iter().position(|row| *row == visual)?;
        let line = self.line(editor, pos.line);
        let x = line.x_at(&line.fragments[visual.part], pos.col) as i32 - editor.delta.x;
        let last = editor.vs.size.x - 1;
        if !self.enabled && !(0..=last).contains(&x) {
            return None;
        }
        Some(Point::new(x.min(last), y as i32))
    }
}

impl CodeEditor {
    pub(super) fn fold_mark(&self, line: usize) -> Option<char> {
        self.wrap.folds.borrow().mark(line)
    }

    pub(crate) fn toggle_fold(&mut self, line: usize, nearest: bool) -> bool {
        let editor = &mut self.fe.editor;
        let folds = self.wrap.folds.get_mut();
        folds.ensure(editor, self.lang);
        if !folds.toggle(editor, line, nearest) {
            return false;
        }
        self.sync_fold_action();
        true
    }

    pub(super) fn set_all_folds(&mut self, close: bool) -> bool {
        let editor = &mut self.fe.editor;
        let folds = self.wrap.folds.get_mut();
        folds.ensure(editor, self.lang);
        let changed = folds.set_all(editor, close);
        if changed {
            self.sync_fold_action();
        }
        changed
    }

    fn sync_fold_action(&mut self) {
        let editor = &mut self.fe.editor;
        let cursor = editor.cursor();
        let header = self.wrap.folds.get_mut().header(cursor.line);
        if header != cursor.line {
            let at = Pos::new(header, 0);
            editor.set_select(at, at);
        }
        self.hover = None;
        self.wrap.goal = None;
        self.wrap.sync(editor, true);
    }

    pub(crate) fn restore_folds(&mut self, anchors: Vec<crate::model::FoldAnchor>) {
        if anchors.is_empty() {
            return;
        }
        let editor = &mut self.fe.editor;
        let folds = self.wrap.folds.get_mut();
        folds.ensure(editor, self.lang);
        folds.restore(editor, anchors);
        self.wrap.sync(editor, true);
    }

    pub(crate) fn apply_folding_ranges(&mut self, ranges: Vec<(usize, usize)>) {
        let editor = &mut self.fe.editor;
        let folds = self.wrap.folds.get_mut();
        folds.ensure(editor, self.lang);
        folds.set_server(editor, ranges);
        if folds.close_new {
            self.sync_fold_action();
        } else {
            self.wrap.sync(editor, true);
        }
    }

    pub(super) fn poll_folds(&mut self) -> bool {
        let editor = &mut self.fe.editor;
        let folds = self.wrap.folds.get_mut();
        if folds.poll(editor, self.lang) {
            if folds.close_new {
                self.sync_fold_action();
            } else {
                self.wrap.sync(editor, true);
            }
            return true;
        }
        false
    }

    pub(crate) fn take_fold_changes(&mut self) -> Option<Vec<crate::model::FoldAnchor>> {
        let folds = self.wrap.folds.get_mut();
        if !std::mem::take(&mut folds.dirty) {
            return None;
        }
        folds.ensure(&self.fe.editor, self.lang);
        Some(folds.saved())
    }

    pub(super) fn visual_rows(&self) -> Vec<VisualRow> {
        self.wrap.rows(&self.fe.editor)
    }

    pub(crate) fn visual_point(&self, pos: Pos) -> Option<Point> {
        self.wrap.point(&self.fe.editor, pos)
    }

    pub(crate) fn visual_top(&self) -> Pos {
        let top = self.wrap.top(&self.fe.editor);
        Pos::new(top.line, self.wrap.line(&self.fe.editor, top.line).fragments[top.part].cols.start)
    }

    pub(crate) fn visual_hit(&self, local: Point, exact: bool) -> Option<Pos> {
        let editor = &self.fe.editor;
        if exact && (local.x < 0 || local.y < 0 || local.x >= editor.vs.size.x || local.y >= editor.vs.size.y) {
            return None;
        }
        let rows = self.visual_rows();
        let index = local.y.max(0) as usize;
        let row = if exact { rows.get(index)? } else { rows.get(index).or_else(|| rows.last())? };
        let line = self.wrap.line(editor, row.line);
        let fragment = &line.fragments[row.part];
        let x = (local.x + editor.delta.x).max(0) as usize;
        let end = fragment.screen_end();
        if exact && (x < fragment.indent || x > end || (x == end && row.part + 1 < line.fragments.len())) {
            return None;
        }
        Some(Pos::new(row.line, line.col_at(fragment, x)))
    }

    pub(crate) fn visual_spans(&self, line: usize, from: usize, to: usize) -> Vec<(Point, i32)> {
        let layout = self.wrap.line(&self.fe.editor, line);
        let limit = self.fe.editor.vs.size.x;
        self.visual_rows()
            .into_iter()
            .enumerate()
            .filter_map(|(y, row)| {
                if row.line != line {
                    return None;
                }
                let f = &layout.fragments[row.part];
                let end_marker = from == f.cols.end && row.part + 1 == layout.fragments.len();
                if !end_marker && (to <= f.cols.start || from >= f.cols.end) {
                    return None;
                }
                let offset = self.fe.editor.delta.x;
                let start = layout.x_at(f, from.max(f.cols.start)) as i32 - offset;
                let x = start.max(0);
                let end = (layout.x_at(f, to.min(f.cols.end)) as i32 - offset).max(start + 1).min(limit);
                (end > x).then_some((Point::new(x, y as i32), end - x))
            })
            .collect()
    }

    pub(crate) fn set_wrap_lines(&mut self, enabled: bool) {
        if enabled == self.wrap.enabled {
            return;
        }
        let top = self.visual_top();
        self.wrap.enabled = enabled;
        self.wrap.resize_top = None;
        self.wrap.goal = None;
        self.hover = None;
        use tvision::View;

        let editor = &mut self.fe.editor;
        editor.h_scroll = if enabled { None } else { self.horizontal_scroll };
        // Сбросить кэш сообщений о полосах прокрутки после их подключения.
        editor.change_bounds(editor.vs.bounds());
        self.restore_visual_top(top);
        self.wrap.sync(&mut self.fe.editor, true);
    }

    pub(crate) fn set_tab_width(&mut self, width: usize) {
        if width != self.fe.editor.tab_width() {
            let top = self.visual_top();
            self.fe.editor.set_tab_width(width);
            self.restore_visual_top(top);
            self.wrap.sync(&mut self.fe.editor, true);
            self.hover = None;
        }
    }

    pub(super) fn restore_visual_top(&mut self, pos: Pos) {
        let editor = &mut self.fe.editor;
        let row = self.wrap.row_at_pos(editor, pos);
        self.wrap.set_top(editor, row);
    }

    pub(super) fn scroll_visual(&mut self, offset: i32) {
        let editor = &mut self.fe.editor;
        let top = self.wrap.shifted(editor, self.wrap.top(editor), offset);
        self.wrap.set_top(editor, top);
    }

    pub(super) fn move_visual(&mut self, offset: i32, select: bool) {
        let editor = &mut self.fe.editor;
        let cursor = editor.cursor();
        let row = self.wrap.row_at_pos(editor, cursor);
        let layout = self.wrap.line(editor, row.line);
        let x = *self.wrap.goal.get_or_insert_with(|| layout.x_at(&layout.fragments[row.part], cursor.col));
        let next = self.wrap.shifted(editor, row, offset);
        let layout = self.wrap.line(editor, next.line);
        let fragment = &layout.fragments[next.part];
        let last = next.part + 1 == layout.fragments.len();
        let x = if last { x } else { x.min(fragment.screen_end().saturating_sub(1)) };
        let dest = Pos::new(next.line, layout.col_at(fragment, x));
        let anchor = if select { selection_anchor(editor) } else { dest };
        editor.set_select(anchor, dest);
    }
}

pub(super) fn selection_anchor(editor: &Editor) -> Pos {
    let at = editor.cursor();
    editor.selection().map_or(at, |(a, b)| if at == a { b } else { a })
}

impl CodeEditor {
    pub(super) fn handle_wrap_input(&mut self, ev: &mut tvision::Event, ctx: &mut tvision::Ctx) -> bool {
        use tvision::{cm, Event, Info, Key, Mods, View};

        let id = self.fe.editor.vs.id;
        match ev {
            Event::KeyDown(key) if self.fe.editor.vs.is_focused() && matches!(key.mods, Mods::NONE | Mods::SHIFT) => {
                let page = (self.fe.editor.vs.size.y - 1).max(1);
                let offset = match key.key {
                    Key::Up => -1,
                    Key::Down => 1,
                    Key::PgUp => -page,
                    Key::PgDn => page,
                    _ => {
                        self.wrap.goal = None;
                        return false;
                    }
                };
                self.move_visual(offset, key.mods.shift);
            }
            Event::KeyDown(_) => {
                self.wrap.goal = None;
                return false;
            }
            Event::MouseWheel(mouse) => self.scroll_visual(mouse.wheel as i32 * 3),
            Event::MouseDown(mouse) => {
                let mouse = *mouse;
                tvision::view::default_handle_event(self.vs(), ev, ctx);
                if ev.is_nothing() {
                    return true;
                }
                let local = self.vs().make_local(mouse.pos);
                let Some(pos) = self.visual_hit(local, false) else { return false };
                let editor = &mut self.fe.editor;
                self.wrap.goal = None;
                if mouse.double {
                    let line = self.wrap.line(editor, pos.line);
                    let mut start = pos.col;
                    let mut end = pos.col;
                    for cluster in line.clusters.iter().rev().filter(|c| c.cols.end <= pos.col) {
                        if !identifier(line.chars[cluster.cols.start]) {
                            break;
                        }
                        start = cluster.cols.start;
                    }
                    for cluster in line.clusters.iter().filter(|c| c.cols.start >= pos.col) {
                        if !identifier(line.chars[cluster.cols.start]) {
                            break;
                        }
                        end = cluster.cols.end;
                    }
                    editor.set_select(Pos::new(pos.line, start), Pos::new(pos.line, end));
                } else {
                    let anchor = if mouse.mods.shift { selection_anchor(editor) } else { pos };
                    editor.set_select(anchor, pos);
                    self.wrap.drag = Some(anchor);
                    ctx.grab_mouse(id);
                }
            }
            Event::MouseMove(mouse) | Event::MouseAuto(mouse) if ctx.mouse_grabbed_by(id) => {
                let Some(anchor) = self.wrap.drag else { return false };
                let local = self.vs().make_local(mouse.pos);
                if local.y < 0 {
                    self.scroll_visual(-1);
                } else if local.y >= self.vs().size.y {
                    self.scroll_visual(1);
                }
                if let Some(pos) = self.visual_hit(local, false) {
                    self.fe.editor.set_select(anchor, pos);
                }
            }
            Event::MouseUp(_) if ctx.mouse_grabbed_by(id) && self.wrap.drag.is_some() => {
                self.wrap.drag = None;
                ctx.release_mouse();
            }
            Event::Broadcast(message) if message.command == cm::SCROLL_BAR_CHANGED => {
                let Info::Scroll { id, value, .. } = message.info else { return false };
                if Some(id) != self.wrap_scroll {
                    return false;
                }
                let editor = &mut self.fe.editor;
                let line = (value.max(0) as usize).min(editor.line_count() - 1);
                self.wrap.set_top(editor, VisualRow { line, part: 0 });
            }
            Event::Broadcast(message) if message.command == cm::SCROLL_BAR_CLICKED && message.info == Info::Id(self.wrap_scroll.unwrap_or(id)) => {
                if self.wrap_scroll.is_none() {
                    return false;
                }
                ctx.select(id);
            }
            _ => return false,
        }
        self.hover = None;
        self.resync(ctx);
        ev.clear();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aligns_nested_elements_and_ignores_delimiters_inside_strings() {
        let source = "\t界([\"]\", element_that_wraps_here, third])";
        let line = WrappedLine::new(source, 25, 4, Lang::Rust);
        let continuation = &line.fragments[1];
        assert_eq!(continuation.indent, 8);
        assert_eq!(line.x_at(continuation, continuation.cols.start), 8);
        assert_eq!(line.col_at(continuation, 1), continuation.cols.start);
        assert_eq!(line.col_at(continuation, 8), continuation.cols.start);
    }

    #[test]
    fn fallback_adds_one_tab_stop_and_leaves_room_in_narrow_views() {
        let source = "\t  a very long line with words";
        let line = WrappedLine::new(source, 24, 4, Lang::Plain);
        assert_eq!(line.fragments[1].indent, 10);
        let narrow = WrappedLine::new(source, 16, 4, Lang::Plain);
        assert!(narrow.fragments.iter().all(|f| f.indent <= 4 && f.screen_end() <= 16));
    }

    #[test]
    fn wraps_at_word_boundaries_then_at_whole_graphemes() {
        let layout = WrappedLine::new("one values", 7, 4, Lang::Plain);
        assert_eq!(layout.fragments[0].cols, 0..4);
        assert_eq!(layout.fragments[1].cols, 4..10);

        let layout = WrappedLine::new("ab\t界e\u{301}👩‍💻z", 4, 4, Lang::Plain);
        let parts: Vec<_> = layout.fragments.iter().map(|f| f.cols.clone()).collect();
        assert_eq!(parts, [0..3, 3..6, 6..10]);
        assert_eq!(layout.col_at(&layout.fragments[0], 3), 2);
        assert_eq!(layout.col_at(&layout.fragments[1], 1), 3);
        assert_eq!(layout.col_at(&layout.fragments[1], 2), 4);
        assert_eq!(layout.x_at(&layout.fragments[1], 5), 2);
        assert_eq!(layout.col_at(&layout.fragments[2], 1), 6);
        assert_eq!(layout.col_at(&layout.fragments[2], 2), 9);
        let tab = WrappedLine::new("abc\t界", 3, 4, Lang::Plain);
        assert_eq!(tab.fragments[1].width, 3);
        assert_eq!(tab.x_at(&tab.fragments[1], 4), 1);
    }
}
