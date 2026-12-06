//! Общие импорты для `impl Ide` в подмодулях обработки команд.

pub(crate) use std::path::{Path, PathBuf};

pub(crate) use crate::cmds::*;
pub(crate) use crate::codeedit::CodeWindow;
pub(crate) use crate::dialogs::{self, input_box};
pub(crate) use crate::ide::Ide;
pub(crate) use crate::model::Project;
pub(crate) use crate::runner::After;
pub(crate) use crate::toolwins::{MessagesWindow, MsgEntry, MsgKind, ProblemsWindow, ProjectWindow};
pub(crate) use tvision::{cm, fd, Event, FileDialog, Info, Message, Program};
