//! Раскладка панелей, стартовая страница, сообщения, редактор кода и
//! переключатель открытых файлов.

mod disk;
mod editor;
mod imports;
mod layout;
mod messages;
mod start;
mod switcher;
mod tools;

pub(super) use layout::LayoutState;
