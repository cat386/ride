//! Небольшой разбор TOML без внешних зависимостей.
//!
//! Нужен для `Cargo.toml` (состав workspace, имя пакета, зависимости).
//! Результат — то же дерево значений [`Json`], что у модуля
//! [`crate::json`]; порядок ключей сохраняется.
//!
//! Разбор понимает TOML 1.0 без дат и времени: комментарии, простые,
//! в кавычках и составные (`a.b`) ключи, все четыре вида строк, целые
//! (в том числе `0x`, `0o`, `0b`, с `_`), дробные, `inf`/`nan`, логические,
//! массивы (многострочные, с запятой в конце), встроенные таблицы,
//! заголовки `[таблица]` и `[[массив таблиц]]`.

use crate::json::Json;

/// Разобрать документ TOML в дерево значений (корень — объект).
pub fn parse(src: &str) -> Result<Json, String> {
    let mut p = Parser { s: src.chars().collect(), i: 0 };
    let mut root = Json::Obj(Vec::new());
    // Текущая таблица — путь от корня; для массивов таблиц берётся последний элемент.
    let mut current: Vec<String> = Vec::new();
    // Таблицы, явно объявленные заголовком `[…]` (повтор — ошибка).
    let mut declared: Vec<Vec<String>> = Vec::new();
    loop {
        p.skip_blank_lines();
        let Some(c) = p.peek() else { break };
        if c == '[' {
            let aot = p.peek_at(1) == Some('[');
            p.i += if aot { 2 } else { 1 };
            p.spaces();
            let path = p.key_path()?;
            p.spaces();
            if aot {
                p.expect(']')?;
                p.expect(']')?;
            } else {
                p.expect(']')?;
            }
            // Ошибки ниже — о строке заголовка, поэтому её конец — после них.
            let (last, parent) = path.split_last().ok_or_else(|| p.err("пустой заголовок таблицы"))?;
            let tbl = table_mut(&mut root, parent, &p)?;
            if aot {
                match find_mut(tbl, last) {
                    Some(Json::Arr(a)) => a.push(Json::Obj(Vec::new())),
                    Some(_) => return Err(p.err(&format!("«{}» уже задан и это не массив таблиц", last))),
                    None => tbl.push((last.clone(), Json::Arr(vec![Json::Obj(Vec::new())]))),
                }
                // Новый элемент — новые вложенные таблицы.
                declared.retain(|d| !d.starts_with(&path));
            } else {
                if declared.contains(&path) {
                    return Err(p.err(&format!("таблица [{}] объявлена дважды", path.join("."))));
                }
                declared.push(path.clone());
                match find_mut(tbl, last) {
                    Some(Json::Obj(_)) => {}
                    Some(_) => return Err(p.err(&format!("«{}» уже задан и это не таблица", last))),
                    None => tbl.push((last.clone(), Json::Obj(Vec::new()))),
                }
            }
            current = path;
            p.end_of_line()?;
        } else {
            let path = p.key_path()?;
            p.spaces();
            p.expect('=')?;
            p.spaces();
            let v = p.value()?;
            let tbl = table_mut(&mut root, &current, &p)?;
            insert(tbl, &path, v, &p)?;
            p.end_of_line()?;
        }
    }
    Ok(root)
}

/// Значение по ключу `k` в таблице (для изменения).
fn find_mut<'a>(tbl: &'a mut [(String, Json)], k: &str) -> Option<&'a mut Json> {
    tbl.iter_mut().find(|(n, _)| n == k).map(|(_, v)| v)
}

/// Таблица по пути (недостающие создаются; у массива таблиц — последний элемент).
fn table_mut<'a>(root: &'a mut Json, path: &[String], p: &Parser) -> Result<&'a mut Vec<(String, Json)>, String> {
    let mut cur = root;
    for k in path {
        let Json::Obj(tbl) = cur else { return Err(p.err("ожидалась таблица")) };
        if find_mut(tbl, k).is_none() {
            tbl.push((k.clone(), Json::Obj(Vec::new())));
        }
        let next = find_mut(tbl, k).expect("только что добавлен");
        cur = match next {
            Json::Arr(a) => a.last_mut().filter(|x| matches!(x, Json::Obj(_))).ok_or_else(|| p.err(&format!("«{}» — не таблица", k)))?,
            Json::Obj(_) => next,
            _ => return Err(p.err(&format!("«{}» уже задан и это не таблица", k))),
        };
    }
    match cur {
        Json::Obj(t) => Ok(t),
        _ => Err(p.err("ожидалась таблица")),
    }
}

/// Записать значение по составному ключу `a.b.c` (промежуточные таблицы создаются).
fn insert(tbl: &mut Vec<(String, Json)>, path: &[String], v: Json, p: &Parser) -> Result<(), String> {
    let (last, inner) = path.split_last().ok_or_else(|| p.err("пустой ключ"))?;
    let mut t = tbl;
    for k in inner {
        if find_mut(t, k).is_none() {
            t.push((k.clone(), Json::Obj(Vec::new())));
        }
        match find_mut(t, k) {
            Some(Json::Obj(next)) => t = next,
            _ => return Err(p.err(&format!("«{}» уже задан и это не таблица", k))),
        }
    }
    if find_mut(t, last).is_some() {
        return Err(p.err(&format!("ключ «{}» задан дважды", last)));
    }
    t.push((last.clone(), v));
    Ok(())
}

struct Parser {
    s: Vec<char>,
    i: usize,
}

impl Parser {
    /// Текст ошибки разбора с номером строки.
    fn err(&self, msg: &str) -> String {
        let line = self.s[..self.i.min(self.s.len())].iter().filter(|&&c| c == '\n').count() + 1;
        format!("TOML, строка {}: {}", line, msg)
    }

    /// Текущий символ.
    fn peek(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }

    /// Символ через `k` позиций от текущего.
    fn peek_at(&self, k: usize) -> Option<char> {
        self.s.get(self.i + k).copied()
    }

    /// Начинается ли текст с текущей позиции с `t`.
    fn starts(&self, t: &str) -> bool {
        t.chars().enumerate().all(|(k, c)| self.peek_at(k) == Some(c))
    }

    /// Пропустить символ `c` или вернуть ошибку.
    fn expect(&mut self, c: char) -> Result<(), String> {
        if self.peek() == Some(c) {
            self.i += 1;
            Ok(())
        } else {
            Err(self.err(&format!("ожидалось «{}»", c)))
        }
    }

    /// Пробелы и табуляции.
    fn spaces(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t')) {
            self.i += 1;
        }
    }

    /// Пропустить комментарий `# …` до конца строки (сам перевод строки остаётся).
    fn comment(&mut self) {
        if self.peek() == Some('#') {
            while !matches!(self.peek(), None | Some('\n')) {
                self.i += 1;
            }
        }
    }

    /// Пустые строки, пробелы и комментарии.
    fn skip_blank_lines(&mut self) {
        loop {
            self.spaces();
            self.comment();
            match self.peek() {
                Some('\n') => self.i += 1,
                Some('\r') if self.peek_at(1) == Some('\n') => self.i += 2,
                _ => return,
            }
        }
    }

    /// После значения или заголовка — только комментарий и конец строки.
    fn end_of_line(&mut self) -> Result<(), String> {
        self.spaces();
        self.comment();
        match self.peek() {
            None => Ok(()),
            Some('\n') => {
                self.i += 1;
                Ok(())
            }
            Some('\r') if self.peek_at(1) == Some('\n') => {
                self.i += 2;
                Ok(())
            }
            Some(c) => Err(self.err(&format!("лишнее «{}» в конце строки", c))),
        }
    }

    /// Пробелы, переводы строк и комментарии (внутри массивов).
    fn ws_nl(&mut self) {
        loop {
            self.spaces();
            self.comment();
            match self.peek() {
                Some('\n' | '\r') => self.i += 1,
                _ => return,
            }
        }
    }

    /// Ключ: `a`, `"a b"`, `'a'`, составной `a."b".c`.
    fn key_path(&mut self) -> Result<Vec<String>, String> {
        let mut path = Vec::new();
        loop {
            self.spaces();
            let k = match self.peek() {
                Some('"') => {
                    if self.starts("\"\"\"") {
                        return Err(self.err("многострочная строка не может быть ключом"));
                    }
                    self.basic_string()?
                }
                Some('\'') => {
                    if self.starts("'''") {
                        return Err(self.err("многострочная строка не может быть ключом"));
                    }
                    self.literal_string()?
                }
                _ => {
                    let st = self.i;
                    while matches!(self.peek(), Some(c) if c.is_ascii_alphanumeric() || c == '_' || c == '-') {
                        self.i += 1;
                    }
                    if st == self.i {
                        return Err(self.err("ожидался ключ"));
                    }
                    self.s[st..self.i].iter().collect()
                }
            };
            path.push(k);
            self.spaces();
            if self.peek() == Some('.') {
                self.i += 1;
            } else {
                return Ok(path);
            }
        }
    }

    /// Разобрать значение: строки четырёх видов, массив, встроенная таблица,
    /// логическое значение или число.
    fn value(&mut self) -> Result<Json, String> {
        match self.peek() {
            Some('"') if self.starts("\"\"\"") => self.multi_basic().map(Json::Str),
            Some('"') => self.basic_string().map(Json::Str),
            Some('\'') if self.starts("'''") => self.multi_literal().map(Json::Str),
            Some('\'') => self.literal_string().map(Json::Str),
            Some('[') => self.array(),
            Some('{') => self.inline_table(),
            Some('t') if self.starts("true") => {
                self.i += 4;
                Ok(Json::Bool(true))
            }
            Some('f') if self.starts("false") => {
                self.i += 5;
                Ok(Json::Bool(false))
            }
            Some(c) if c.is_ascii_digit() || c == '+' || c == '-' || c == 'i' || c == 'n' => self.number(),
            Some(c) => Err(self.err(&format!("неожиданное «{}» — ожидалось значение", c))),
            None => Err(self.err("ожидалось значение, а файл кончился")),
        }
    }

    /// `\…` в строке в двойных кавычках.
    fn escape(&mut self, out: &mut String) -> Result<(), String> {
        let c = self.peek().ok_or_else(|| self.err("строка не закрыта"))?;
        self.i += 1;
        match c {
            'b' => out.push('\u{8}'),
            't' => out.push('\t'),
            'n' => out.push('\n'),
            'f' => out.push('\u{c}'),
            'r' => out.push('\r'),
            'e' => out.push('\u{1b}'),
            '"' => out.push('"'),
            '\\' => out.push('\\'),
            'u' | 'U' => {
                let n = if c == 'u' { 4 } else { 8 };
                let hex: String = self.s.get(self.i..self.i + n).map(|h| h.iter().collect()).unwrap_or_default();
                let code = u32::from_str_radix(&hex, 16).ok().filter(|_| hex.len() == n).ok_or_else(|| self.err("неверный \\u в строке"))?;
                out.push(char::from_u32(code).ok_or_else(|| self.err("неверный код символа"))?);
                self.i += n;
            }
            c => return Err(self.err(&format!("неизвестная последовательность «\\{}»", c))),
        }
        Ok(())
    }

    /// Обычная строка `"…"` с escape-последовательностями, в одну строку.
    fn basic_string(&mut self) -> Result<String, String> {
        self.expect('"')?;
        let mut out = String::new();
        loop {
            match self.peek() {
                None | Some('\n') => return Err(self.err("строка не закрыта")),
                Some('"') => {
                    self.i += 1;
                    return Ok(out);
                }
                Some('\\') => {
                    self.i += 1;
                    self.escape(&mut out)?;
                }
                Some(c) => {
                    out.push(c);
                    self.i += 1;
                }
            }
        }
    }

    /// Буквальная строка `'…'`: без escape, в одну строку.
    fn literal_string(&mut self) -> Result<String, String> {
        self.expect('\'')?;
        let st = self.i;
        loop {
            match self.peek() {
                None | Some('\n') => return Err(self.err("строка не закрыта")),
                Some('\'') => {
                    let s = self.s[st..self.i].iter().collect();
                    self.i += 1;
                    return Ok(s);
                }
                Some(_) => self.i += 1,
            }
        }
    }

    /// Перевод строки сразу после открывающих кавычек не входит в строку.
    fn skip_first_newline(&mut self) {
        if self.peek() == Some('\n') {
            self.i += 1;
        } else if self.starts("\r\n") {
            self.i += 2;
        }
    }

    /// Многострочная строка `"""…"""`: первый перевод строки отбрасывается,
    /// `\` в конце строки склеивает её со следующей.
    fn multi_basic(&mut self) -> Result<String, String> {
        self.i += 3;
        self.skip_first_newline();
        let mut out = String::new();
        loop {
            if self.starts("\"\"\"") {
                // До двух кавычек перед закрывающими входят в строку: `""""" `.
                let mut n = 3;
                while self.peek_at(n) == Some('"') && n < 5 {
                    n += 1;
                }
                for _ in 3..n {
                    out.push('"');
                }
                self.i += n;
                return Ok(out);
            }
            match self.peek() {
                None => return Err(self.err("многострочная строка не закрыта")),
                Some('\\') => {
                    // `\` в конце строки — продолжение: пробелы и переводы строк пропускаются.
                    let mut k = 1;
                    while matches!(self.peek_at(k), Some(' ' | '\t')) {
                        k += 1;
                    }
                    if matches!(self.peek_at(k), Some('\n' | '\r')) {
                        self.i += k;
                        while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r')) {
                            self.i += 1;
                        }
                    } else {
                        self.i += 1;
                        self.escape(&mut out)?;
                    }
                }
                Some('\r') if self.peek_at(1) == Some('\n') => {
                    out.push('\n');
                    self.i += 2;
                }
                Some(c) => {
                    out.push(c);
                    self.i += 1;
                }
            }
        }
    }

    /// Многострочная буквальная строка `'''…'''` без escape.
    fn multi_literal(&mut self) -> Result<String, String> {
        self.i += 3;
        self.skip_first_newline();
        let mut out = String::new();
        loop {
            if self.starts("'''") {
                let mut n = 3;
                while self.peek_at(n) == Some('\'') && n < 5 {
                    n += 1;
                }
                for _ in 3..n {
                    out.push('\'');
                }
                self.i += n;
                return Ok(out);
            }
            match self.peek() {
                None => return Err(self.err("многострочная строка не закрыта")),
                Some('\r') if self.peek_at(1) == Some('\n') => {
                    out.push('\n');
                    self.i += 2;
                }
                Some(c) => {
                    out.push(c);
                    self.i += 1;
                }
            }
        }
    }

    /// Число: целое (в том числе `0x`, `0o`, `0b`, с `_`), дробное, `inf` или `nan`.
    /// Даты и время не поддерживаются.
    fn number(&mut self) -> Result<Json, String> {
        let st = self.i;
        while matches!(self.peek(), Some(c) if c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.' | '_')) {
            // Знак допустим только в начале и после экспоненты.
            if matches!(self.peek(), Some('+' | '-')) && self.i > st && !matches!(self.s[self.i - 1], 'e' | 'E') {
                break;
            }
            self.i += 1;
        }
        let raw: String = self.s[st..self.i].iter().collect();
        // 1979-05-27, 07:32:00 — дата или время.
        if matches!(self.peek(), Some('-' | ':')) && !raw.is_empty() && raw.chars().all(|c| c.is_ascii_digit()) {
            return Err(self.err("даты и время в файлах RIDE не поддерживаются"));
        }
        let bad = || self.err(&format!("неверное число «{}»", raw));
        let (sign, body) = match raw.strip_prefix('-') {
            Some(b) => (-1.0, b),
            None => (1.0, raw.strip_prefix('+').unwrap_or(&raw)),
        };
        match body {
            "inf" => return Ok(Json::Num(sign * f64::INFINITY)),
            "nan" => return Ok(Json::Num(f64::NAN)),
            _ => {}
        }
        let b = body.as_bytes();
        if body.contains(':') || (b.len() >= 5 && b[..4].iter().all(u8::is_ascii_digit) && b[4] == b'-') {
            return Err(self.err("даты и время в файлах RIDE не поддерживаются"));
        }
        if body.starts_with('_') || body.ends_with('_') || body.contains("__") {
            return Err(bad());
        }
        let clean = body.replace('_', "");
        for (prefix, radix) in [("0x", 16), ("0o", 8), ("0b", 2)] {
            if let Some(d) = clean.strip_prefix(prefix) {
                if sign < 0.0 || raw.starts_with('+') {
                    return Err(bad());
                }
                return i64::from_str_radix(d, radix).map(|n| Json::Num(n as f64)).map_err(|_| bad());
            }
        }
        // Ведущие нули запрещены (кроме самого 0 и дробной части).
        let int_part = clean.split(['.', 'e', 'E']).next().unwrap_or("");
        if int_part.len() > 1 && int_part.starts_with('0') {
            return Err(bad());
        }
        if !clean.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
            return Err(bad());
        }
        if clean.contains(['.', 'e', 'E']) {
            if clean.contains(".e") || clean.contains(".E") || clean.ends_with('.') {
                return Err(bad());
            }
            clean.parse::<f64>().map(|n| Json::Num(sign * n)).map_err(|_| bad())
        } else {
            clean.parse::<i64>().map(|n| Json::Num(sign * n as f64)).map_err(|_| bad())
        }
    }

    /// Массив `[…]`: элементы могут идти на разных строках, допустима
    /// запятая после последнего.
    fn array(&mut self) -> Result<Json, String> {
        self.expect('[')?;
        let mut v = Vec::new();
        loop {
            self.ws_nl();
            if self.peek() == Some(']') {
                self.i += 1;
                return Ok(Json::Arr(v));
            }
            v.push(self.value()?);
            self.ws_nl();
            match self.peek() {
                Some(',') => self.i += 1,
                Some(']') => {
                    self.i += 1;
                    return Ok(Json::Arr(v));
                }
                _ => return Err(self.err("в массиве ожидалась «,» или «]»")),
            }
        }
    }

    /// Встроенная таблица `{ ключ = значение, … }` — в одну строку.
    fn inline_table(&mut self) -> Result<Json, String> {
        self.expect('{')?;
        let mut t: Vec<(String, Json)> = Vec::new();
        self.spaces();
        if self.peek() == Some('}') {
            self.i += 1;
            return Ok(Json::Obj(t));
        }
        loop {
            let path = self.key_path()?;
            self.spaces();
            self.expect('=')?;
            self.spaces();
            let v = self.value()?;
            insert(&mut t, &path, v, self)?;
            self.spaces();
            match self.peek() {
                Some(',') => {
                    self.i += 1;
                    self.spaces();
                }
                Some('}') => {
                    self.i += 1;
                    return Ok(Json::Obj(t));
                }
                _ => return Err(self.err("во встроенной таблице ожидалась «,» или «}»")),
            }
        }
    }
}

#[cfg(test)]
mod tests;
