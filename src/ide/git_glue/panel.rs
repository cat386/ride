//! Действия панели Git над выбранным файлом: блоки diff, открытие в
//! редакторе, добавление в индекс и откат изменений.

use crate::i18n::tr;
use super::imports::*;
use super::{status, Outcome};
impl Ide {
    /// Прочитать блоки diff выбранного файла (рабочей копии или индекса) в фоне.
    pub(in crate::ide::git_glue) fn git_hunks_load(&mut self, app: &mut Program, dir: PathBuf, from_index: bool) {
        let Some(panel) = &self.git.panel else { return };
        let Some(change) = panel.selected(app).cloned() else {
            self.say_localized(app, crate::ui_variants!("Git: выберите файл в списке.", "Git: select a file from the list."));
            return;
        };
        if change.index == '?' && !from_index {
            self.say_localized(app, crate::ui_variants!("Git: для нового файла используйте «+ В индекс» целиком.", "Git: use + Stage to stage the whole untracked file."));
            return;
        }
        if change.unmerged {
            self.say_localized(app, crate::ui_variants!("Git: сначала разрешите конфликт.", "Git: resolve the conflict first."));
            return;
        }
        if from_index && matches!(change.index, '.' | '?') {
            self.say_localized(app, crate::ui_variants!("Git: в индексе нет подготовленных изменений для этого файла.", "Git: this file has no staged changes."));
            return;
        }
        if !from_index && change.worktree == '.' {
            let msg = if change.index != '.' && change.index != '?' {
                tr("Git: в рабочей копии нет новых правок (есть только индекс — «−Блоки»).", "Git: there are no new working-tree changes; use Hunks - for staged changes.")
            } else {
                tr("Git: нет неподготовленных правок. Для индекса — «−Блоки».", "Git: no unstaged changes; use Hunks - for staged changes.")
            };
            self.say(app, msg);
            return;
        }
        let label = if from_index { tr("Чтение блоков индекса", "Reading staged hunks") } else { tr("Чтение блоков diff", "Reading diff hunks") };
        self.start_git(app, dir, label, move |git| {
            let text = git.diff(&change, from_index)?;
            let hunks = crate::git::parse_patch_hunks(&text);
            if hunks.is_empty() {
                let msg = if from_index {
                    tr("Git: в индексе нет блоков для выборочного снятия.", "Git: there are no staged hunks to unstage.")
                } else {
                    tr("Git: в файле нет блоков для выборочной подготовки.", "Git: the file has no hunks to stage.")
                };
                return Ok(Outcome::Message(msg.into()));
            }
            Ok(Outcome::HunkList(change, hunks, from_index))
        });
    }

    /// Окно выбора блоков: просмотр и добавление в индекс (или удаление из него)
    /// по одному блоку, пока окно не закрыто; затем обновить панель.
    pub(in crate::ide::git_glue) fn git_hunks_interactive(
        &mut self,
        app: &mut Program,
        dir: PathBuf,
        change: Change,
        mut hunks: Vec<crate::git::Hunk>,
        unstage: bool,
    ) {
        let mut changed = false;
        loop {
            match git_ui::pick_hunk(app, &change.path, &hunks, unstage) {
                git_ui::HunkPick::Close => break,
                git_ui::HunkPick::View(i) => {
                    git_ui::show_diff(app, &crate::ui_format!("Блок {}", "Hunk {}", i + 1), &hunks[i].patch);
                }
                git_ui::HunkPick::Apply(i) => {
                    let patch = hunks[i].patch.clone();
                    let git = Git { executable: &self.cfg.git, cwd: &dir };
                    match git.apply_hunk(&patch, unstage) {
                        Ok(()) => {
                            hunks.remove(i);
                            changed = true;
                            let msg = if unstage {
                                crate::ui_format!("Git: блок {} снят с индекса.", "Git: unstaged hunk {}.", i + 1)
                            } else {
                                crate::ui_format!("Git: блок {} подготовлен в индекс.", "Git: staged hunk {}.", i + 1)
                            };
                            self.say(app, &msg);
                        }
                        Err(error) => {
                            let what = if unstage { tr("снять", "unstage") } else { tr("подготовить", "stage") };
                            self.git_error(app, crate::ui_format!("Git: не удалось {what} блок — {error}", "Git: couldn't {what} hunk — {error}"));
                            break;
                        }
                    }
                }
            }
        }
        if changed {
            if let Ok(snapshot) = (Git { executable: &self.cfg.git, cwd: &dir }).snapshot() {
                if let Some(panel) = &mut self.git.panel {
                    panel.set(app, snapshot);
                }
            }
        }
    }

    /// Открыть выбранный файл в редакторе; у конфликта — на первом маркере `<<<<<<<`.
    pub(in crate::ide::git_glue) fn git_open_selected(&mut self, app: &mut Program, dir: PathBuf) {
        let Some(panel) = &self.git.panel else { return };
        let Some(change) = panel.selected(app).cloned() else {
            self.say_localized(app, crate::ui_variants!("Git: выберите файл в списке.", "Git: select a file from the list."));
            return;
        };
        let root = panel.snapshot.as_ref().map(|s| s.root.clone()).unwrap_or(dir);
        let path = root.join(&change.path);
        if !path.is_file() {
            self.say_localized(app, crate::ui_variants!("Git: файл не найден — {}", "Git: file not found — {}", path.display()));
            return;
        }
        let at = if change.unmerged { git_ui::conflict_marker_line(&path).map(|line| (line, 1)) } else { None };
        self.open_file(app, &path, at);
        if change.unmerged && at.is_none() {
            self.say_localized(app, crate::ui_variants!("Git: маркеры конфликта не найдены — открыт весь файл.", "Git: no conflict markers found; opened the whole file."));
        }
    }

    /// Команда над выбранным файлом: diff, добавить в индекс, убрать из индекса
    /// или откатить.
    pub(in crate::ide::git_glue) fn git_selected_command(&mut self, app: &mut Program, dir: PathBuf, command: u16) {
        let Some(panel) = &self.git.panel else { return };
        let Some(change) = panel.selected(app).cloned() else { return };
        if command == CM_GIT_DIFF || command == CM_GIT_DIFF_STAGED {
            let staged = command == CM_GIT_DIFF_STAGED;
            self.start_git(app, dir, tr("Чтение изменений", "Reading changes"), move |git| {
                let path = change.path.display();
                let title =
                    if staged { crate::ui_format!("{path}: HEAD ↔ индекс", "{path}: HEAD ↔ index") } else { crate::ui_format!("{path}: индекс ↔ рабочая копия", "{path}: index ↔ working tree") };
                Ok(match git.versions(&change, staged)? {
                    Some((old, new)) => Outcome::Compare(title, old, new),
                    // Двоичный или очень большой файл — обычный git diff.
                    None => Outcome::Diff(title, git.diff(&change, staged)?),
                })
            });
        } else if command == CM_GIT_STAGE {
            if Self::dirty_windows(app) {
                self.say_localized(app, crate::ui_variants!("Git: индекс обновляется из файлов на диске. Несохранённые окна в индекс не попадут.", "Git: files are staged from disk. Unsaved editor changes are not staged."));
            }
            self.start_git(app, dir, tr("Подготовка файла", "Staging file"), move |git| {
                git.stage(&change.path)?;
                Ok(status(git.snapshot()?, tr("Файл подготовлен в индекс.", "File staged.")))
            });
        } else if command == CM_GIT_DISCARD {
            self.git_discard(app, dir, change);
        } else if !matches!(change.index, '.' | '?') {
            self.start_git(app, dir, tr("Снятие подготовки", "Unstaging file"), move |git| {
                git.unstage(&change.path, git.snapshot()?.initial)?;
                Ok(status(git.snapshot()?, tr("Файл снят с подготовки.", "File unstaged.")))
            });
        }
    }

    /// «Вернуть»: отменить правки файла в рабочем дереве (к состоянию
    /// индекса). Необратимо, поэтому — только после подтверждения.
    fn git_discard(&mut self, app: &mut Program, dir: PathBuf, change: Change) {
        let shown = change.path.display().to_string();
        let refusal = if change.unmerged {
            Some(tr("в файле конфликт — разрешите его или отмените merge/rebase.", "resolve the file conflict or abort the merge or rebase."))
        } else if change.index == '?' {
            Some(tr("новый файл ещё не отслеживается Git — удалите его сами, если он не нужен.", "Git does not track the file yet; delete it manually if you no longer need it."))
        } else if change.worktree == '.' {
            Some(tr("в рабочем дереве нет правок: все изменения файла уже в индексе.", "the working tree has no edits; all changes to this file are staged."))
        } else {
            None
        };
        if let Some(reason) = refusal {
            self.say(app, &format!("Git: {shown} — {reason}"));
            return;
        }
        let question = crate::ui_format!("Вернуть {shown} к состоянию индекса?\n\nПравки рабочего дерева будут потеряны безвозвратно.", "Restore {shown} to the staged version?\n\nWorking-tree edits will be permanently lost.");
        if dialogs::message_box_rect(app, Rect::new(0, 0, 60, 11), &question, mf::CONFIRMATION | mf::YES_BUTTON | mf::NO_BUTTON, true) != cm::YES {
            return;
        }
        self.start_git(app, dir, tr("Возврат файла", "Restoring file"), move |git| {
            git.discard(&change.path)?;
            Ok(status(git.snapshot()?, tr("Правки файла отменены.", "File edits discarded.")))
        });
    }
}
