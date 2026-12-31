//! Какие тесты запускать «под курсором»: по пути файла внутри пакета и
//! тексту находим цель cargo (`--test`, `--bin`, `--example`) и фильтр —
//! путь функции-теста (`parser::tests::parses_empty` с `--exact`) или
//! модуля (все его тесты).
//!
//! Разбор упрощённый: строки, символы и комментарии вырезаются, скобки
//! считаются. Для обычного кода этого достаточно; макросы, порождающие
//! тесты, не распознаются — тогда запускаются тесты модуля.

use crate::i18n::tr;
use std::path::{Component, Path};

/// Аргументы `cargo test` и подпись для сообщений.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestTarget {
    /// Аргументы после `test`: цель, фильтр и (через `--`) `--exact`.
    pub args: Vec<String>,
    /// Что запускается: «тест parser::tests::empty», «тесты модуля parser».
    pub label: String,
}

/// Цель cargo и путь модуля по пути файла относительно каталога пакета.
fn target_of(rel: &Path) -> Option<(Vec<String>, Vec<String>)> {
    let parts: Vec<String> = rel
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    let stem = |s: &str| s.strip_suffix(".rs").map(str::to_string);
    // Модули по пути: `a/b.rs` → a::b; `a/mod.rs` → a; `main.rs`/`lib.rs` — корень.
    let modules = |rest: &[String]| -> Option<Vec<String>> {
        let (last, dirs) = rest.split_last()?;
        let mut m: Vec<String> = dirs.to_vec();
        let last = stem(last)?;
        if last != "mod" {
            m.push(last);
        }
        Some(m)
    };
    match parts.first().map(String::as_str)? {
        "src" if parts.get(1).map(String::as_str) == Some("bin") => {
            let name = stem(parts.get(2)?).or_else(|| (parts.len() > 3).then(|| parts[2].clone()))?;
            let inner = if parts.len() > 3 { modules(&parts[3..])?.into_iter().filter(|m| m != "main").collect() } else { vec![] };
            Some((vec!["--bin".into(), name], inner))
        }
        "src" => {
            let mut m = modules(&parts[1..])?;
            if parts.len() == 2 && matches!(m.first().map(String::as_str), Some("main" | "lib")) {
                m.clear();
            }
            Some((vec![], m))
        }
        dir @ ("tests" | "examples") => {
            let flag = if dir == "tests" { "--test" } else { "--example" };
            let name = stem(parts.get(1)?).or_else(|| (parts.len() > 2).then(|| parts[1].clone()))?;
            let inner = if parts.len() > 2 { modules(&parts[2..])?.into_iter().filter(|m| m != "main").collect() } else { vec![] };
            Some((vec![flag.into(), name], inner))
        }
        _ => None,
    }
}

/// Строка без строковых и символьных литералов и комментариев (`//`, `/* */`
/// — с переносом состояния между строками).
fn code_only(line: &str, in_block: &mut bool) -> String {
    let c: Vec<char> = line.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if *in_block {
            if c[i] == '*' && c.get(i + 1) == Some(&'/') {
                *in_block = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        match c[i] {
            '/' if c.get(i + 1) == Some(&'/') => break,
            '/' if c.get(i + 1) == Some(&'*') => {
                *in_block = true;
                i += 2;
            }
            '"' => {
                i += 1;
                while i < c.len() && c[i] != '"' {
                    i += if c[i] == '\\' { 2 } else { 1 };
                }
                i += 1;
                out.push_str("\"\"");
            }
            // Символ 'x' / '\n' — но не время жизни 'a.
            '\'' if c.get(i + 2) == Some(&'\'') || (c.get(i + 1) == Some(&'\\') && c[i + 2..].contains(&'\'')) => {
                i += 1;
                while i < c.len() && c[i] != '\'' {
                    i += if c[i] == '\\' { 2 } else { 1 };
                }
                i += 1;
            }
            ch => {
                out.push(ch);
                i += 1;
            }
        }
    }
    out
}

/// Имя после ключевого слова `kw` (`fn name`, `mod name`) в строке кода.
fn name_after(code: &str, kw: &str) -> Option<String> {
    let mut rest = code;
    while let Some(p) = rest.find(kw) {
        let before_ok = rest[..p].chars().last().is_none_or(|c| !c.is_alphanumeric() && c != '_');
        let after = &rest[p + kw.len()..];
        if before_ok && after.starts_with(char::is_whitespace) {
            let name: String = after.trim_start().chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            if !name.is_empty() {
                return Some(name.trim_start_matches("r#").to_string());
            }
        }
        rest = after;
    }
    None
}

/// Атрибут теста: `#[test]`, `#[tokio::test]`, `#[tokio::test(...)]`.
fn is_test_attr(code: &str) -> bool {
    let c: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    c.contains("#[test]") || c.contains("::test]") || c.contains("::test(")
}

#[derive(Clone)]
enum Scope {
    Mod(String),
    Fn { name: String, test: bool },
    Block,
}

/// Тесты для курсора на строке `line` (с 0) файла `rel` (путь от каталога
/// пакета): функция-тест — она одна; иначе — модуль (встроенный `mod` или
/// файл); в корне `main.rs`/`lib.rs` и вне модулей — все тесты цели.
/// `None` — файл не относится к целям cargo (например, `build.rs`).
pub fn test_at(rel: &Path, text: &str, line: usize) -> Option<TestTarget> {
    let (target, base) = target_of(rel)?;
    Some(test_in_target(target, base, text, line))
}

pub(crate) fn test_in_target(target: Vec<String>, base: Vec<String>, text: &str, line: usize) -> TestTarget {
    let mut stack: Vec<Scope> = Vec::new();
    let mut at_cursor: Vec<Scope> = Vec::new();
    let mut in_block = false;
    let mut pending_test = false;
    let mut pending: Option<Scope> = None;
    for (n, raw) in text.lines().enumerate() {
        let code = code_only(raw, &mut in_block);
        if is_test_attr(&code) {
            pending_test = true;
        }
        if let Some(name) = name_after(&code, "mod") {
            pending = Some(Scope::Mod(name));
        } else if let Some(name) = name_after(&code, "fn") {
            pending = Some(Scope::Fn { name, test: std::mem::take(&mut pending_test) });
        }
        // На строке курсора берём самое глубокое вложение: заголовок
        // (`fn x() {`), однострочная функция (`fn x() {}`) и закрывающая
        // скобка относятся к тому, что на этой строке открыто.
        let mut deepest = stack.clone();
        for ch in code.chars() {
            match ch {
                '{' => {
                    stack.push(pending.take().unwrap_or(Scope::Block));
                    if stack.len() > deepest.len() {
                        deepest = stack.clone();
                    }
                }
                '}' => {
                    stack.pop();
                }
                // `mod x;` и объявление без тела.
                ';' => pending = None,
                _ => {}
            }
        }
        if n == line {
            at_cursor = deepest;
            break;
        }
    }
    let mut path = base;
    let mut test_fn = None;
    for s in &at_cursor {
        match s {
            Scope::Mod(m) => path.push(m.clone()),
            Scope::Fn { name, test: true } => {
                test_fn = Some(name.clone());
                break;
            }
            Scope::Fn { .. } | Scope::Block => break,
        }
    }
    let mut args = target;
    let label = if let Some(f) = test_fn {
        path.push(f);
        let full = path.join("::");
        args.extend([full.clone(), "--".into(), "--exact".into()]);
        crate::ui_format!("тест {full}", "test {full}")
    } else if !path.is_empty() {
        let full = path.join("::");
        args.push(format!("{full}::"));
        crate::ui_format!("тесты модуля {full}", "tests in module {full}")
    } else {
        tr("все тесты", "all tests").to_string()
    };
    TestTarget { args, label }
}

#[cfg(test)]
mod tests;
