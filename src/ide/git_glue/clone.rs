//! Клонирование репозитория: параметры, фоновый `git clone`, выбор ветки
//! и открытие клона как проекта.

use crate::i18n::tr;
use super::imports::*;
use super::Outcome;
impl Ide {
    /// Выбор ветки для клонирования: ветка по умолчанию на сервере или одна
    /// из найденных на сервере.
    pub(in crate::ide::git_glue) fn git_clone_options(
        &mut self,
        app: &mut Program,
        dir: PathBuf,
        destination: PathBuf,
        url: String,
        default: Option<String>,
        branches: Vec<String>,
    ) {
        let default = default.map_or_else(|| tr("Ветка по умолчанию на сервере", "Default branch on the remote").into(), |name| crate::ui_format!("Ветка по умолчанию — {name}", "Default branch — {name}"));
        let rows = std::iter::once(default).chain(branches.iter().cloned()).collect();
        let Some(index) = crate::dialogs::choose_indexed(app, tr("Клонирование — выберите ветку", "Clone — Select Branch"), rows, 0) else { return };
        let branch = index.checked_sub(1).map(|i| branches[i].clone());
        self.git_start_clone(app, dir, destination, url, branch);
    }

    /// Клонировать в фоне `url` в `destination` (ветку `branch` или по умолчанию).
    pub(in crate::ide::git_glue) fn git_start_clone(
        &mut self,
        app: &mut Program,
        dir: PathBuf,
        destination: PathBuf,
        url: String,
        branch: Option<String>,
    ) {
        self.start_git(app, dir, tr("Клонирование", "Cloning"), move |git| {
            Ok(Outcome::Cloned(Box::new(git.clone_into(&url, &destination, branch.as_deref())?)))
        });
    }

    /// Приоритет у сохранённого проекта. Если в корне только Cargo.toml,
    /// IDE создаёт свой файл проекта и открывает точку входа Cargo.
    pub(in crate::ide::git_glue) fn git_open_clone(&mut self, app: &mut Program, snapshot: Snapshot) {
        let path = &snapshot.root;
        self.say_localized(app, crate::ui_variants!("Репозиторий клонирован в {}", "Repository cloned to {}", path.display()));
        if find_project_file(path).is_some() || path.join("Cargo.toml").is_file() {
            self.open_project(app, path);
        } else {
            self.dismiss_start(app);
            let panel = self.git.panel(app);
            panel.set(app, snapshot);
            app.focus(panel.window);
            self.say_localized(app, crate::ui_variants!("Git: для этого каталога открыто окно репозитория.", "Git: the repository window for this directory is already open."));
        }
    }

    /// Окно «Выбрать ветку»: локальные и удалённые ветки, текущая — со «*».
    pub(in crate::ide::git_glue) fn git_choose_branch(&mut self, app: &mut Program, dir: PathBuf, branches: Vec<Branch>) {
        if branches.is_empty() {
            self.say_localized(app, crate::ui_variants!("Git: список веток пуст. Сделайте первый коммит или выполните fetch.", "Git: no branches found. Make an initial commit or fetch branches."));
            return;
        }
        let rows = branches
            .iter()
            .map(|branch| {
                let mark = if branch.current { "*" } else { " " };
                let suffix = if branch.remote { tr("  [удалённая]", "  [remote]") } else { "" };
                format!("{mark} {}{suffix}", branch.name)
            })
            .collect();
        let selected = branches.iter().position(|branch| branch.current).unwrap_or(0);
        let Some(index) = crate::dialogs::choose_indexed(app, tr("Git — выбрать ветку", "Git — Switch Branch"), rows, selected) else { return };
        let branch = &branches[index];
        if branch.current || !self.git_worktree_ready(app) {
            return;
        }
        let target = if branch.remote { Switch::Track(&branch.name) } else { Switch::Local(&branch.name) };
        let result = Git { executable: &self.cfg.git, cwd: &dir }.switch_branch(target);
        self.git_worktree_done(app, result, &crate::ui_format!("Открыта ветка {}.", "Checked out {}.", branch.name));
    }
}
