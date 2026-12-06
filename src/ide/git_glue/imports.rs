//! Общие импорты для `impl Ide` в подмодулях Git.

pub(crate) use crate::cmds::*;
pub(crate) use crate::codeedit::CodeWindow;
pub(crate) use crate::dialogs::{self, input_box, message_box};
pub(crate) use crate::git::{self, Branch, Change, Git, Snapshot, Switch, WorktreeUpdate};
pub(crate) use crate::git_ui;
pub(crate) use crate::ide::{find_project_file, same_file, Ide};
pub(crate) use crate::model::Project;
pub(crate) use std::path::{Path, PathBuf};
pub(crate) use std::sync::mpsc::TryRecvError;
pub(crate) use tvision::*;
