//! Built-in application and widget language.

pub use tvision::locale::Language;

pub(crate) fn tr<'a>(ru: &'a str, en: &'a str) -> &'a str {
    match tvision::locale::language() {
        Language::En => en,
        Language::Ru => ru,
    }
}

#[macro_export]
#[doc(hidden)]
macro_rules! ui_format {
    ($ru:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        match tvision::locale::language() {
            tvision::locale::Language::En => format!($en $(, $arg)*),
            tvision::locale::Language::Ru => format!($ru $(, $arg)*),
        }
    };
}

#[macro_export]
#[doc(hidden)]
macro_rules! ui_variants {
    ($ru:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        [format!($ru $(, $arg)*), format!($en $(, $arg)*)]
    };
}
