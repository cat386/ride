//! Разбор команд Git (`CM_GIT_*`): какая команда, в каком каталоге и какой
//! фоновой задачей выполняется.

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
            self.say(app, "Git: дождитесь текущей операции.");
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
                self.start_git(app, dir, "Чтение статуса", |git| Ok(status(git.snapshot()?, "")));
            }
            CM_GIT_CONFIG => {
                if let Some(path) = dialogs::input_box_with(
                    app,
                    "Git — путь к программе",
                    "~К~оманда или путь к git",
                    &self.cfg.git,
                    1024,
                    "Со~х~ранить",
                    Some(Box::new(dialogs::path_completions)),
                )
                .filter(|s| !s.trim().is_empty())
                {
                    self.start_git(app, dir, "Проверка Git", move |git| {
                        let version = Git { executable: &path, ..git }.version()?;
                        Ok(Outcome::Executable(path, version))
                    });
                }
            }
            CM_GIT_INIT => {
                if let Some(branch) =
                    input_box(app, "Git — новый репозиторий", "~И~мя начальной ветки", "main", 200, "~С~оздать").filter(|s| !s.trim().is_empty())
                {
                    self.git.panel(app);
                    self.start_git(app, dir, "Создание репозитория", move |git| {
                        Ok(status(git.init(&branch)?, "Репозиторий создан."))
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
                            self.start_git(app, parent, "Чтение веток сервера", move |git| {
                                let (default, branches) = git.remote_branches(&url)?;
                                Ok(Outcome::CloneBranches { dir: command_dir, destination, url, default, branches })
                            });
                        }
                    }
                }
            }
            CM_GIT_BRANCH => {
                let selected_dir = dir.clone();
                self.start_git(app, dir, "Чтение веток", move |git| Ok(Outcome::Branches(selected_dir, git.branches()?)));
            }
            // Команды, которые меняют файлы на диске, требуют сохранённых окон
            // (`git_worktree_ready`), иначе редактор потом перезапишет новую версию.
            CM_GIT_NEW_BRANCH => {
                if self.git_worktree_ready(app) {
                    if let Some(name) = input_box(app, "Git — новая ветка", "~И~мя ветки", "", 200, "~С~оздать").filter(|s| !s.trim().is_empty())
                    {
                        let result = Git { executable: &self.cfg.git, cwd: &dir }.switch_branch(Switch::Create(name.trim()));
                        self.git_worktree_done(app, result, "Новая ветка создана и открыта.");
                    }
                }
            }
            CM_GIT_PULL => {
                if self.git_worktree_ready(app) {
                    self.start_git(app, dir, "Получение изменений для pull", move |git| {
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
                    self.start_git(app, dir, "Слияние с upstream", |git| {
                        Ok(Outcome::Worktree(Box::new(git.merge_upstream()?), "Слияние с upstream.".into()))
                    })
                }
            }
            CM_GIT_REBASE_UPSTREAM => {
                if self.git_worktree_ready(app) {
                    self.start_git(app, dir, "Rebase на upstream", |git| {
                        Ok(Outcome::Worktree(Box::new(git.rebase_upstream()?), "Rebase на upstream.".into()))
                    })
                }
            }
            CM_GIT_CONTINUE => {
                if self.git_worktree_ready(app) {
                    self.start_git(app, dir, "Продолжение merge/rebase", |git| {
                        Ok(Outcome::Worktree(Box::new(git.operation_continue()?), "Операция продолжена.".into()))
                    })
                }
            }
            CM_GIT_ABORT => {
                if message_box(app, "Отменить незавершённый merge/rebase?", mf::CONFIRMATION | mf::YES_NO_CANCEL) != cm::YES {
                    return true;
                }
                if self.git_worktree_ready(app) {
                    self.start_git(app, dir, "Отмена merge/rebase", |git| {
                        Ok(Outcome::Worktree(Box::new(git.operation_abort()?), "Операция отменена.".into()))
                    })
                }
            }
            CM_GIT_HISTORY => {
                let selected_dir = dir.clone();
                self.start_git(app, dir, "Чтение истории", move |git| Ok(Outcome::History(selected_dir, git.history()?)));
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
                    self.say(app, "Git: сначала подготовьте файлы в индекс и разрешите конфликты.");
                    return true;
                }
                if Self::dirty_windows(app) {
                    self.say(app, "Git: есть несохранённые окна. В коммит попадёт текущее содержимое индекса.");
                }
                if let Some(message) = input_box(app, "Git — коммит из индекса", "~С~ообщение", "", 1024, "~К~оммит").filter(|s| !s.trim().is_empty())
                {
                    self.start_git(app, dir, "Коммит", move |git| {
                        let output = git.commit(&message)?;
                        Ok(status(git.snapshot()?, output.trim()))
                    });
                }
            }
            CM_GIT_IDENTITY_LOCAL | CM_GIT_IDENTITY_GLOBAL => {
                let local = command == CM_GIT_IDENTITY_LOCAL;
                let title = if local { "Git — автор в репозитории" } else { "Git — автор (глобально)" };
                if let Some(name) = input_box(app, title, "~И~мя автора", "", 250, "~Д~алее").filter(|s| !s.trim().is_empty()) {
                    if let Some(email) = input_box(app, title, "~E~mail автора", "", 250, "Со~х~ранить").filter(|s| !s.trim().is_empty())
                    {
                        self.start_git(app, dir, "Настройка автора", move |git| {
                            git.identity(local, &name, &email).map(Outcome::Message)
                        });
                    }
                }
            }
            CM_GIT_ORIGIN => {
                if let Some(url) = git_url(app, "Git — добавить origin") {
                    self.start_git(app, dir, "Настройка origin", move |git| git.add_origin(&url).map(Outcome::Message));
                }
            }
            CM_GIT_FETCH => {
                self.start_git(app, dir, "Fetch", |git| {
                    let message = git.fetch()?;
                    Ok(status(git.snapshot()?, &message))
                });
            }
            CM_GIT_PUSH => {
                if message_box(app, "Отправить текущую ветку в origin?", mf::CONFIRMATION | mf::YES_NO_CANCEL) == cm::YES {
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
