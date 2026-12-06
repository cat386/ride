//! Имена в коде Rust: проверка идентификаторов и имён пакетов.

/// Символ идентификатора (буква, цифра, `_`; не только латиница).
pub fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Годится ли строка как идентификатор Rust (латиница, цифры, `_`).
pub fn is_ident(s: &str) -> bool {
    let mut ch = s.chars();
    match ch.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    ch.all(|c| c.is_ascii_alphanumeric() || c == '_') && !is_keyword(s)
}

/// Годится ли строка как имя пакета Cargo.
pub fn is_crate_name(s: &str) -> bool {
    !s.is_empty()
        && s.chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false)
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Ключевые слова Rust (их нельзя брать именами).
pub fn is_keyword(s: &str) -> bool {
    crate::highlight::RUST_KEYWORDS.contains(&s)
}
