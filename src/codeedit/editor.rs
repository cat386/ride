//! `CodeEditor`: `FileEditor` tvision-rs с подсветкой, диагностиками,
//! автозакрытием скобок и форматированием.

use tvision::*;

use std::path::Path;

use crate::cmds::*;
use crate::highlight::Lang;
use crate::lsp::CompletionItem;

use super::{is_ident_char, Completion, AUTO_COMPLETE};

/// Подчёркнутый диагностикой участок строки (столбцы — в символах).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Underline {
    /// Строка (с 0).
    pub line: usize,
    /// Начальный столбец (включительно).
    pub c0: usize,
    /// Конечный столбец (не включительно).
    pub c1: usize,
    /// Ошибка (иначе — предупреждение).
    pub error: bool,
}

/// `FileEditor` с подсветкой синтаксиса, подчёркиванием диагностик
/// и списком дополнения.
pub struct CodeEditor {
    /// Редактор файла из tvision: текст, курсор, загрузка и сохранение.
    pub fe: FileEditor,
    /// Язык подсветки — по расширению файла.
    pub lang: Lang,
    /// Диагностики сервера LSP для этого файла.
    pub diags: Vec<Underline>,
    /// Сообщения LSP и диапазоны для всплывающих диагностик.
    pub hover_diags: Vec<crate::hover::Diagnostic>,
    /// Подсказки в тексте (crates-lsp): (номер строки с 0, надпись) — серым
    /// в конце строки.
    pub hints: Vec<(usize, String)>,
    /// Список дополнения (если открыт).
    pub completion: Option<Completion>,
    /// Всплывающая подсказка (hover или текст диагностики), если открыта.
    pub hover: Option<crate::hover::Popup>,
    /// Подсвечивать строку курсора.
    pub hl_line: bool,
    /// Подсвечивать столбец курсора.
    pub hl_col: bool,
    /// Закрывать скобки и кавычки: `(` `[` `{` `"` вставляют пару,
    /// закрывающая перешагивает вставленную, Backspace в пустой паре удаляет
    /// обе, Enter в `{}` — разносит по строкам.
    pub auto_close: bool,
    /// Список дополнения сам при наборе имени (от двух букв, файлы .rs).
    pub auto_complete: bool,
    /// Выбранный вариант с дополнительными правками (`use` …) — среда
    /// забирает его и применяет правки (или сначала догружает их у сервера).
    pub accepted: Option<CompletionItem>,
    /// Закрывающие скобки, вставленные сами (строка, символ), — их можно
    /// «перешагнуть», набрав ту же скобку. Сбрасываются при уходе со строки.
    pub(super) auto_closed: Vec<(usize, char)>,
    /// Форматировать перед сохранением этой командой (`None` — не форматировать).
    pub fmt_cmd: Option<String>,
    /// Ошибка последнего форматирования (среда забирает её в окно сообщений).
    pub fmt_error: Option<String>,
    /// Отпечаток файла на диске, с которым совпадает текст редактора
    /// (`None` — файла нет). Среда сверяет его с диском в простое.
    pub disk: Option<DiskStamp>,
    /// Состояния подсветки на начало строк — чтобы отрисовка не разбирала
    /// файл с первой строки каждый кадр.
    pub(super) hl_cache: std::cell::RefCell<super::hlcache::HlCache>,
}

/// Отпечаток файла на диске: время изменения и размер.
pub type DiskStamp = (std::time::SystemTime, u64);

/// Отпечаток файла `path` (`None` — файла нет или он недоступен).
pub fn disk_stamp(path: &Path) -> Option<DiskStamp> {
    let m = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    Some((m.modified().ok()?, m.len()))
}

/// Курсор внутри строки (нечётное число неэкранированных `"` до него) или
/// после комментария `//` (Rust) / `#` (TOML) — там скобки не закрываются.
pub(super) fn in_string_or_comment(before: &str, lang: Lang) -> bool {
    let mut in_str = false;
    let mut esc = false;
    let chars: Vec<char> = before.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if in_str {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '/' if lang == Lang::Rust && chars.get(i + 1) == Some(&'/') => return true,
            '#' if lang == Lang::Toml || lang == Lang::Yaml => return true,
            _ => {}
        }
    }
    in_str
}

impl CodeEditor {
    /// Редактор файла `path`: полосы прокрутки и индикатор — из окна; язык
    /// подсветки определяется по расширению.
    pub fn new(bounds: Rect, h: Option<ViewId>, v: Option<ViewId>, ind: Option<ViewId>, path: &Path) -> Self {
        let mut fe = FileEditor::new(bounds, h, v, ind, path);
        fe.editor.vs.help_ctx = HC_EDITOR;
        // Отступы в Rust — 4 пробела; табуляции в файле тоже показываются.
        CodeEditor {
            fe,
            lang: Lang::from_path(path),
            diags: Vec::new(),
            hover_diags: Vec::new(),
            hints: Vec::new(),
            completion: None,
            hover: None,
            hl_line: true,
            hl_col: true,
            auto_close: true,
            auto_complete: true,
            accepted: None,
            auto_closed: Vec::new(),
            fmt_cmd: None,
            fmt_error: None,
            disk: disk_stamp(path),
            hl_cache: Default::default(),
        }
    }

    /// Текст только что записан на диск или прочитан с него: запомнить
    /// отпечаток файла. Без несохранённых правок — иначе это не «своё»
    /// состояние файла (например, запись не удалась).
    pub fn mark_saved(&mut self) {
        if !self.fe.editor.modified && !self.fe.file_name.as_os_str().is_empty() {
            self.disk = disk_stamp(&self.fe.file_name);
        }
    }

    /// Совпадает ли текст редактора с текстом файла `disk` (без учёта
    /// «\r\n» и перевода строки в конце: редактор хранит строки без них).
    pub fn same_text(&self, disk: &str) -> bool {
        let disk = disk.replace("\r\n", "\n");
        disk.trim_end_matches('\n') == self.fe.editor.text().trim_end_matches('\n')
    }

    /// Заменить весь текст: курсор остаётся на той же строке, прокрутка —
    /// на месте, замена — один шаг отмены (Ctrl+Z возвращает прежний текст).
    pub fn replace_text(&mut self, new: &str) {
        let e = &mut self.fe.editor;
        let cur = e.cursor();
        let delta = e.delta;
        let last = e.line_count().saturating_sub(1);
        let end = Pos::new(last, e.line(last).chars().count());
        e.set_select(Pos::new(0, 0), end);
        e.insert_text(new, false);
        let line = cur.line.min(e.line_count().saturating_sub(1));
        let p = Pos::new(line, cur.col.min(e.line(line).chars().count()));
        e.set_select(p, p);
        e.scroll_to(delta.x, delta.y);
        e.track_cursor(false);
        self.completion = None;
    }

    /// Отформатировать текст rustfmt (если включено и это файл .rs).
    /// Курсор остаётся на той же строке; правка — один шаг отмены.
    /// `true` — текст изменился. При ошибке текст не трогается, а
    /// сообщение кладётся в `fmt_error`.
    pub fn format_now(&mut self) -> bool {
        let Some(cmd) = self.fmt_cmd.clone() else { return false };
        let path = self.fe.file_name.clone();
        if self.lang != Lang::Rust || path.extension().map(|x| x != "rs").unwrap_or(true) {
            return false;
        }
        let text = self.fe.editor.text();
        let new = match crate::rustfmt::format(&text, &path, &cmd) {
            Ok(t) => t,
            Err(err) => {
                self.fmt_error = Some(err);
                return false;
            }
        };
        // Редактор хранит строки без завершающего «\n» у последней:
        // сравниваем без учёта перевода строки в конце файла.
        if new.trim_end_matches('\n') == text.trim_end_matches('\n') {
            return false;
        }
        self.replace_text(&new);
        true
    }

    /// Текст строки до только что набранного символа (слева от курсора).
    fn line_before_cursor(&self) -> String {
        let c = self.fe.editor.cursor();
        self.fe.editor.line(c.line).chars().take(c.col.saturating_sub(1)).collect()
    }

    /// Начало слова под курсором (слева от курсора).
    pub fn word_start(&self) -> Pos {
        let cur = self.fe.editor.cursor();
        let line: Vec<char> = self.fe.editor.line(cur.line).chars().collect();
        let mut c = cur.col.min(line.len());
        while c > 0 && is_ident_char(line[c - 1]) {
            c -= 1;
        }
        Pos::new(cur.line, c)
    }

    /// Слово под курсором (целиком, в обе стороны) и его начало.
    pub fn word_at_cursor(&self) -> (String, Pos) {
        let cur = self.fe.editor.cursor();
        let line: Vec<char> = self.fe.editor.line(cur.line).chars().collect();
        let mut a = cur.col.min(line.len());
        while a > 0 && is_ident_char(line[a - 1]) {
            a -= 1;
        }
        let mut b = cur.col.min(line.len());
        while b < line.len() && is_ident_char(line[b]) {
            b += 1;
        }
        (line[a..b].iter().collect(), Pos::new(cur.line, a))
    }

    /// Обновить полосы прокрутки и индикатор после правки в обход событий.
    pub(super) fn resync(&mut self, ctx: &mut Ctx) {
        let mut nothing = Event::Broadcast(Message::new(0xFFFE));
        self.fe.handle_event(&mut nothing, ctx);
    }

    /// Обработка скобок и кавычек; `true` — клавиша обработана здесь.
    pub(super) fn brackets(&mut self, key: Key, mods: Mods) -> bool {
        if !self.auto_close || self.lang == Lang::Plain || mods.ctrl || mods.alt {
            return false;
        }
        let e = &mut self.fe.editor;
        let cur = e.cursor();
        // Ушли с той строки — вставленные закрывающие уже не «свои».
        self.auto_closed.retain(|(l, _)| *l == cur.line);
        let line: Vec<char> = e.line(cur.line).chars().collect();
        let prev = cur.col.checked_sub(1).and_then(|i| line.get(i)).copied();
        let next = line.get(cur.col).copied();
        let closer = |c: char| match c {
            '(' => Some(')'),
            '[' => Some(']'),
            '{' => Some('}'),
            _ => None,
        };
        match key {
            Key::Char(c) if closer(c).is_some() => {
                let close = closer(c).unwrap();
                if let Some((a, b)) = e.selection() {
                    // Выделение — в скобки; выделенным остаётся то же.
                    let inner = e.selected_text();
                    e.insert_text(&format!("{}{}{}", c, inner, close), false);
                    let start = Pos::new(a.line, a.col + 1);
                    let end = if a.line == b.line { Pos::new(b.line, b.col + 1) } else { b };
                    e.set_select(start, end);
                    e.track_cursor(false);
                    return true;
                }
                let before: String = line[..cur.col.min(line.len())].iter().collect();
                let free = next.map(|n| n.is_whitespace() || ")]},;:".contains(n)).unwrap_or(true);
                if !free || in_string_or_comment(&before, self.lang) {
                    return false;
                }
                e.insert_text(&format!("{}{}", c, close), false);
                let at = Pos::new(cur.line, cur.col + 1);
                e.set_select(at, at);
                e.track_cursor(false);
                self.auto_closed.push((cur.line, close));
                true
            }
            Key::Char('"') => {
                // Своя вставленная кавычка справа — перешагнуть.
                if next == Some('"') && e.selection().is_none() {
                    if let Some(i) = self.auto_closed.iter().rposition(|(_, ch)| *ch == '"') {
                        self.auto_closed.remove(i);
                        let at = Pos::new(cur.line, cur.col + 1);
                        e.set_select(at, at);
                        e.track_cursor(false);
                        return true;
                    }
                }
                if let Some((a, b)) = e.selection() {
                    let inner = e.selected_text();
                    e.insert_text(&format!("\"{}\"", inner), false);
                    let start = Pos::new(a.line, a.col + 1);
                    let end = if a.line == b.line { Pos::new(b.line, b.col + 1) } else { b };
                    e.set_select(start, end);
                    e.track_cursor(false);
                    return true;
                }
                // Внутри строки кавычка закрывает её, в комментарии — просто символ.
                let before: String = line[..cur.col.min(line.len())].iter().collect();
                if in_string_or_comment(&before, self.lang) {
                    return false;
                }
                // После слова — не начало строки (кроме r"…" и b"…" в Rust).
                let word = |c: Option<char>| c.map(|c| c.is_alphanumeric() || c == '_').unwrap_or(false);
                let prev2 = cur.col.checked_sub(2).and_then(|i| line.get(i)).copied();
                let raw = self.lang == Lang::Rust && matches!(prev, Some('r' | 'b')) && !word(prev2);
                if word(prev) && !raw {
                    return false;
                }
                let free = next.map(|n| n.is_whitespace() || ")]},;:".contains(n)).unwrap_or(true);
                if !free {
                    return false;
                }
                e.insert_text("\"\"", false);
                let at = Pos::new(cur.line, cur.col + 1);
                e.set_select(at, at);
                e.track_cursor(false);
                self.auto_closed.push((cur.line, '"'));
                true
            }
            // Закрывающая перед своей же вставленной — перешагнуть.
            Key::Char(c) if matches!(c, ')' | ']' | '}') => {
                if next != Some(c) || e.selection().is_some() {
                    return false;
                }
                let Some(i) = self.auto_closed.iter().rposition(|(_, ch)| *ch == c) else { return false };
                self.auto_closed.remove(i);
                let at = Pos::new(cur.line, cur.col + 1);
                e.set_select(at, at);
                e.track_cursor(false);
                true
            }
            // Backspace в пустой паре — обе скобки (или кавычки).
            Key::Backspace if e.selection().is_none() => {
                let (Some(p), Some(n)) = (prev, next) else { return false };
                // Пустые кавычки — только если левая открывает строку
                // (в «"abc"|"def"» это конец одной строки и начало другой).
                let empty_quotes = p == '"' && n == '"' && {
                    let before: String = line[..cur.col - 1].iter().collect();
                    !in_string_or_comment(&before, self.lang)
                };
                if closer(p) != Some(n) && !empty_quotes {
                    return false;
                }
                e.set_select(Pos::new(cur.line, cur.col - 1), Pos::new(cur.line, cur.col + 1));
                e.insert_text("", false);
                e.track_cursor(false);
                if let Some(i) = self.auto_closed.iter().rposition(|(_, ch)| *ch == n) {
                    self.auto_closed.remove(i);
                }
                true
            }
            // Enter между { и } (или ( ), [ ]) — скобки на разных строках,
            // курсор посередине с отступом на 4 больше.
            Key::Enter if mods == Mods::NONE && e.selection().is_none() => {
                let (Some(p), Some(n)) = (prev, next) else { return false };
                if closer(p) != Some(n) {
                    return false;
                }
                let indent: String = line.iter().take_while(|c| **c == ' ' || **c == '\t').collect();
                e.insert_text(&format!("\n{}    \n{}", indent, indent), false);
                let at = Pos::new(cur.line + 1, indent.chars().count() + 4);
                e.set_select(at, at);
                e.track_cursor(false);
                self.auto_closed.clear();
                true
            }
            _ => false,
        }
    }

    /// После набранного символа: `.` и `::` (Rust); в TOML — `.` (ключи
    /// `package.`, `dependencies.`) и открывающая `"` значения (`serde = "` —
    /// версии пакета от crates-lsp) сами открывают дополнение.
    pub(super) fn after_typing(&mut self, key: Key, ctx: &mut Ctx) {
        let Key::Char(ch) = key else { return };
        // Скобка вызова или запятая между аргументами — подсказка сигнатуры.
        if self.lang == Lang::Rust && (ch == '(' || ch == ',') && !in_string_or_comment(&self.line_before_cursor(), self.lang) {
            ctx.post_command(CM_SIGNATURE, Info::None);
        }
        // Буква имени — список сам (или заново, если прежний был неполным).
        if self.auto_complete && self.lang == Lang::Rust && is_ident_char(ch) {
            if let Some(c) = &self.completion {
                if c.incomplete {
                    ctx.post_command(CM_COMPLETE, Info::Str(AUTO_COMPLETE.into()));
                }
                return;
            }
            if self.word_for_auto_complete() {
                ctx.post_command(CM_COMPLETE, Info::Str(AUTO_COMPLETE.into()));
            }
            return;
        }
        let wanted = match self.lang {
            Lang::Rust => ch == '.' || ch == ':',
            Lang::Toml => ch == '.' || ch == '"',
            _ => false,
        };
        if !wanted {
            return;
        }
        let cur = self.fe.editor.cursor();
        let line: Vec<char> = self.fe.editor.line(cur.line).chars().collect();
        let before = |k: usize| if cur.col >= k { line.get(cur.col - k).copied() } else { None };
        if before(1) != Some(ch) {
            return;
        }
        let trigger = match ch {
            // «..» (диапазон) и число «1.» — не поле.
            '.' if before(2) == Some('.') || before(2).map(|c| c.is_ascii_digit()).unwrap_or(false) => return,
            '.' => ".",
            // Кавычка сразу после «=» (через пробелы) — начало значения.
            '"' => {
                let mut k = 2;
                while before(k) == Some(' ') {
                    k += 1;
                }
                if before(k) != Some('=') {
                    return;
                }
                "\""
            }
            _ if before(2) == Some(':') => "::",
            _ => return,
        };
        ctx.post_command(CM_COMPLETE, Info::Str(trigger.into()));
    }
}
