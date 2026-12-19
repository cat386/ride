//! Парная скобка или кавычка у курсора — для подсветки в редакторе.
//!
//! Код от строк и комментариев отличается по разбору подсветки синтаксиса
//! ([`highlight_line`]): скобки внутри `"("` и `// (` пару не ищут, а
//! границы строкового или символьного литерала — это края отрезка `Class::Str`.
//!
//! Поиск идёт при каждой отрисовке, поэтому строки разбираются по требованию,
//! от курсора наружу, каждая — один раз. Состояние разбора на начало строки
//! (внутри ли она строки или комментария) даёт кэш подсветки, а без него
//! строки разбираются подряд с начала файла.

use tvision::widgets::editor::Pos;

use crate::highlight::{highlight_line, Class, Lang, State};

/// Дальше этого числа строк от курсора пара не ищется.
pub(super) const PAIR_LINES: usize = 5000;

/// Строка текста с классами символов и состоянием разбора в её конце.
struct Line {
    chars: Vec<char>,
    classes: Vec<Class>,
    end: State,
}

/// Строки окна поиска `lo..hi`, разобранные по требованию.
struct Lines<'a, 's> {
    line: &'a dyn Fn(usize) -> String,
    /// Состояние на начало строки из кэша; `None` — разбор подряд с начала.
    start: Option<&'s mut dyn FnMut(usize) -> State>,
    lang: Lang,
    lo: usize,
    hi: usize,
    parsed: Vec<Option<Line>>,
}

impl Lines<'_, '_> {
    /// Разобрать строку `i`. Состояние на её начало — конец уже разобранной
    /// предыдущей строки, иначе из кэша; без кэша строки разбираются подряд
    /// от ближайшей разобранной выше (или от начала окна) — каждая один раз.
    fn ensure(&mut self, i: usize) {
        let k = i - self.lo;
        if self.parsed[k].is_some() {
            return;
        }
        let state = if let Some(prev) = k.checked_sub(1).and_then(|p| self.parsed[p].as_ref()) {
            prev.end
        } else if let Some(start) = self.start.as_mut() {
            start(i)
        } else {
            let from = self.parsed[..k].iter().rposition(Option::is_some).map_or(0, |j| j + 1);
            let mut state = match from {
                0 => self.state_at_lo(),
                _ => self.parsed[from - 1].as_ref().expect("строка разобрана").end,
            };
            for j in from..k {
                state = self.parse(self.lo + j, state);
            }
            state
        };
        self.parse(i, state);
    }

    /// Разобрать и запомнить строку `i` с состоянием `state` на её начало;
    /// результат — состояние в её конце.
    fn parse(&mut self, i: usize, mut state: State) -> State {
        let chars: Vec<char> = (self.line)(i).chars().collect();
        let classes = highlight_line(&chars, &mut state, self.lang);
        self.parsed[i - self.lo] = Some(Line { chars, classes, end: state });
        state
    }

    /// Состояние на начало окна прямым разбором строк выше него.
    fn state_at_lo(&self) -> State {
        let mut state = State::Normal;
        for j in 0..self.lo {
            let chars: Vec<char> = (self.line)(j).chars().collect();
            highlight_line(&chars, &mut state, self.lang);
        }
        state
    }

    /// Разобранная строка `i` (после [`Lines::ensure`]).
    fn at(&self, i: usize) -> &Line {
        self.parsed[i - self.lo].as_ref().expect("строка разобрана")
    }

    /// Символ позиции и признак «часть литерала». Столбец, равный длине
    /// строки, — перевод строки: он внутри литерала, если строка кончилась в нём.
    fn item(&mut self, (l, c): (usize, usize)) -> (char, bool) {
        self.ensure(l);
        let line = self.at(l);
        match line.chars.get(c) {
            Some(&ch) => (ch, line.classes[c] == Class::Str),
            None => ('\n', matches!(line.end, State::Str | State::Raw(_) | State::TomlMulti | State::YamlBlock(_))),
        }
    }

    /// Предыдущая позиция (через начало строки — на перевод предыдущей).
    fn prev(&mut self, (l, c): (usize, usize)) -> Option<(usize, usize)> {
        if c > 0 {
            return Some((l, c - 1));
        }
        (l > self.lo).then(|| {
            self.ensure(l - 1);
            (l - 1, self.at(l - 1).chars.len())
        })
    }

    /// Следующая позиция (за переводом строки — начало следующей).
    fn next(&mut self, (l, c): (usize, usize)) -> Option<(usize, usize)> {
        self.ensure(l);
        if c < self.at(l).chars.len() {
            Some((l, c + 1))
        } else {
            (l + 1 < self.hi).then_some((l + 1, 0))
        }
    }
}

/// Скобка `c` открывающая: её пара и направление поиска (`true` — вперёд).
fn bracket(c: char) -> Option<(char, bool)> {
    match c {
        '(' => Some((')', true)),
        '[' => Some((']', true)),
        '{' => Some(('}', true)),
        ')' => Some(('(', false)),
        ']' => Some(('[', false)),
        '}' => Some(('{', false)),
        _ => None,
    }
}

/// Символ кода — не строка и не комментарий.
fn is_code(class: Class) -> bool {
    !matches!(class, Class::Str | Class::Comment)
}

/// Пара для курсора `cur`: позиции двух символов (столбцы — в символах).
/// Сначала пробуется символ справа от курсора, затем слева. `line(i)` —
/// текст строки `i`, `n` — число строк, `start(i)` — состояние разбора на
/// начало строки `i` из кэша подсветки (`None` — разбор подряд с первой
/// строки). Для простого текста — `None`.
pub(super) fn find_pair(
    line: impl Fn(usize) -> String,
    n: usize,
    lang: Lang,
    cur: Pos,
    start: Option<&mut dyn FnMut(usize) -> State>,
) -> Option<(Pos, Pos)> {
    if lang == Lang::Plain || cur.line >= n {
        return None;
    }
    // Рядом с курсором нет ни скобки, ни кавычки — ничего не разбирается.
    let here: Vec<char> = line(cur.line).chars().collect();
    let near = |col: Option<usize>| col.and_then(|c| here.get(c)).is_some_and(|c| "()[]{}\"'".contains(*c));
    if !near(Some(cur.col)) && !near(cur.col.checked_sub(1)) {
        return None;
    }
    let lo = cur.line.saturating_sub(PAIR_LINES);
    let hi = (cur.line + PAIR_LINES + 1).min(n);
    let mut lines = Lines { line: &line, start, lang, lo, hi, parsed: (lo..hi).map(|_| None).collect() };
    lines.ensure(cur.line);
    let right = Some(cur.col);
    let left = cur.col.checked_sub(1);
    [right, left].into_iter().flatten().find_map(|col| {
        let l = lines.at(cur.line);
        let c = *l.chars.get(col)?;
        let class = *l.classes.get(col)?;
        let p = Pos::new(cur.line, col);
        if let (Some((other, forward)), true) = (bracket(c), is_code(class)) {
            return Some(match_bracket(&mut lines, cur.line, col, c, other, forward).map(|(ml, mc)| (p, Pos::new(ml, mc))));
        }
        if matches!(c, '"' | '\'') && class == Class::Str {
            return match_quote(&mut lines, cur.line, col).map(|r| r.map(|(ml, mc)| (p, Pos::new(ml, mc))));
        }
        None
    })?
}

/// Парная скобка для `c` в строке `li`, столбце `col`. Считаются только скобки
/// того же вида в коде; вложенность — счётчиком.
fn match_bracket(lines: &mut Lines, li: usize, col: usize, c: char, other: char, forward: bool) -> Option<(usize, usize)> {
    let mut depth = 0usize;
    // `true` — символ закрыл пару (счётчик вернулся к нулю).
    let mut visit = |line: &Line, i: usize| {
        if !is_code(line.classes[i]) {
            return false;
        }
        if line.chars[i] == c {
            depth += 1;
        } else if line.chars[i] == other {
            depth -= 1;
            return depth == 0;
        }
        false
    };
    if forward {
        for l in li..lines.hi {
            lines.ensure(l);
            let line = lines.at(l);
            let from = if l == li { col } else { 0 };
            if let Some(i) = (from..line.chars.len()).find(|&i| visit(line, i)) {
                return Some((l, i));
            }
        }
    } else {
        for l in (lines.lo..=li).rev() {
            lines.ensure(l);
            let line = lines.at(l);
            let to = if l == li { col + 1 } else { line.chars.len() };
            if let Some(i) = (0..to).rev().find(|&i| visit(line, i)) {
                return Some((l, i));
            }
        }
    }
    None
}

/// Кавычка в строке `li`, столбце `col` (символ класса `Str`). Отрезок
/// литерала — подряд идущие символы `Str`; перевод строки входит в него,
/// если разбор в конце строки остался внутри литерала. Пара — первая и
/// последняя кавычка того же вида, что первая кавычка отрезка (`"` у строки,
/// `'` у символа), причём курсор — на одной из них.
///
/// `None` — это не граница литерала (пробовать символ с другой стороны),
/// `Some(None)` — граница, но литерал не закрыт.
fn match_quote(lines: &mut Lines, li: usize, col: usize) -> Option<Option<(usize, usize)>> {
    let here = (li, col);
    // Края отрезка литерала вокруг курсора.
    let mut start = here;
    while let Some(p) = lines.prev(start).filter(|&p| lines.item(p).1) {
        start = p;
    }
    let mut end = here;
    while let Some(p) = lines.next(end).filter(|&p| lines.item(p).1) {
        end = p;
    }
    // Вид кавычки — по первой кавычке отрезка; затем первая и последняя такая.
    let mut pos = start;
    let q = loop {
        let ch = lines.item(pos).0;
        if matches!(ch, '"' | '\'') {
            break ch;
        }
        if pos == end {
            return None;
        }
        pos = lines.next(pos)?;
    };
    let first = pos;
    let mut last = end;
    while lines.item(last).0 != q {
        last = lines.prev(last)?;
    }
    if lines.item(here).0 != q || (here != first && here != last) {
        return None;
    }
    // Одна кавычка или литерал тянется за конец окна — пары нет.
    if first == last || lines.item(end).0 == '\n' {
        return Some(None);
    }
    Some(Some(if here == first { last } else { first }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Пара в тексте `text` для курсора в строке `line`, столбце `col`.
    fn pair(text: &str, line: usize, col: usize) -> Option<((usize, usize), (usize, usize))> {
        let lines: Vec<&str> = text.split('\n').collect();
        find_pair(|i| lines[i].to_string(), lines.len(), Lang::Rust, Pos::new(line, col), None).map(|(a, b)| ((a.line, a.col), (b.line, b.col)))
    }

    #[test]
    fn nested_brackets_right_then_left() {
        let s = "f(a[1], (b))";
        // Справа от курсора — `(` в столбце 1: пара в конце.
        assert_eq!(pair(s, 0, 1), Some(((0, 1), (0, 11))));
        // После `]` справа `,` — берётся скобка слева.
        assert_eq!(pair(s, 0, 6), Some(((0, 5), (0, 3))));
        // Внутренние скобки — своя пара.
        assert_eq!(pair(s, 0, 8), Some(((0, 8), (0, 10))));
        assert_eq!(pair(s, 0, 11), Some(((0, 11), (0, 1))));
        // Справа `1`, слева `[` — пара по левой.
        assert_eq!(pair(s, 0, 4), Some(((0, 3), (0, 5))));
        // Не у скобки.
        assert_eq!(pair("a + b", 0, 2), None);
    }

    #[test]
    fn brackets_in_strings_and_comments_are_skipped() {
        let s = "f(\")\", ')', /* ) */ x) // (";
        assert_eq!(pair(s, 0, 1), Some(((0, 1), (0, 21))));
        assert_eq!(pair(s, 0, 21), Some(((0, 21), (0, 1))));
        // Скобка в строке пары не ищет: берётся кавычка слева от курсора.
        assert_eq!(pair(s, 0, 3), Some(((0, 2), (0, 4))));
        // Скобка в комментарии — тоже нет.
        assert_eq!(pair("x /* ( */", 0, 5), None);
        assert_eq!(pair(s, 0, 26), None);
    }

    #[test]
    fn pair_on_another_line() {
        let s = "fn main() {\n    let v = [\n        1,\n    ];\n}";
        assert_eq!(pair(s, 0, 10), Some(((0, 10), (4, 0))));
        assert_eq!(pair(s, 4, 0), Some(((4, 0), (0, 10))));
        assert_eq!(pair(s, 1, 12), Some(((1, 12), (3, 4))));
    }

    #[test]
    fn unmatched_bracket_has_no_pair() {
        assert_eq!(pair("f(a, b", 0, 1), None);
        assert_eq!(pair("a]", 0, 1), None);
        assert_eq!(pair("(]", 0, 0), None);
    }

    #[test]
    fn string_quotes() {
        let s = r#"let s = "a\"(b";"#;
        assert_eq!(pair(s, 0, 8), Some(((0, 8), (0, 14))));
        assert_eq!(pair(s, 0, 15), Some(((0, 14), (0, 8))));
        // Экранированная кавычка внутри — не граница.
        assert_eq!(pair(s, 0, 10), None);
        // Строка на несколько строк и сырая строка.
        let s = "x = \"one\ntwo\";\ny = r#\"q\"#;";
        assert_eq!(pair(s, 0, 4), Some(((0, 4), (1, 3))));
        assert_eq!(pair(s, 1, 3), Some(((1, 3), (0, 4))));
        assert_eq!(pair(s, 2, 6), Some(((2, 6), (2, 8))));
        // Незакрытая строка.
        assert_eq!(pair("x = \"abc", 0, 4), None);
    }

    #[test]
    fn char_literal_but_not_lifetime() {
        let s = "fn f<'a>(x: &'a str) -> char { 'b' }";
        let open = s.find("'b'").unwrap();
        assert_eq!(pair(s, 0, open), Some(((0, open), (0, open + 2))));
        assert_eq!(pair(s, 0, open + 3), Some(((0, open + 2), (0, open))));
        // `'a` — время жизни: кавычка без пары (слева `<`, тоже не скобка пары).
        assert_eq!(pair(s, 0, 5), None);
        assert_eq!(pair(s, 0, 13), None);
        // Кавычка-символ внутри строки и `'"'` не путаются.
        let s = r#"let c = '"'; let s = "it's";"#;
        assert_eq!(pair(s, 0, 8), Some(((0, 8), (0, 10))));
        // `"` внутри символа — не граница строки: пара — кавычки символа слева.
        assert_eq!(pair(s, 0, 9), Some(((0, 8), (0, 10))));
        let q = s.find("\"it").unwrap();
        assert_eq!(pair(s, 0, q), Some(((0, q), (0, q + 5))));
    }

    /// Состояния на начало строк из кэша подсветки (как в отрисовке большого
    /// файла) дают те же пары, что прямой разбор, в том числе через
    /// многострочный комментарий выше курсора.
    #[test]
    fn cache_starts_match_direct() {
        let text = "fn f() {\n/* (\n  { */\n  g(\"(\");\n}\nlet c = '\"';";
        let lines: Vec<&str> = text.split('\n').collect();
        let mut cache = super::super::hlcache::HlCache::default();
        cache.sync(Lang::Rust, 0, || text.to_string());
        for (l, line) in lines.iter().enumerate() {
            for col in 0..=line.chars().count() {
                let mut start = |i| cache.state_at(i);
                let cached = find_pair(|i| lines[i].to_string(), lines.len(), Lang::Rust, Pos::new(l, col), Some(&mut start));
                let expected = find_pair(|i| lines[i].to_string(), lines.len(), Lang::Rust, Pos::new(l, col), None);
                assert_eq!(cached, expected, "строка {l}, столбец {col}");
            }
        }
        // `{` функции — пара с `}` на строке 4, скобки в комментарии не мешают.
        assert_eq!(pair(text, 0, 7), Some(((0, 7), (4, 0))));
        assert_eq!(pair(text, 1, 3), None, "скобка в комментарии");
    }

    #[test]
    fn plain_text_and_line_limit() {
        assert_eq!(find_pair(|_| "(x)".into(), 1, Lang::Plain, Pos::new(0, 0), None), None);
        let n = PAIR_LINES + 3;
        let text = |i: usize| {
            if i == 0 {
                "(".to_string()
            } else if i == n - 1 {
                ")".to_string()
            } else {
                String::new()
            }
        };
        assert_eq!(find_pair(text, n, Lang::Rust, Pos::new(0, 0), None), None, "пара дальше предела");
        let n = PAIR_LINES;
        let text = |i: usize| {
            if i == 0 {
                "(".to_string()
            } else if i == n - 1 {
                ")".to_string()
            } else {
                String::new()
            }
        };
        assert_eq!(find_pair(text, n, Lang::Rust, Pos::new(0, 0), None), Some((Pos::new(0, 0), Pos::new(n - 1, 0))));
    }
}
