//! Общие импорты для `impl Ide` в подмодулях LSP.

pub(crate) use super::{apply_text_edits, DocSync, HoverKey, LspState, Srv, Wait, CHANGE_DELAY};
pub(crate) use crate::codeedit::CodeWindow;
pub(crate) use crate::ide::same_file;
pub(crate) use crate::ide::Ide;
pub(crate) use crate::lsp::{
    col_from_lsp, col_to_lsp, CodeAction, Diagnostic, Encoding, LPos, LRange, Location, LspClient, LspEvent, Severity, TextEdit,
};
pub(crate) use crate::toolwins::{MessagesWindow, MsgEntry, MsgKind, Problem};
pub(crate) use std::collections::HashMap;
pub(crate) use std::path::{Path, PathBuf};
pub(crate) use std::time::{Duration, Instant};
pub(crate) use tvision::*;
