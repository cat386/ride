//! Связь Git с проектом RIDE, окнами и очередью событий IDE.

use super::*;
use crate::git::{self, Branch, Change, Commit, Snapshot, WorktreeUpdate};
use crate::git_ui::Panel;
use std::sync::mpsc::Receiver;

/// Меню «Git».
pub(super) fn menu() -> Menu {
    Menu::new()
        .item("~И~зменения", CM_GIT_SHOW)
        .item("~В~ыбрать ветку...", CM_GIT_BRANCH)
        .item("~Н~овая ветка...", CM_GIT_NEW_BRANCH)
        .item("Истори~я~ коммитов...", CM_GIT_HISTORY)
        .item("~С~оздать репозиторий...", CM_GIT_INIT)
        .separator()
        .item("П~у~ть к Git...", CM_GIT_CONFIG)
        .item("Автор: этот ~р~епозиторий...", CM_GIT_IDENTITY_LOCAL)
        .item("Автор: ~г~лобально...", CM_GIT_IDENTITY_GLOBAL)
        .separator()
        .item("Добавить ~o~rigin...", CM_GIT_ORIGIN)
        .item("Получить сс~ы~лки (fetch)", CM_GIT_FETCH)
        .item("~О~бновить ветку (pull)", CM_GIT_PULL)
        .item("~P~ull со слиянием...", CM_GIT_PULL_MERGE)
        .item("Слить с ~u~pstream", CM_GIT_MERGE_UPSTREAM)
        .item("R~e~base на upstream", CM_GIT_REBASE_UPSTREAM)
        .item("~П~родолжить merge/rebase", CM_GIT_CONTINUE)
        .item("От~м~енить merge/rebase", CM_GIT_ABORT)
        .item("О~т~править ветку (push)...", CM_GIT_PUSH)
}

/// Результат связывается с поколением проекта. Смена проекта закрывает
/// старую панель, даже если рабочий поток ещё завершает запрос.
#[derive(Default)]
pub(super) struct State {
    pub(in crate::ide::git_glue) panel: Option<Panel>,
    pub(in crate::ide::git_glue) pending: Option<Receiver<git::Result<Outcome>>>,
    pub(in crate::ide::git_glue) generation: u64,
    pub(in crate::ide::git_glue) running_generation: u64,
}

pub(in crate::ide::git_glue) enum PullMode {
    FastForward,
    Merge,
}

pub(in crate::ide::git_glue) enum Outcome {
    Status(Box<Snapshot>, String),
    Cloned(Box<Snapshot>),
    CloneBranches {
        dir: PathBuf,
        destination: PathBuf,
        url: String,
        default: Option<String>,
        branches: Vec<String>,
    },
    Branches(PathBuf, Vec<Branch>),
    History(PathBuf, Vec<Commit>),
    Fetched(PathBuf, String, PullMode),
    Diff(String, String),
    /// Две версии файла для сравнения рядом: заголовок, было, стало.
    Compare(String, String, String),
    HunkList(Change, Vec<crate::git::Hunk>, bool),
    Executable(String, String),
    Message(String),
    Worktree(Box<WorktreeUpdate>, String),
}

impl State {
    /// Закрыть панель Git; ответы ещё идущих задач для старой панели отбрасываются
    /// (новое поколение).
    pub(super) fn reset_panel(&mut self, app: &mut Program) {
        self.generation = self.generation.wrapping_add(1);
        if let Some(panel) = self.panel.take() {
            app.desktop_mut().group.remove(panel.window);
        }
    }

    /// Панель Git (открывается, если закрыта).
    pub(in crate::ide::git_glue) fn panel(&mut self, app: &mut Program) -> &mut Panel {
        if self.panel.as_ref().is_none_or(|p| app.find::<Window>(p.window).is_none()) {
            self.panel = Some(Panel::open(app));
        }
        self.panel.as_mut().unwrap()
    }
}

mod clone;
mod dispatch;
mod imports;
mod panel;
mod tasks;
mod worktree;

/// Итог задачи «новый снимок + сообщение».
pub(in crate::ide::git_glue) fn status(snapshot: Snapshot, message: &str) -> Outcome {
    Outcome::Status(Box::new(snapshot), message.into())
}

/// Спросить адрес удалённого репозитория. Адреса с логином или паролем
/// в URL отклоняются: учётные данные хранит credential helper Git.
pub(in crate::ide::git_glue) fn git_url(app: &mut Program, title: &str) -> Option<String> {
    let url = crate::dialogs::input_box(app, title, "~U~RL или путь", "", 1024, "~Д~обавить")?;
    let url = url.trim();
    if url.is_empty() {
        return None;
    }
    if let Some(address) = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")) {
        if address.split('/').next().is_some_and(|authority| authority.contains('@')) {
            crate::dialogs::message_box(
                app,
                "Введите URL без учётных данных. Для HTTPS Git использует credential helper.",
                mf::ERROR | mf::OK_BUTTON,
            );
            return None;
        }
    }
    Some(url.into())
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod clone_ui_tests;
