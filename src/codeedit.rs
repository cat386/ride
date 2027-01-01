//! Редактор кода: окно с номерами строк, подсветкой синтаксиса,
//! пометками ошибок сборки и переходом к строке.
//!
//! Основа правки — `FileEditor` из tvision-rs (клавиши WordStar, отмена,
//! поиск и замена, буфер обмена, вопрос о сохранении). Своё здесь: отрисовка
//! в цвете, полоса номеров с точками останова, список дополнения,
//! автозакрытие скобок и кавычек, rustfmt при сохранении, подчёркивание
//! диагностик, подсказки в тексте и контекстное меню.

use tvision::color::{back, bg256, is_bg256, is_fg256, with_back, with_bg256, with_fg256, with_fore};
use tvision::*;

use crate::highlight::Class;

mod completion;
mod editor;
mod gutter;
mod hlcache;
mod menu;
mod pairs;
mod view;
mod window;
mod wrap;

pub use crate::names::is_ident_char;
pub use completion::{Completion, AUTO_COMPLETE, COMPLETION_ROWS};
pub use editor::{disk_stamp, CodeEditor, Underline};
pub use gutter::Gutter;
pub use window::CodeWindow;

/// Атрибут `a` с фоном, взятым из `src` (цвет текста остаётся).
pub fn with_bg_of(a: Attr, src: Attr) -> Attr {
    if is_bg256(src) {
        with_bg256(a, bg256(src))
    } else {
        with_back(a, back(src))
    }
}

/// Ширина полосы номеров строк.
pub const GUTTER_W: i32 = 7 + gutter::FOLD_ICON_CELLS;

mod folds;

/// Цвет класса лексемы на фоне обычного текста `normal`.
pub fn class_attr(normal: Attr, c: Class) -> Attr {
    // 256-цветная тема (gruvbox) — цвета gruvbox; иначе — 16 цветов BIOS.
    if is_bg256(normal) || is_fg256(normal) {
        let fg = match c {
            Class::Normal | Class::Punct => return normal,
            Class::Keyword => 167,
            Class::Type => 214,
            Class::Number => 175,
            Class::Str => 142,
            Class::Comment => 245,
            Class::Macro => 108,
            Class::Attr => 109,
            Class::Lifetime => 208,
        };
        with_fg256(normal, fg)
    } else {
        let fg = match c {
            Class::Normal => return normal,
            Class::Punct => return normal,
            Class::Keyword => 15,
            Class::Type => 11,
            Class::Number => 13,
            Class::Str => 10,
            Class::Comment => 7,
            Class::Macro => 12,
            Class::Attr => 3,
            Class::Lifetime => 13,
        };
        with_fore(normal, fg)
    }
}
