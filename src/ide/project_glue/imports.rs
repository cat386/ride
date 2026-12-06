//! Общие импорты для `impl Ide` в подмодулях проекта.

pub(crate) use crate::codeedit::CodeWindow;
pub(crate) use crate::dialogs::{self, message_box};
pub(crate) use crate::ide::Ide;
pub(crate) use crate::model::Project;
pub(crate) use std::path::{Path, PathBuf};
pub(crate) use tvision::{cm, fd, mf, FileDialog, FileList, ListBox, Program, View};
