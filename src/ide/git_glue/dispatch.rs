//! Разбор команд Git (`CM_GIT_*`): какая команда, в каком каталоге и какой
//! фоновой задачей выполняется.

use crate::i18n::tr;
use super::imports::*;
use super::{git_url, status, Outcome, PullMode};

impl Ide {
    /// Выполнить команду Git (`CM_GIT_*`). `false` — команда не из диапазона Git.
    /// Пока идёт фоновая операция, новые не запускаются.
    pub(in crate::ide) fn git_command(&mut self, app: &mut Program, command: u16) -> bool {
        if !(CM_GIT_SHOW..=CM_GIT_LAST).contains(&command) {
            return false;
        }
        // Одновременно идёт одна задача Git: две параллельные столкнулись бы
        // на блокировке индекса (`index.lock`).
        if self.git.pending.is_some() {
            self.say_localized(app, crate::ui_variants!("Git: дождитесь текущей операции.", "Git: wait for the current operation to finish."));
            return true;
        }
        // Каталог — корень репозитория из панели или каталог проекта.
        let dir = match self.git_dir(app) {
            Ok(dir) => dir,
            Err(e) => {
                self.git_error(app, e);
                return true;
            }
        };
        match command {
            // Панель открывается сразу (с «Загрузка…»), статус читается в фоне.
            CM_GIT_SHOW | CM_GIT_REFRESH => {
                self.dismiss_start(app);
                self.msgs(app);
                let id = self.git.panel(app).window;
                app.focus(id);
                self.start_git(app, dir, tr("Чтение статуса", "Reading status"), |git| Ok(status(git.snapshot()?, "")));
            }
            CM_GIT_CONFIG => {
                if let Some(path) = dialogs::input_box_with(
                    app,
                    tr("Git — путь к программе", "Git Executable"),
                    tr("~К~оманда или путь к git", "Git ~c~ommand or path"),
                    &self.cfg.git,
                    1024,
                    tr("Со~х~ранить", "~S~ave"),
                    Some(Box::new(dialogs::path_completions)),
                )
                .filter(|s| !s.trim().is_empty())
                {
                    self.start_git(app, dir, tr("Проверка Git", "Checking Git"), move |git| {
                        let version = Git { executable: &path, ..git }.version()?;
                        Ok(Outcome::Executable(path, version))
                    });
                }
            }
            CM_GIT_INIT => {
                if let Some(branch) =
                    input_box(app, tr("Git — новый репозиторий", "Git — New Repository"), tr("~И~мя начальной ветки", "Initial ~b~ranch name"), "main", 200, tr("~С~оздать", "~C~reate")).filter(|s| !s.trim().is_empty())
                {
                    self.git.panel(app);
                    self.start_git(app, dir, tr("Создание репозитория", "Creating repository"), move |git| {
                        Ok(status(git.init(&branch)?, tr("Репозиторий создан.", "Repository created.")))
                    });
                }
            }
            CM_GIT_CLONE => {
                if let Some(request) = git_ui::clone_dialog(app, &self.cfg.default_parent()) {
                    let git_ui::CloneRequest { url, parent, branch } = request;
                    let destination = match git::clone_destination(&parent, &url) {
                        Ok(path) => path,
                        Err(error) => {
                            self.git_error(app, error);
                            return true;
                        }
                    };
                    // Обычный сценарий не зависит от дополнительного
                    // сетевого запроса ls-remote. Список — отдельный режим.
                    match branch {
                        git_ui::CloneBranch::Direct(branch) => self.git_start_clone(app, parent, destination, url, branch),
                        git_ui::CloneBranch::List => {
                            let command_dir = parent.clone();
                            self.start_git(app, parent, tr("Чтение веток сервера", "Reading remote branches"), move |git| {
                                let (default, branches) = git.remote_branches(&url)?;
                                Ok(Outcome::CloneBranches { dir: command_dir, destination, url, default, branches })
                            });
                        }
                    }
                }
            }
            CM_GIT_BRANCH => {
                let selected_dir = dir.clone();
                self.start_git(app, dir, tr("Чтение веток", "Reading branches"), move |git| Ok(Outcome::Branches(selected_dir, git.branches()?)));
            }
            // Команды, которые меняют файлы на диске, требуют сохранённых окон
            // (`git_worktree_ready`), иначе редактор потом перезапишет новую версию.
            CM_GIT_NEW_BRANCH => {
                if self.git_worktree_ready(app) {
                    if let Some(name) = input_box(app, tr("Git — новая ветка", "Git — New Branch"), tr("~И~мя ветки", "~B~ranch name"), "", 200, tr("~С~оздать", "~C~reate")).filter(|s| !s.trim().is_empty())
                    {
                        let result = Git { executable: &self.cfg.git, cwd: &dir }.switch_branch(Switch::Create(name.trim()));
                        self.git_worktree_done(app, result, tr("Новая ветка создана и открыта.", "Created and checked out the new branch."));
                    }
                }
            }
            CM_GIT_PULL => {
                if self.git_worktree_ready(app) {
                    self.start_git(app, dir, tr("Получение изменений для pull", "Fetching changes for pull"), move |git| {
                        let snapshot = git.snapshot()?;
                        git.fetch_upstream()?;
                        Ok(Outcome::Fetched(snapshot.root, snapshot.branch, PullMode::FastForward))
                    });
                }
            }
            CM_GIT_PULL_MERGE => {
                if self.git_worktree_ready(app) {
                    self.start_git(app, dir, "Pull (fetch + merge)", move |git| {
                        let snapshot = git.snapshot()?;
                        git.fetch_upstream()?;
                        Ok(Outcome::Fetched(snapshot.root, snapshot.branch, PullMode::Merge))
                    });
                }
            }
            CM_GIT_MERGE_UPSTREAM => {
                if self.git_worktree_ready(app) {
                    self.start_git(app, dir, tr("Слияние с upstream", "Merging upstream"), |git| {
                        Ok(Outcome::Worktree(Box::new(git.merge_upstream()?), tr("Слияние с upstream.", "Merged upstream.").into()))
                    })
                }
            }
            CM_GIT_REBASE_UPSTREAM => {
                if self.git_worktree_ready(app) {
                    self.start_git(app, dir, tr("Rebase на upstream", "Rebasing onto upstream"), |git| {
                        Ok(Outcome::Worktree(Box::new(git.rebase_upstream()?), tr("Rebase на upstream.", "Rebased onto upstream.").into()))
                    })
                }
            }
            CM_GIT_CONTINUE => {
                if self.git_worktree_ready(app) {
                    self.start_git(app, dir, tr("Продолжение merge/rebase", "Continuing merge or rebase"), |git| {
                        Ok(Outcome::Worktree(Box::new(git.operation_continue()?), tr("Операция продолжена.", "Operation continued.").into()))
                    })
                }
            }
            CM_GIT_ABORT => {
                if message_box(app, tr("Отменить незавершённый merge/rebase?", "Abort the unfinished merge or rebase?"), mf::CONFIRMATION | mf::YES_NO_CANCEL) != cm::YES {
                    return true;
                }
                if self.git_worktree_ready(app) {
                    self.start_git(app, dir, tr("Отмена merge/rebase", "Aborting merge or rebase"), |git| {
                        Ok(Outcome::Worktree(Box::new(git.operation_abort()?), tr("Операция отменена.", "Operation canceled.").into()))
                    })
                }
            }
            CM_GIT_HISTORY => {
                let selected_dir = dir.clone();
                self.start_git(app, dir, tr("Чтение истории", "Reading history"), move |git| Ok(Outcome::History(selected_dir, git.history()?)));
            }
            CM_GIT_FILTER => {
                self.git.panel(app).cycle_filter(app);
            }
            CM_GIT_OPEN => self.git_open_selected(app, dir),
            CM_GIT_HUNKS => self.git_hunks_load(app, dir, false),
            CM_GIT_HUNKS_STAGED => self.git_hunks_load(app, dir, true),
            CM_GIT_DIFF | CM_GIT_DIFF_STAGED | CM_GIT_STAGE | CM_GIT_UNSTAGE | CM_GIT_DISCARD => self.git_selected_command(app, dir, command),
            CM_GIT_COMMIT => {
                // Коммит — только из индекса: в нём должно что-то быть и не должно
                // остаться конфликтов.
                let index_ready = self
                    .git
                    .panel
                    .as_ref()
                    .and_then(|p| p.snapshot.as_ref())
                    .is_some_and(|s| s.changes.iter().any(|c| !matches!(c.index, '.' | '?')) && !s.changes.iter().any(|c| c.unmerged));
                if !index_ready {
                    self.say_localized(app, crate::ui_variants!("Git: сначала подготовьте файлы в индекс и разрешите конфликты.", "Git: stage files and resolve conflicts first."));
                    return true;
                }
                if Self::dirty_windows(app) {
                    self.say_localized(app, crate::ui_variants!("Git: есть несохранённые окна. В коммит попадёт текущее содержимое индекса.", "Git: open editors have unsaved edits. The commit will contain the current index."));
                }
                if let Some(message) = input_box(app, tr("Git — коммит из индекса", "Git — Commit Staged Changes"), tr("~С~ообщение", "Commit ~m~essage"), "", 1024, tr("~К~оммит", "~C~ommit")).filter(|s| !s.trim().is_empty())
                {
                    self.start_git(app, dir, tr("Коммит", "Commit"), move |git| {
                        let output = git.commit(&message)?;
                        Ok(status(git.snapshot()?, output.trim()))
                    });
                }
            }
            CM_GIT_IDENTITY_LOCAL | CM_GIT_IDENTITY_GLOBAL => {
                let local = command == CM_GIT_IDENTITY_LOCAL;
                let title = if local { tr("Git — автор в репозитории", "Git — Repository Author") } else { tr("Git — автор (глобально)", "Git — Global Author") };
                if let Some(name) = input_box(app, title, tr("~И~мя автора", "Author ~n~ame"), "", 250, tr("~Д~алее", "~N~ext")).filter(|s| !s.trim().is_empty()) {
                    if let Some(email) = input_box(app, title, tr("~E~mail автора", "Author ~e~mail"), "", 250, tr("Со~х~ранить", "~S~ave")).filter(|s| !s.trim().is_empty())
                    {
                        self.start_git(app, dir, tr("Настройка автора", "Configuring author"), move |git| {
                            git.identity(local, &name, &email).map(Outcome::Message)
                        });
                    }
                }
            }
            CM_GIT_ORIGIN => {
                if let Some(url) = git_url(app, tr("Git — добавить origin", "Git — Add Origin")) {
                    self.start_git(app, dir, tr("Настройка origin", "Configuring origin"), move |git| git.add_origin(&url).map(Outcome::Message));
                }
            }
            CM_GIT_FETCH => {
                self.start_git(app, dir, "Fetch", |git| {
                    let message = git.fetch()?;
                    Ok(status(git.snapshot()?, &message))
                });
            }
            CM_GIT_PUSH => {
                if message_box(app, tr("Отправить текущую ветку в origin?", "Push the current branch to origin?"), mf::CONFIRMATION | mf::YES_NO_CANCEL) == cm::YES {
                    self.start_git(app, dir, "Push", |git| {
                        let message = git.push()?;
                        Ok(status(git.snapshot()?, message.trim()))
                    });
                }
            }
            _ => unreachable!(),
        }
        true
    }
}
