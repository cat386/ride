//! Среда RIDE: меню, строка состояния и обработчик команд, который
//! связывает окна между собой (дерево проекта, редакторы кода,
//! сообщения) и управляет проектом и сборкой.
//!
//! Окна не знают друг о друге: они посылают команды, а обработчик
//! [`Ide`] (`AppHandler`) находит нужные окна на рабочем столе. Всё,
//! что должно происходить «само» (вывод cargo появляется в сообщениях,
//! дерево проекта обновляется), делается в `idle`.

mod build_glue;
mod commands_glue;
mod git_glue;
mod handler;
mod help;
mod lifecycle_glue;
mod lsp_glue;
mod menu;
mod paths;
mod prelude;
mod project_glue;
mod state;
mod ui_glue;
mod windows_glue;

pub use help::HELP_SOURCE;
pub use lsp_glue::{LspState, Srv};
pub use menu::{menu_bar, status_line};
pub use paths::same_file;
pub(crate) use prelude::*;
pub use state::Ide;

pub(crate) use paths::{find_project_file, resolve};
