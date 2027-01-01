//! Отрисовка и обработка событий редактора кода.

use tvision::color::{attr, attr256, is_bg256, is_fg256, shade_bg, with_back, with_bg256, with_fg256, with_fore};
use tvision::event::MB_RIGHT;
use tvision::*;

use crate::cmds::*;
use crate::comments::{self, Kind};
use crate::highlight::{highlight_line, Class, Lang, State};

use super::pairs::find_pair;
use super::{class_attr, with_bg_of, CodeEditor, COMPLETION_ROWS};

/// Сколько строк выше экрана разбирается напрямую, без кэша подсветки:
/// столько же примерно стоит сверка кэша с текстом (`Editor::text`).
const DIRECT_LINES: usize = 1000;

impl View for CodeEditor {
    fn vs(&self) -> &ViewState {
        &self.fe.editor.vs
    }
    fn vs_mut(&mut self) -> &mut ViewState {
        &mut self.fe.editor.vs
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
    fn into_any(self: Box<Self>) -> Box<dyn std::any::Any> {
        self
    }

    fn draw(&self, dc: &mut DrawCtx) {
        let ed = &self.fe.editor;
        let normal = dc.color(1);
        let selected = dc.color(2);
        let size = ed.vs.size;
        let w = size.x.max(0) as usize;
        let left = ed.delta.x.max(0) as usize;
        let sel = ed.selection();
        let n = ed.line_count();
        let wide = is_bg256(normal) || is_fg256(normal);
        // Фон подчёркнутых диагностикой мест.
        let err_bg = |a: Attr| if wide { with_bg256(a, 52) } else { with_back(a, 4) };
        let warn_bg = |a: Attr| if wide { with_bg256(a, 58) } else { with_back(a, 6) };
        let popup = self.completion_rows();
        let hover = if self.completion.is_none() { self.hover.as_ref().map(|h| h.rows(size)).unwrap_or_default() } else { vec![] };
        let (pop_n, pop_s) = if wide { (attr256(223, 237), attr256(235, 214)) } else { (attr(0, 7), attr(15, 2)) };
        // Строка и столбец курсора — чуть другим фоном (только в активном
        // редакторе, чтобы в остальных окнах не рябило).
        let active = ed.vs.is_focused();
        let cur = ed.cursor();
        let cur_bg = shade_bg(normal);
        let hl_line = active && self.hl_line;
        // Экранный столбец курсора (с учётом табуляций и широких символов).
        let cursor = self.visual_point(cur);
        let cur_x = cursor.filter(|_| active && self.hl_col).map(|p| p.x as usize);
        let rows = self.visual_rows();
        let top = rows.first().map_or(0, |row| row.line);
        // Состояние разбора на первой видимой строке. Немного строк выше
        // экрана — прямой разбор (он не дороже сверки кэша с текстом), много —
        // кэш: после изменения ревизии сверяет текст и разбирает только
        // строки после первой изменённой.
        let mut state = State::Normal;
        let mut synced = false;
        if self.lang != Lang::Plain {
            let above = top.min(n);
            if above <= DIRECT_LINES {
                for li in 0..above {
                    let l: Vec<char> = ed.line(li).chars().collect();
                    highlight_line(&l, &mut state, self.lang);
                }
            } else {
                let mut cache = self.hl_cache.borrow_mut();
                cache.sync(self.lang, ed.revision(), || ed.text());
                synced = true;
                state = cache.state_at(above);
            }
        }
        // Парная скобка или кавычка у курсора — обе подсвечиваются своим
        // цветом поверх всего остального (строки курсора, выделения,
        // диагностики), только в активном редакторе. Состояния на начало
        // строк для поиска — тем же способом, что и для экрана; кэш
        // сверяется с текстом, только если рядом с курсором есть что искать.
        let pair = if !active {
            None
        } else if cur.line <= DIRECT_LINES {
            find_pair(|i| ed.line(i), n, self.lang, cur, None)
        } else {
            let mut cache = self.hl_cache.borrow_mut();
            let mut start = |i| {
                if !synced {
                    cache.sync(self.lang, ed.revision(), || ed.text());
                    synced = true;
                }
                cache.state_at(i)
            };
            find_pair(|i| ed.line(i), n, self.lang, cur, Some(&mut start))
        };
        let pair_attr = if wide { attr256(231, 28) } else { attr(15, 2) };
        let mut classes = Vec::new();
        let mut comment_notes = Vec::new();
        let mut highlighted = None;
        for row in 0..size.y {
            let mut b = DrawBuffer::new(w);
            let on_line = hl_line && cursor.is_some_and(|p| p.y == row);
            let shade = |a: Attr, x: usize, cw: usize| {
                let on_col = cur_x.is_some_and(|cx| cx >= x && cx < x + cw);
                if on_line || on_col { with_bg_of(a, cur_bg) } else { a }
            };
            b.move_char(0, ' ', if on_line { with_bg_of(normal, cur_bg) } else { normal }, w);
            if let Some(cx) = cur_x.filter(|&x| x < w) {
                b.move_char(cx, ' ', with_bg_of(normal, cur_bg), 1);
            }
            if let Some(visual) = rows.get(row as usize) {
                let li = visual.line;
                let layout = self.wrap.line(ed, li);
                let fragment = &layout.fragments[visual.part];
                if highlighted != Some(li) {
                    if let Some(previous) = highlighted {
                        if previous + 1 != li {
                            let mut cache = self.hl_cache.borrow_mut();
                            if !synced {
                                cache.sync(self.lang, ed.revision(), || ed.text());
                                synced = true;
                            }
                            state = cache.state_at(li);
                        }
                    }
                    let before = state;
                    classes = highlight_line(&layout.chars, &mut state, self.lang);
                    comment_notes.clear();
                    for span in comments::spans(&layout.chars, &classes, self.lang, before) {
                        comment_notes.extend(comments::markers(&layout.chars[span.clone()]).map(|(range, kind)| {
                            (span.start + range.start..span.start + range.end, kind)
                        }));
                    }
                    highlighted = Some(li);
                }
                let in_sel = |col: usize| sel.is_some_and(|(a, end)| Pos::new(li, col) >= a && Pos::new(li, col) < end);
                let diag_at = |col: usize| -> Option<bool> {
                    self.diags.iter().filter(|d| d.line == li && col >= d.c0 && col < d.c1.max(d.c0 + 1)).map(|d| d.error).reduce(|a, b| a || b)
                };
                let cells = &layout.clusters[fragment.clusters.clone()];
                let start = cells.partition_point(|c| fragment.screen_x(c) + c.width <= left);
                for cluster in &cells[start..] {
                    let col = cluster.cols.start;
                    let screen_x = fragment.screen_x(cluster);
                    let x = screen_x.saturating_sub(left);
                    if x >= w {
                        break;
                    }
                    let right = (screen_x + cluster.width - left).min(w);
                    let width = right - x;
                    let mut attr = if in_sel(col) {
                        selected
                    } else if let Some((_, kind)) = comment_notes
                        .get(comment_notes.partition_point(|(range, _)| range.end <= col))
                        .filter(|(range, _)| range.contains(&col))
                    {
                        match (kind, wide) {
                            (Kind::Todo, true) => attr256(231, 77),
                            (Kind::Fix, true) => attr256(231, 160),
                            (Kind::Todo, false) => attr(15, 10),
                            (Kind::Fix, false) => attr(15, 4),
                        }
                    } else {
                        let color = class_attr(normal, classes.get(col).copied().unwrap_or(Class::Normal));
                        match diag_at(col) {
                            Some(true) => err_bg(color),
                            Some(false) => warn_bg(color),
                            None => shade(color, x, width),
                        }
                    };
                    if pair.is_some_and(|(a, end)| a == Pos::new(li, col) || end == Pos::new(li, col)) {
                        attr = pair_attr;
                    }
                    if layout.chars[col] == '\t' || width < cluster.width {
                        b.move_char(x, ' ', attr, width);
                    } else if cluster.cols.len() == 1 && layout.chars[col].is_ascii_graphic() {
                        b.move_char(x, layout.chars[col], attr, 1);
                    } else if cluster.cols.len() == 1 {
                        let mut buf = [0; 4];
                        b.move_str(x, layout.chars[col].encode_utf8(&mut buf), attr);
                    } else {
                        let text: String = layout.chars[cluster.cols.clone()].iter().collect();
                        b.move_str(x, &text, attr);
                    }
                }
                if visual.part + 1 == layout.fragments.len() && fragment.screen_end() >= left {
                    let eol = layout.chars.len();
                    let x = fragment.screen_end() - left;
                    if self.fold_mark(li) == Some('+') && w > 0 {
                        let at = (x + 1).min(w - 1);
                        b.move_str(at, "…", normal);
                    } else if let Some((_, hint)) = self.hints.iter().find(|(line, _)| *line == li) {
                        let at = x + 2;
                        if at < w {
                            let dim = if wide { with_fg256(normal, 244) } else { with_fore(normal, 8) };
                            let dim = if on_line { with_bg_of(dim, cur_bg) } else { dim };
                            b.move_str_limited(at, hint, dim, w - at);
                        }
                    }
                    if x < w {
                        if in_sel(eol) {
                            b.move_char(x, ' ', selected, 1);
                        } else if let Some(error) = diag_at(eol) {
                            b.move_char(x, ' ', if error { err_bg(normal) } else { warn_bg(normal) }, 1);
                        }
                    }
                }
            }
            for (py, px, text, on) in &popup {
                if *py == row {
                    b.move_str_limited(*px as usize, text, if *on { pop_s } else { pop_n }, w.saturating_sub(*px as usize));
                }
            }
            for (py, px, text, styles) in &hover {
                if *py == row {
                    let mut x = *px as usize;
                    for (i, ch) in text.chars().enumerate() {
                        let style = styles.get(i).copied().unwrap_or_default();
                        b.move_str_limited(x, &ch.to_string(), style.attr(pop_n, wide), w.saturating_sub(x));
                        x += tvision::text::char_width(ch).max(1);
                    }
                }
            }
            dc.write_line(0, row, size.x, 1, &b);
        }
    }

    fn palette(&self) -> &'static [u8] {
        self.fe.editor.palette
    }

    fn handle_event(&mut self, ev: &mut Event, ctx: &mut Ctx) {
        let cursor = self.fe.editor.cursor();
        let revision = self.fe.editor.revision();
        let viewport_input = matches!(ev, Event::KeyDown(_) | Event::MouseDown(_) | Event::MouseWheel(_));
        self.handle_code_event(ev, ctx);
        let reveal = cursor != self.fe.editor.cursor() || revision != self.fe.editor.revision();
        if reveal || viewport_input {
            self.wrap.resize_top = None;
        }
        let x = self.fe.editor.delta.x;
        self.wrap.sync(&mut self.fe.editor, reveal);
        if !self.wrap.enabled && self.fe.editor.delta.x != x {
            self.resync(ctx);
        }
    }

    fn exec_result(&mut self, tag: u16, command: u16, view: Box<dyn View>, ctx: &mut Ctx) {
        self.fe.exec_result(tag, command, view, ctx);
        self.wrap.sync(&mut self.fe.editor, true);
        // Ответ «Сохранить как»: файл записан под новым именем.
        self.mark_saved();
    }

    fn update_commands(&self, ctx: &mut Ctx) {
        self.fe.update_commands(ctx);
    }

    fn valid(&mut self, command: u16, ctx: &mut Ctx) -> bool {
        self.fe.valid(command, ctx)
    }

    fn change_bounds(&mut self, bounds: Rect) {
        let top = self.wrap.resize_top.unwrap_or_else(|| self.visual_top());
        let old_width = self.vs().size.x;
        self.fe.change_bounds(bounds);
        if !self.wrap.enabled {
            let growth = (bounds.width() - old_width).max(0);
            self.fe.editor.delta.x = (self.fe.editor.delta.x - growth).max(0);
        }
        self.restore_visual_top(top);
        let restored = self.visual_top();
        self.hover = None;
        self.wrap.sync(&mut self.fe.editor, true);
        // Сам терминал и компактная раскладка могут менять границы окна
        // последовательно. Сохраняем исходную верхнюю строку до примерки.
        self.wrap.resize_top = (self.visual_top() != restored).then_some(top);
    }

    fn set_state(&mut self, flag: u16, enable: bool) {
        self.fe.set_state(flag, enable);
    }
}

impl CodeEditor {
    fn handle_code_event(&mut self, ev: &mut Event, ctx: &mut Ctx) {
        let focused = self.fe.editor.vs.is_focused();
        if matches!(ev, Event::KeyDown(_) | Event::MouseDown(_) | Event::Command(_)) {
            self.hover = None;
        }
        // Вставка — единая операция, без дополнения и обработки пар.
        let paste = ev.command() == Some(cm::PASTE)
            || matches!(ev, Event::KeyDown(k)
                if (k.key == Key::Ins && k.mods == Mods::SHIFT)
                    || (matches!(k.key, Key::Char('v' | 'V')) && k.mods.ctrl && !k.mods.alt));
        if focused && paste {
            self.completion = None;
            self.auto_closed.clear();
            let mut paste_event = Event::command_event(cm::PASTE);
            self.fe.handle_event(&mut paste_event, ctx);
            ev.clear();
            return;
        }
        // Открытый список дополнения перехватывает клавиши выбора.
        if self.completion.is_some() {
            match ev {
                Event::KeyDown(k) if focused => {
                    let k = *k;
                    let page = COMPLETION_ROWS as i32 - 1;
                    let auto_untouched = self.completion.as_ref().map(|c| c.auto && !c.navigated).unwrap_or(false);
                    // Сам открывшийся список, вариант не выбран — Enter
                    // закрывает его и дальше работает как обычно (перевод строки).
                    if (k.key, k.mods) == (Key::Enter, Mods::NONE) && auto_untouched {
                        self.completion = None;
                    } else {
                        match (k.key, k.mods) {
                            (Key::Up, Mods::NONE) => self.move_completion(-1),
                            (Key::Down, Mods::NONE) => self.move_completion(1),
                            (Key::PgUp, Mods::NONE) => self.move_completion(-page),
                            (Key::PgDn, Mods::NONE) => self.move_completion(page),
                            (Key::Enter, Mods::NONE) | (Key::Tab, Mods::NONE) => {
                                self.accept_completion();
                                self.resync(ctx);
                            }
                            (Key::Esc, _) => self.completion = None,
                            _ => {
                                // Скобка закрывает список и работает как обычно.
                                if self.brackets(k.key, k.mods) {
                                    self.completion = None;
                                    ev.clear();
                                    self.resync(ctx);
                                    self.after_typing(k.key, ctx);
                                    return;
                                }
                                // Остальное — в редактор, затем перефильтровать.
                                self.fe.handle_event(ev, ctx);
                                self.refilter();
                                self.after_typing(k.key, ctx);
                                return;
                            }
                        }
                        ev.clear();
                        return;
                    }
                }
                Event::MouseDown(_) => self.completion = None,
                _ => {}
            }
        }
        // Контекстное меню: правая кнопка над текстом или Shift+F10.
        if let Event::MouseDown(m) = ev {
            if m.buttons & MB_RIGHT != 0 {
                let m = *m;
                ev.clear();
                self.right_click(m, ctx);
                return;
            }
        }
        if focused && matches!(ev, Event::KeyDown(k) if (k.key, k.mods) == (Key::F(10), Mods::SHIFT)) {
            ev.clear();
            self.menu_at_cursor(ctx);
            return;
        }
        if let Event::KeyDown(k) = ev {
            // Ctrl+Space — дополнение (в терминалах приходит и как Ctrl+@ / NUL).
            if focused && ((k.key == Key::Char(' ') && k.mods.ctrl) || k.key == Key::Char('\0')) {
                ctx.post_command(CM_COMPLETE, Info::None);
                ev.clear();
                return;
            }
            // Alt+Enter, Ctrl+. — быстрые исправления (раньше, чем Enter дойдёт до редактора).
            if focused && ((k.key == Key::Enter && k.mods.alt) || (k.key == Key::Char('.') && k.mods.ctrl)) {
                ctx.post_command(CM_CODE_ACTIONS, Info::None);
                ev.clear();
                return;
            }
        }
        if self.handle_wrap_input(ev, ctx) {
            return;
        }
        // Скобки и кавычки: пара, перешагивание, удаление пары, Enter в {}.
        if let Event::KeyDown(k) = ev {
            let key = k.key;
            if focused && self.brackets(k.key, k.mods) {
                ev.clear();
                self.resync(ctx);
                // `serde = "` — автодополнение версий, как при обычном наборе.
                self.after_typing(key, ctx);
                return;
            }
        }
        // В режиме пробелов шаг считается в экранных ячейках от начала строки.
        if let Event::KeyDown(k) = ev {
            if self.tab_to_spaces && k.key == Key::Tab && k.mods == Mods::NONE && focused {
                let ed = &mut self.fe.editor;
                let at = ed.selection().map_or_else(|| ed.cursor(), |(start, _)| start);
                let x = ed.col_to_x(at.line, at.col);
                let width = ed.tab_width();
                ed.insert_text(&" ".repeat(width - x % width), false);
                self.fe.editor.track_cursor(false);
                ev.clear();
                // Обновить полосы и индикатор — обработкой «пустого» события.
                self.resync(ctx);
                return;
            }
        }
        // Сохранение: сначала rustfmt.
        let save = ev.command().filter(|c| focused && matches!(*c, cm::SAVE | cm::SAVE_AS));
        if save.is_some_and(|command| self.defer_format(ctx, command, None)) {
            ev.clear();
            return;
        }
        let key = match ev {
            Event::KeyDown(k) if focused => Some(k.key),
            _ => None,
        };
        self.fe.handle_event(ev, ctx);
        if save.is_some() {
            self.mark_saved();
        }
        if let Some(k) = key {
            self.after_typing(k, ctx);
        }
    }

}
