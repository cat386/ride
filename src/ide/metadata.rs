//! Кэш модели Cargo. Процесс Cargo и разбор ответа работают в фоне.

use crate::i18n::tr;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant, SystemTime};

use super::{Ide, Program};
use crate::cargo_metadata::Workspace;

type ManifestStamp = (PathBuf, Option<(SystemTime, u64)>);

#[derive(Default)]
pub(super) struct Metadata {
    key: Option<(PathBuf, String)>,
    checked: Option<Instant>,
    requested: Option<Instant>,
    watched: Vec<ManifestStamp>,
    pending: Option<Receiver<Result<Workspace, String>>>,
    pub workspace: Option<Workspace>,
    pub error: Option<String>,
    pub command: Option<(u16, Option<tvision::ViewId>)>,
}

fn stamp(path: PathBuf) -> ManifestStamp {
    // Время изменения недостаточно для редакторов с перезаписью на месте:
    // быстрая сохранённая копия может сохранить время или изменить только размер.
    let value = std::fs::metadata(&path).ok().and_then(|m| Some((m.modified().ok()?, m.len())));
    (path, value)
}

impl Metadata {
    fn poll(&mut self, key: Option<(PathBuf, String)>, force: bool) {
        if self.key != key {
            *self = Self { key, ..Self::default() };
        }
        let Some((dir, cargo)) = self.key.as_ref() else { return };
        if let Some(rx) = &self.pending {
            let result = match rx.try_recv() {
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => Err(tr("фоновая задача завершилась без ответа", "background task finished without a response").into()),
                Ok(result) => result,
            };
            self.pending = None;
            if self.watched.iter().any(|old| &stamp(old.0.clone()) != old) {
                self.checked = None;
            } else {
                match result {
                    Ok(workspace) => {
                        let mut paths = vec![dir.join("Cargo.toml"), workspace.root.join("Cargo.toml")];
                        paths.extend(workspace.packages.iter().map(|p| p.manifest.clone()));
                        paths.sort();
                        paths.dedup();
                        self.watched = paths.into_iter().map(stamp).collect();
                        self.workspace = Some(workspace);
                        self.error = None;
                    }
                    Err(error) => {
                        self.workspace = None;
                        self.error = Some(error);
                    }
                }
            }
        }
        let now = Instant::now();
        let elapsed = self.checked.map(|last| now.duration_since(last));
        if !force && elapsed.is_some_and(|age| age < Duration::from_millis(500)) {
            return;
        }
        let initial = self.checked.is_none();
        let retry = self.error.is_some() && self.requested.is_some_and(|last| now.duration_since(last) >= Duration::from_secs(5));
        let mut watched: Vec<_> = self.watched.iter().map(|old| stamp(old.0.clone())).collect();
        if watched.is_empty() {
            watched.extend(dir.ancestors().map(|dir| dir.join("Cargo.toml")).filter(|path| path.is_file()).map(stamp));
            if watched.is_empty() {
                watched.push(stamp(dir.join("Cargo.toml")));
            }
        }
        self.checked = Some(now);
        if initial || retry || watched != self.watched {
            self.requested = Some(now);
            self.watched = watched;
            self.workspace = None;
            let (dir, cargo) = (dir.clone(), cargo.clone());
            let (tx, rx) = mpsc::channel();
            let language = tvision::locale::language();
            match std::thread::Builder::new().spawn(move || {
                tvision::locale::set_language(language);
                let _ = tx.send(Workspace::load(&dir, &cargo));
            }) {
                Ok(_) => self.pending = Some(rx),
                Err(e) => {
                    self.error = Some(e.to_string());
                }
            }
        }
    }
}

impl Ide {
    pub(super) fn poll_metadata(&mut self, app: &mut Program) {
        let key = self.base_dir().map(|dir| (dir, self.cfg.cargo.clone()));
        self.metadata.poll(key, false);
        if self.metadata.pending.is_none() && self.metadata.command.is_some() {
            if let Some(error) = &self.metadata.error {
                app.notify(tvision::ToastLevel::Error, "Cargo metadata", error);
            }
        }
        if self.metadata.pending.is_none() {
            if let Some((command, editor)) = self.metadata.command.take() {
                if self.metadata.workspace.is_some() && editor.is_none_or(|id| Self::current_window(app) == Some(id)) {
                    self.command_build(app, command);
                }
            }
        }
    }

    pub(super) fn defer_until_metadata(&mut self, app: &mut Program, command: u16) -> bool {
        if self.require_metadata(app).is_some() {
            self.metadata.command = None;
            return false;
        }
        if self.metadata.pending.is_some() {
            let editor = matches!(command, super::CM_TEST_HERE | super::CM_RUN | super::CM_DEBUG).then(|| Self::current_window(app)).flatten();
            self.metadata.command = Some((command, editor));
        }
        true
    }

    pub(super) fn require_metadata(&mut self, app: &mut Program) -> Option<&Workspace> {
        let key = self.base_dir().map(|dir| (dir, self.cfg.cargo.clone()));
        self.metadata.poll(key, true);
        if self.metadata.workspace.is_none() {
            let detail = self.metadata.error.as_deref().unwrap_or(tr("Сведения о проекте обновляются…", "Refreshing project information…"));
            app.notify(tvision::ToastLevel::Info, "Cargo metadata", detail);
        }
        self.metadata.workspace.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::Path};

    struct Fixture(PathBuf);

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn wait_for(metadata: &mut Metadata, key: &(PathBuf, String), predicate: impl Fn(&Workspace) -> bool) {
        let start = Instant::now();
        loop {
            assert!(start.elapsed() < Duration::from_secs(15), "metadata: {:?}", metadata.error);
            metadata.poll(Some(key.clone()), false);
            assert!(metadata.error.is_none(), "metadata: {:?}", metadata.error);
            if metadata.workspace.as_ref().is_some_and(&predicate) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn write(dir: &Path, path: &str, data: &str) {
        let path = dir.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    }

    #[test]
    fn cargo_metadata_tracks_workspace_and_refreshes_member_target() {
        let fixture = Fixture(std::env::temp_dir().join(format!("ride-metadata-{}", std::process::id())));
        let dir = &fixture.0;
        write(
            dir,
            "Cargo.toml",
            "[workspace]\nmembers = ['crates/*']\nexclude = ['crates/excluded']\ndefault-members = ['crates/second']\nresolver = '2'\n",
        );
        let first = "[package]\nname = 'first'\nversion = '0.1.0'\nedition = '2021'\n[[bin]]\nname = 'console'\npath = 'code/start.rs'\n[[test]]\nname = 'smoke'\npath = 'checks/entry.rs'\n";
        write(dir, "crates/first/Cargo.toml", first);
        write(dir, "crates/first/code/start.rs", "fn main() {}");
        write(dir, "crates/first/checks/entry.rs", "#[test]\nfn smoke_test() {}");
        for name in ["second", "excluded"] {
            write(dir, &format!("crates/{name}/Cargo.toml"), &format!("[package]\nname = '{name}'\nversion = '0.1.0'"));
            write(dir, &format!("crates/{name}/src/main.rs"), "fn main() {}");
        }

        let key = (dir.clone(), env!("CARGO").to_string());
        let mut metadata = Metadata::default();
        metadata.poll(Some(key.clone()), false);
        assert!(metadata.pending.is_some() && metadata.workspace.is_none());
        wait_for(&mut metadata, &key, |_| true);

        let workspace = metadata.workspace.as_ref().unwrap();
        assert_eq!(workspace.packages.len(), 2);
        let (package, _) = workspace.runnable("", "", None).unwrap();
        assert_eq!(package.name, "second");
        let (package, target) = workspace.runnable("", "", Some(&dir.join("crates/first/code/start.rs"))).unwrap();
        assert_eq!(package.name, "first");
        assert_eq!(target.args(), ["--bin", "console"]);

        #[cfg(unix)]
        {
            // На macOS временный каталог сам может быть доступен через symlink.
            let alias = dir.join("workspace-alias");
            std::os::unix::fs::symlink(dir.join("crates"), &alias).unwrap();
            let source = alias.join("first/code/start.rs");
            let (package, target) =
                workspace.runnable("", "", Some(&source)).unwrap();
            assert_eq!(package.name, "first");
            assert_eq!(target.args(), ["--bin", "console"]);
            let test = alias.join("first/checks/entry.rs");
            assert_eq!(workspace.test_target(&test, "").unwrap().0.name, "first");
        }

        let (package, target, modules) = workspace.test_target(&dir.join("crates/first/checks/entry.rs"), "").unwrap();
        assert_eq!(package.name, "first");
        assert_eq!(target.args(), ["--test", "smoke"]);
        let test = crate::testpick::test_in_target(target.args(), modules, "#[test]\nfn smoke_test() {}", 1);
        assert_eq!(test.args, ["--test", "smoke", "smoke_test", "--", "--exact"]);

        write(dir, "crates/first/Cargo.toml", &first.replace("console", "renamed-console"));
        wait_for(&mut metadata, &key, |w| w.runnable("first", "bin:renamed-console", None).is_some());
        assert!(metadata.workspace.as_ref().unwrap().runnable("first", "bin:console", None).is_none());
        metadata.poll(None, false);
        assert!(metadata.workspace.is_none());
    }
}
