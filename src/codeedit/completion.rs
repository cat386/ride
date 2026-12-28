//! Список дополнения: варианты сервера, фильтр по набранному, выбор и
//! вставка, строки списка для отрисовки.

use tvision::*;

use crate::lsp::CompletionItem;

use super::editor::in_string_or_comment;
use super::{is_ident_char, CodeEditor};

/// Открытый список дополнения.
///
/// Список рисует сам редактор поверх текста (рядом с курсором), а
/// клавиши Up/Down/PgUp/PgDn/Enter/Tab/Esc перехватывает, пока список
/// открыт. Всё остальное идёт в редактор как обычно, после чего список
/// фильтруется по набранному от `start` до курсора.
#[derive(Clone, Debug)]
pub struct Completion {
    /// Все варианты, присланные сервером (или собранные из слов проекта).
    pub items: Vec<CompletionItem>,
    /// С какого места заменять (начало слова или `textEdit.range.start`).
    pub start: Pos,
    /// Номера показанных вариантов (после фильтра).
    pub shown: Vec<usize>,
    /// Выбранная строка среди `shown`.
    pub sel: usize,
    /// Первая видимая строка среди `shown` (прокрутка списка).
    pub top: usize,
    /// Сервер прислал не всё (`isIncomplete`): при наборе — запросить заново.
    pub incomplete: bool,
    /// Открылся сам при наборе: только варианты, начинающиеся с набранного,
    /// и Enter — перевод строки, пока вариант не выбран стрелками (выбор —
    /// Tab). Иначе набранное слово и Enter в конце строки превращались бы
    /// в первый попавшийся вариант.
    pub auto: bool,
    /// Вариант выбран стрелками.
    pub navigated: bool,
}

/// `Info::Str` команды `CM_COMPLETE` при автопоказе (набор имени): тихо —
/// без сообщения «вариантов нет».
pub const AUTO_COMPLETE: &str = "auto";

/// Наибольшая высота списка дополнения.
pub const COMPLETION_ROWS: usize = 8;

/// Совпадает ли `pat` с `text` как подпоследовательность (без учёта регистра).
fn subsequence(pat: &str, text: &str) -> bool {
    let mut t = text.chars().flat_map(|c| c.to_lowercase());
    pat.chars().flat_map(|c| c.to_lowercase()).all(|p| t.any(|c| c == p))
}

impl CodeEditor {
    /// Открыть список дополнения.
    pub fn open_completion(&mut self, items: Vec<CompletionItem>, start: Pos, incomplete: bool, auto: bool) {
        if items.is_empty() {
            self.completion = None;
            return;
        }
        // Новый ответ на тот же автопоказ — выбор стрелками не теряется.
        let navigated = self.completion.as_ref().map(|c| c.auto && auto && c.navigated).unwrap_or(false);
        self.completion = Some(Completion { items, start, shown: Vec::new(), sel: 0, top: 0, incomplete, auto, navigated });
        self.refilter();
    }

    /// Набранное от начала замены до курсора (`None` — курсор ушёл).
    fn typed_prefix(&self) -> Option<String> {
        let c = self.completion.as_ref()?;
        let cur = self.fe.editor.cursor();
        if cur.line != c.start.line || cur.col < c.start.col {
            return None;
        }
        let line: Vec<char> = self.fe.editor.line(cur.line).chars().collect();
        let s: String = line[c.start.col.min(line.len())..cur.col.min(line.len())].iter().collect();
        // Набран не идентификатор (пробел, скобка…) — список больше не нужен.
        if s.chars().any(|ch| !is_ident_char(ch)) {
            return None;
        }
        Some(s)
    }

    /// Отфильтровать варианты по набранному; закрыть список, если подходящих нет.
    pub fn refilter(&mut self) {
        let Some(prefix) = self.typed_prefix() else {
            self.completion = None;
            return;
        };
        let c = self.completion.as_mut().unwrap();
        let low = prefix.to_lowercase();
        // Сначала — начинающиеся с набранного, затем — содержащие его буквы по порядку.
        let mut shown: Vec<usize> = (0..c.items.len()).filter(|&i| c.items[i].filter.to_lowercase().starts_with(&low)).collect();
        if !c.auto {
            shown
                .extend((0..c.items.len()).filter(|&i| !c.items[i].filter.to_lowercase().starts_with(&low) && subsequence(&low, &c.items[i].filter)));
        }
        if shown.is_empty() {
            self.completion = None;
            return;
        }
        let keep = c.shown.get(c.sel).copied();
        c.shown = shown;
        c.sel = keep.and_then(|k| c.shown.iter().position(|&i| i == k)).unwrap_or(0);
        c.top = c.top.min(c.sel);
        if c.sel >= c.top + COMPLETION_ROWS {
            c.top = c.sel + 1 - COMPLETION_ROWS;
        }
    }

    /// Выбранный вариант.
    pub fn selected_completion(&self) -> Option<&CompletionItem> {
        let c = self.completion.as_ref()?;
        c.items.get(*c.shown.get(c.sel)?)
    }

    /// Вставить выбранный вариант (заменив набранное начало слова).
    pub fn accept_completion(&mut self) {
        let Some(item) = self.selected_completion().cloned() else { return };
        let start = self.completion.as_ref().unwrap().start;
        self.completion = None;
        let e = &mut self.fe.editor;
        let cur = e.cursor();
        // Если сервер предлагал заменить и хвост слова справа — заменяем
        // до конца слова, иначе только набранное.
        let line: Vec<char> = e.line(cur.line).chars().collect();
        let mut end = cur.col.min(line.len());
        if let Some(r) = item.range {
            if r.end.line == cur.line && r.end.col > end {
                while end < line.len() && is_ident_char(line[end]) {
                    end += 1;
                }
            }
        }
        e.set_select(start, Pos::new(cur.line, end));
        e.insert_text(&item.insert, false);
        // `use` и прочие правки — среде (ей известна кодировка сервера).
        if !item.edits.is_empty() || item.resolve.is_some() {
            self.accepted = Some(item.clone());
        }
        let e = &mut self.fe.editor;
        // Курсор — внутрь скобок, если вставлен вызов без аргументов «f()»…
        // нет: оставляем после вставки, как делает большинство редакторов
        // без поддержки сниппетов.
        e.track_cursor(false);
    }

    /// Сдвинуть выбор в списке дополнения: стрелки заворачивают по кругу,
    /// PgUp/PgDn останавливаются на краю; прокрутка следует за выбором.
    pub(super) fn move_completion(&mut self, delta: i32) {
        let Some(c) = &mut self.completion else { return };
        c.navigated = true;
        let n = c.shown.len() as i32;
        let s = (c.sel as i32 + delta).rem_euclid(n.max(1));
        // PgUp/PgDn не «заворачиваются» через край.
        let s = if delta.abs() > 1 { (c.sel as i32 + delta).clamp(0, n - 1) } else { s };
        c.sel = s as usize;
        if c.sel < c.top {
            c.top = c.sel;
        }
        if c.sel >= c.top + COMPLETION_ROWS {
            c.top = c.sel + 1 - COMPLETION_ROWS;
        }
    }

    /// Перед курсором имя от двух букв (не число, не время жизни `'a`), и
    /// курсор не в строке и не в комментарии — пора показать варианты.
    pub(super) fn word_for_auto_complete(&self) -> bool {
        let e = &self.fe.editor;
        let cur = e.cursor();
        let line: Vec<char> = e.line(cur.line).chars().collect();
        let end = cur.col.min(line.len());
        let mut start = end;
        while start > 0 && is_ident_char(line[start - 1]) {
            start -= 1;
        }
        if end - start < 2 || line[start].is_ascii_digit() || (start > 0 && line[start - 1] == '\'') {
            return false;
        }
        // Справа — продолжение слова: правка внутри имени, не набор нового.
        if line.get(end).map(|c| is_ident_char(*c)).unwrap_or(false) {
            return false;
        }
        let before: String = line[..start].iter().collect();
        !in_string_or_comment(&before, self.lang)
    }

    /// Строки списка дополнения: (строка экрана, столбец, текст, выбран ли).
    pub(super) fn completion_rows(&self) -> Vec<(i32, i32, String, bool)> {
        let Some(c) = &self.completion else { return Vec::new() };
        let e = &self.fe.editor;
        let size = e.vs.size;
        let rows = c.shown.len().min(COMPLETION_ROWS);
        let label_w = c.shown.iter().map(|&i| c.items[i].label.chars().count()).max().unwrap_or(0);
        let detail_w = c.shown.iter().map(|&i| c.items[i].detail.chars().count()).max().unwrap_or(0).min(30);
        let w = (label_w + if detail_w > 0 { detail_w + 2 } else { 0 } + 4).clamp(16, 64).min(size.x.max(1) as usize) as i32;
        let Some(caret) = self.visual_point(e.cursor()) else { return Vec::new() };
        let cur_row = caret.y;
        let x0 = self.visual_point(c.start).filter(|p| p.y == cur_row).unwrap_or(caret).x - 2;
        let x = x0.clamp(0, (size.x - w).max(0));
        // Под курсором, если помещается; иначе — над ним.
        let y = if cur_row + 1 + rows as i32 <= size.y { cur_row + 1 } else { (cur_row - rows as i32).max(0) };
        let mut out = Vec::new();
        for r in 0..rows {
            let k = c.top + r;
            let Some(&i) = c.shown.get(k) else { break };
            let it = &c.items[i];
            let icon = match it.kind {
                2..=4 => 'ƒ',  // метод, функция, конструктор
                5 | 10 => '·', // поле, свойство
                6 => 'v',      // переменная
                7 | 22 => 'S', // класс, структура
                8 => 'T',      // интерфейс (типаж)
                9 => 'm',      // модуль
                13 => 'E',     // перечисление
                14 => 'k',     // ключевое слово
                15 => '»',     // сниппет
                20 => 'e',     // вариант перечисления
                21 => 'c',     // константа
                _ => ' ',
            };
            let mut text = format!(" {} {:<lw$}", icon, it.label, lw = label_w);
            if detail_w > 0 {
                let d: String = it.detail.chars().take(detail_w).collect();
                text.push_str("  ");
                text.push_str(&d);
            }
            let text: String = text.chars().take(w as usize).collect();
            let pad = w as usize - text.chars().count().min(w as usize);
            out.push((y + r as i32, x, format!("{}{}", text, " ".repeat(pad)), k == c.sel));
        }
        out
    }
}
