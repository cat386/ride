//! RIDE — консольная IDE для Rust на tvision-rs: редактор кода с подсветкой
//! и LSP, сборка, запуск, тесты и отладка через cargo, Git, поиск по проекту.
//!
//! | Модуль | Что в нём |
//! |--------|-----------|
//! | [`model`] | проект (`.ride/project.yaml`), параметры сборки, сведения из `Cargo.toml` |
//! | [`toolwins`] | дерево проекта, сообщения, ошибки и предупреждения |
//! | [`codeedit`], [`highlight`], [`hover`] | редактор кода, подсветка, всплывающие подсказки |
//! | [`lsp`], [`words`] | клиент LSP (rust-analyzer, crates-lsp), слова проекта для дополнения |
//! | [`runner`] | запуск cargo в фоне |
//! | [`debug`] | отладка lldb/gdb после сборки |
//! | [`git`] | работа с git |
//! | [`dialogs`] | диалоги и настройки среды |
//! | [`yaml`], [`toml`], [`json`] | файл проекта (YAML), Cargo.toml (TOML), настройки (JSON) |
//! | [`names`] | имена Rust |
//! | [`ide`] | среда: меню, [`ide::Ide`], glue-модули (проект, git, сборка, LSP…) |

mod cargo_metadata;
pub mod cmds;
pub mod codeedit;
mod dap;
pub mod debug;
pub mod dialogs;
mod file_selector;
mod fileio;
pub mod git;
mod git_ui;
pub mod highlight;
mod i18n;
mod comments;
pub mod hover;
pub mod ide;
pub mod json;
mod keyboard_layout;
pub mod lsp;
pub mod model;
pub mod modfile;
pub mod names;
pub mod runner;
pub mod rustfmt;
mod start_page;
pub mod testpick;
mod testresults;
pub mod textsearch;
pub mod toml;
pub mod toolwins;
pub mod ui_commands;
pub mod words;
pub mod yaml;
