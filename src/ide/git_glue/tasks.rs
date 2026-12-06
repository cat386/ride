#![allow(unused_imports)]

use super::imports::*;
use super::{status, Outcome, PullMode};

impl Ide {
    pub(in crate::ide::git_glue) fn git_dir(&self, app: &Program) -> git::Result<PathBuf> {
        if let Some(snapshot) = self.git.panel.as_ref().filter(|p| app.find::<Window>(p.window).is_some()).and_then(|p| p.snapshot.as_ref()) {
            return Ok(snapshot.root.clone());
        }
        self.base_dir().map(Ok).unwrap_or_else(|| std::env::current_dir().map_err(|e| e.to_string()))
    }

    pub(in crate::ide::git_glue) fn git_error(&mut self, app: &mut Program, error: String) {
        self.last_error = Some(error.clone());
        self.say(app, &format!("Git: {error}"));
        app.notify(ToastLevel::Error, "Git", error.lines().next().unwrap_or(""));
        if let Some(panel) = &self.git.panel {
            panel.error(app);
        }
    }

    /// Поток владеет своим каталогом и путём к Git. Состояние IDE
    /// меняется только из poll_git в основном потоке интерфейса.
    pub(in crate::ide::git_glue) fn start_git<F>(&mut self, app: &mut Program, dir: PathBuf, label: &str, task: F)
    where
        F: FnOnce(Git<'_>) -> git::Result<Outcome> + Send + 'static,
    {
        let executable = self.cfg.git.clone();
        match git::background(move || task(Git { executable: &executable, cwd: &dir })) {
            Ok(pending) => {
                self.git.pending = Some(pending);
                self.git.running_generation = self.git.generation;
                self.say(app, &format!("Git: {label}…"));
                if let Some(panel) = &self.git.panel {
                    panel.title(app, format!("Git — {label}…"));
                }
            }
            Err(e) => self.git_error(app, e.to_string()),
        }
    }

    pub(in crate::ide) fn poll_git(&mut self, app: &mut Program) {
        let Some(pending) = &self.git.pending else { return };
        let result = match pending.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("Фоновая задача Git прервана".into()),
        };
        self.git.pending = None;
        // Git мог поменять файлы на диске: открытые окна сверяются сразу.
        self.disk_checked = None;
        if self.git.running_generation != self.git.generation {
            self.say(app, "Git: фоновая операция закончилась для ранее открытого проекта.");
            return;
        }
        if let Some(panel) = &self.git.panel {
            panel.ready_title(app);
        }
        match result {
            Err(e) => self.git_error(app, e),
            Ok(Outcome::Status(snapshot, message)) => {
                if !message.is_empty() {
                    self.say(app, &message);
                }
                if let Some(panel) = &mut self.git.panel {
                    panel.set(app, *snapshot);
                }
                self.tree_dirty = true;
            }
            Ok(Outcome::Cloned(snapshot)) => self.git_open_clone(app, *snapshot),
            Ok(Outcome::CloneBranches { dir, destination, url, default, branches }) => {
                self.git_clone_options(app, dir, destination, url, default, branches);
            }
            Ok(Outcome::Branches(dir, branches)) => {
                self.git_choose_branch(app, dir, branches);
            }
            Ok(Outcome::History(dir, commits)) => {
                if commits.is_empty() {
                    self.say(app, "Git: в текущей ветке ещё нет коммитов.");
                } else if let Some(index) =
                    crate::dialogs::choose_indexed(app, "Git — история текущей ветки", commits.iter().map(|c| c.label.clone()).collect(), 0)
                {
                    let oid = commits[index].oid.clone();
                    self.start_git(app, dir, "Чтение коммита", move |git| {
                        let text = git.show_commit(&oid)?;
                        Ok(Outcome::Diff(format!("Git — {}", &oid[..12]), text))
                    });
                }
            }
            Ok(Outcome::Fetched(dir, branch, mode)) => {
                // После фонового fetch пользователь мог изменить документ
                // или сменить ветку снаружи IDE. Проверяем ещё раз перед merge.
                if self.git_worktree_ready(app) {
                    let git = Git { executable: &self.cfg.git, cwd: &dir };
                    match git.snapshot() {
                        Ok(snapshot) if snapshot.branch == branch => {
                            let result = match mode {
                                PullMode::FastForward => git.fast_forward(),
                                PullMode::Merge => git.merge_upstream(),
                            };
                            let ok = match &result {
                                Ok(_) => match mode {
                                    PullMode::FastForward => "Pull (fast-forward) выполнен.",
                                    PullMode::Merge => "Pull (merge) выполнен.",
                                },
                                Err(_) => "Операция не завершена — см. сообщения.",
                            };
                            self.git_worktree_done(app, result, ok);
                        }
                        Ok(_) => self.say(app, "Git: ветка сменилась во время fetch. Повторите pull."),
                        Err(error) => self.git_error(app, error),
                    }
                } else {
                    self.say(app, "Git: fetch завершён. Для обновления файлов повторите pull после сохранения.");
                }
            }
            Ok(Outcome::Diff(title, text)) => {
                git_ui::show_diff(app, &title, &text);
            }
            Ok(Outcome::Compare(title, old, new)) => {
                git_ui::show_compare(app, &title, &old, &new);
            }
            Ok(Outcome::HunkList(change, hunks, unstage)) => {
                if let Ok(dir) = self.git_dir(app) {
                    self.git_hunks_interactive(app, dir, change, hunks, unstage);
                }
            }
            Ok(Outcome::Executable(path, version)) => {
                self.cfg.git = path;
                if !self.headless {
                    self.cfg.save();
                }
                self.say(app, &format!("Git: {version}"));
            }
            Ok(Outcome::Message(text)) => {
                self.say(app, &text);
                app.notify(ToastLevel::Success, "Git", text.lines().next().unwrap_or(""));
            }
            Ok(Outcome::Worktree(update, message)) => {
                self.git_reload_files(app, &update);
                let window = self.git.panel(app);
                window.set(app, update.snapshot);
                if !message.is_empty() {
                    self.say(app, &message);
                    app.notify(ToastLevel::Success, "Git", message.lines().next().unwrap_or(""));
                }
                self.tree_dirty = true;
            }
        }
    }
}
