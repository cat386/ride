//! Общие импорты для `impl Ide` в подмодулях сборки и запуска.

pub(crate) use std::collections::HashMap;
pub(crate) use std::path::PathBuf;

pub(crate) use crate::codeedit::CodeWindow;
pub(crate) use crate::debug;
pub(crate) use crate::dialogs;
pub(crate) use crate::ide::{resolve, same_file, Ide};
pub(crate) use crate::model;
pub(crate) use crate::runner::{After, Job, JobMsg};
pub(crate) use crate::toolwins::{parse_owned_cargo_line, MessagesWindow, MsgKind, Problem, ProblemsWindow};
pub(crate) use tvision::{cm, Program, ToastLevel, View};
