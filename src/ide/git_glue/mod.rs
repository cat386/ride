//! Связь Git с проектом RIDE, окнами и очередью событий IDE.

use crate::i18n::tr;
use super::*;
use crate::git::{self, Branch, Change, Commit, Snapshot, WorktreeUpdate};
use crate::git_ui::Panel;
use std::sync::mpsc::Receiver;

/// Меню «Git».
pub(super) fn menu() -> Menu {
    Menu::new()
        .item(tr("~И~зменения", "~C~hanges"), CM_GIT_SHOW)
        .item(tr("~В~ыбрать ветку...", "~S~witch branch..."), CM_GIT_BRANCH)
        .item(tr("~Н~овая ветка...", "~N~ew branch..."), CM_GIT_NEW_BRANCH)
        .item(tr("Истори~я~ коммитов...", "Commit ~h~istory..."), CM_GIT_HISTORY)
        .item(tr("~С~оздать репозиторий...", "~I~nitialize repository..."), CM_GIT_INIT)
        .separator()
        .item(tr("П~у~ть к Git...", "Git e~x~ecutable..."), CM_GIT_CONFIG)
        .item(tr("Автор: этот ~р~епозиторий...", "~R~epository author..."), CM_GIT_IDENTITY_LOCAL)
        .item(tr("Автор: ~г~лобально...", "Glo~b~al author..."), CM_GIT_IDENTITY_GLOBAL)
        .separator()
        .item(tr("Добавить ~o~rigin...", "Add ~o~rigin..."), CM_GIT_ORIGIN)
        .item(tr("Получить сс~ы~лки (fetch)", "~F~etch"), CM_GIT_FETCH)
        .item(tr("~О~бновить ветку (pull)", "~P~ull"), CM_GIT_PULL)
        .item(tr("~P~ull со слиянием...", "Pull with ~m~erge..."), CM_GIT_PULL_MERGE)
        .item(tr("Слить с ~u~pstream", "Mer~g~e upstream"), CM_GIT_MERGE_UPSTREAM)
        .item(tr("R~e~base на upstream", "R~e~base onto upstream"), CM_GIT_REBASE_UPSTREAM)
        .item(tr("~П~родолжить merge/rebase", "Con~t~inue merge/rebase"), CM_GIT_CONTINUE)
        .item(tr("От~м~енить merge/rebase", "~A~bort merge/rebase"), CM_GIT_ABORT)
        .item(tr("О~т~править ветку (push)...", "P~u~sh branch..."), CM_GIT_PUSH)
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
    pub(super) fn relabel(&mut self, app: &mut Program) {
        if let Some(panel) = &mut self.panel {
            panel.relabel(app);
        }
    }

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
    let url = crate::dialogs::input_box(app, title, tr("~U~RL или путь", "~U~RL or path"), "", 1024, tr("~Д~обавить", "~A~dd"))?;
    let url = url.trim();
    if url.is_empty() {
        return None;
    }
    if let Some(address) = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")) {
        if address.split('/').next().is_some_and(|authority| authority.contains('@')) {
            crate::dialogs::message_box(
                app,
                tr("Введите URL без учётных данных. Для HTTPS Git использует credential helper.", "Enter a URL without credentials. For HTTPS, Git uses its credential helper."),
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
