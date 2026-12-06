//! Общие импорты для `impl Ide` в подмодулях окон.

pub(crate) use crate::codeedit::CodeWindow;
pub(crate) use crate::dialogs::{self, message_box};
pub(crate) use crate::ide::{resolve, same_file, Ide};
pub(crate) use crate::toolwins::{parse_cargo_line, MessagesWindow, MsgEntry, MsgKind, ProjectWindow};
pub(crate) use std::path::{Path, PathBuf};
pub(crate) use tvision::{mf, Program, Rect, View, ViewId};
