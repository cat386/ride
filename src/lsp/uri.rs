//! Пути и URI `file://`, пересчёт столбцов между символами редактора и
//! единицами LSP (UTF-16 / UTF-32).

use std::path::{Path, PathBuf};

/// Путь → `file:///…` (с процентным кодированием, как в VS Code).
pub fn path_to_uri(p: &Path) -> String {
    let s = p.display().to_string().replace('\\', "/");
    let s = if s.starts_with('/') { s } else { format!("/{}", s) };
    let mut out = String::from("file://");
    for b in s.bytes() {
        let c = b as char;
        if c.is_ascii_alphanumeric() || "/-._~".contains(c) {
            out.push(c);
        } else if c == ':' {
            out.push_str("%3A");
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// `file:///…` → путь.
pub fn uri_to_path(uri: &str) -> PathBuf {
    let rest = uri.strip_prefix("file://").unwrap_or(uri);
    let bytes = rest.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&rest[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    let s = String::from_utf8_lossy(&out).to_string();
    // Windows: «/C:/…» → «C:/…».
    let b = s.as_bytes();
    if b.len() > 2 && b[0] == b'/' && b[2] == b':' && b[1].is_ascii_alphabetic() {
        return PathBuf::from(&s[1..]);
    }
    PathBuf::from(s)
}

/// Кодировка столбцов, о которой договорились с сервером.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    /// Единицы UTF-16 (по умолчанию в LSP).
    Utf16,
    /// Символы Unicode.
    Utf32,
    /// Байты UTF-8.
    Utf8,
}

/// Столбец в символах → столбец в единицах сервера.
pub fn col_to_lsp(line: &str, col: usize, enc: Encoding) -> usize {
    let pre = line.chars().take(col);
    match enc {
        Encoding::Utf32 => col,
        Encoding::Utf16 => pre.map(|c| c.len_utf16()).sum(),
        Encoding::Utf8 => pre.map(|c| c.len_utf8()).sum(),
    }
}

/// Столбец сервера → столбец в символах.
pub fn col_from_lsp(line: &str, col: usize, enc: Encoding) -> usize {
    if enc == Encoding::Utf32 {
        return col;
    }
    let mut units = 0;
    for (i, c) in line.chars().enumerate() {
        if units >= col {
            return i;
        }
        units += if enc == Encoding::Utf16 { c.len_utf16() } else { c.len_utf8() };
    }
    line.chars().count()
}
