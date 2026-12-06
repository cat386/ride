//! Общие импорты для `impl Ide` в подмодулях запуска и завершения среды.

pub(crate) use crate::cmds::*;
pub(crate) use crate::codeedit::CodeWindow;
pub(crate) use crate::ide::{find_project_file, Ide};
pub(crate) use crate::model::Project;
pub(crate) use crate::toolwins::{MenuClock, MessagesWindow, ProjectWindow};
pub(crate) use std::path::{Path, PathBuf};
pub(crate) use tvision::Program;
