//! Объявления модулей при создании, переименовании и удалении файлов `.rs`:
//! где родительский модуль (`main.rs`/`lib.rs`, `foo.rs` или `foo/mod.rs`) и
//! как добавить, переименовать или убрать в нём строку `mod имя;`.

use std::path::{Path, PathBuf};

/// Файл родительского модуля для `file` (`src/…/имя.rs`); `None` — файл не
/// в `src` пакета или родитель не найден (например, `src/bin/x.rs`).
pub fn parent_module(file: &Path) -> Option<PathBuf> {
    let dir = file.parent()?;
    let stem = file.file_stem()?.to_string_lossy().into_owned();
    if stem == "mod" || stem == "main" || stem == "lib" {
        // Сам корень или `mod.rs` — его объявляет уровень выше.
        if stem != "mod" {
            return None;
        }
        return parent_module(dir.with_extension("rs").as_path()).or_else(|| {
            let up = dir.parent()?;
            let name = dir.file_name()?.to_string_lossy().into_owned();
            parent_module(&up.join(format!("{name}.rs")))
        });
    }
    if dir.file_name().is_some_and(|n| n == "src") {
        let lib = dir.join("lib.rs");
        let main = dir.join("main.rs");
        return [lib, main].into_iter().find(|p| p.is_file());
    }
    if dir.file_name().is_some_and(|n| n == "bin") && dir.parent().and_then(|p| p.file_name()).is_some_and(|n| n == "src") {
        return None;
    }
    let as_file = dir.with_extension("rs");
    let as_mod = dir.join("mod.rs");
    [as_file, as_mod].into_iter().find(|p| p.is_file())
}

/// Строка объявления модуля `name`: `mod name;` / `pub mod name;` (с отступом).
fn is_decl(line: &str, name: &str) -> bool {
    let t = line.trim();
    let t = t.strip_prefix("pub ").or_else(|| t.strip_prefix("pub(crate) ")).unwrap_or(t);
    t.strip_prefix("mod ").and_then(|r| r.strip_suffix(';')).is_some_and(|n| n.trim() == name)
}

/// Добавить `mod name;` после последнего объявления модуля верхнего уровня
/// (или после вступительных `//!` и `#![…]`). `None` — уже объявлен.
pub fn add_mod(text: &str, name: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.iter().any(|l| is_decl(l, name)) {
        return None;
    }
    let decl = |l: &&str| {
        let t = l.trim_start_matches("pub ").trim_start_matches("pub(crate) ");
        l.starts_with(['m', 'p']) && t.starts_with("mod ") && t.trim_end().ends_with(';')
    };
    let at = match lines.iter().rposition(decl) {
        Some(i) => i + 1,
        None => lines.iter().position(|l| !(l.starts_with("//!") || l.starts_with("#![") || l.trim().is_empty())).unwrap_or(lines.len()),
    };
    let mut out: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
    let blank_after = at < out.len() && !lines.iter().any(decl) && !out[at].trim().is_empty();
    out.insert(at, format!("mod {name};"));
    if blank_after {
        out.insert(at + 1, String::new());
    }
    Some(out.join("\n") + "\n")
}

/// Переименовать объявление `mod from;` → `mod to;`. `None` — не найдено.
pub fn rename_mod(text: &str, from: &str, to: &str) -> Option<String> {
    let mut found = false;
    let out: Vec<String> = text
        .lines()
        .map(|l| {
            if is_decl(l, from) {
                found = true;
                l.replacen(&format!("mod {from}"), &format!("mod {to}"), 1)
            } else {
                l.to_string()
            }
        })
        .collect();
    found.then(|| out.join("\n") + "\n")
}

/// Убрать объявление `mod name;`. `None` — не найдено.
pub fn remove_mod(text: &str, name: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let i = lines.iter().position(|l| is_decl(l, name))?;
    let mut out: Vec<&str> = lines.clone();
    out.remove(i);
    Some(out.join("\n") + "\n")
}

#[cfg(test)]
mod tests;
