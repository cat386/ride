//! Cargo's workspace members and declared build targets.

use crate::i18n::tr;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{json, model};

#[derive(Debug)]
pub(crate) struct Target {
    pub name: String,
    pub kind: String,
    pub source: PathBuf,
    pub test: bool,
    executable: bool,
}

impl Target {
    pub fn selector(&self) -> String {
        if self.kind == "lib" {
            "lib".into()
        } else {
            format!("{}:{}", self.kind, self.name)
        }
    }

    pub fn args(&self) -> Vec<String> {
        let mut args = vec![format!("--{}", self.kind)];
        if self.kind != "lib" {
            args.push(self.name.clone());
        }
        args
    }

    pub fn runnable(&self) -> bool {
        matches!(self.kind.as_str(), "bin" | "example") && self.executable
    }
}

#[derive(Debug)]
pub(crate) struct Package {
    pub name: String,
    pub id: String,
    pub manifest: PathBuf,
    pub default_member: bool,
    default_run: String,
    pub targets: Vec<Target>,
}

#[derive(Debug)]
pub(crate) struct Workspace {
    pub root: PathBuf,
    pub packages: Vec<Package>,
}

fn path(s: &str) -> PathBuf {
    let path = model::normalize(Path::new(&model::cargo_path(s)));
    #[cfg(unix)]
    let path = path.canonicalize().unwrap_or(path);
    path
}

impl Workspace {
    pub fn load(dir: &Path, cargo: &str) -> Result<Self, String> {
        // Исключаем зависимости флагом --no-deps: редактору нужны только цели
        // workspace, а граф зависимостей мог бы заметно увеличить и замедлить запрос.
        let output =
            Command::new(cargo).current_dir(dir).args(["metadata", "--format-version", "1", "--no-deps"]).output().map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
        }
        let doc = json::parse(&String::from_utf8_lossy(&output.stdout))?;
        let members = doc.strings("workspace_members");
        let defaults = doc.strings("workspace_default_members");
        let packages = doc
            .get("packages")
            .ok_or(tr("Cargo metadata: нет списка пакетов", "Cargo metadata: missing package list"))?
            .as_arr()
            .iter()
            .filter_map(|p| {
                let id = p.str("id");
                if !members.contains(&id) {
                    return None;
                }
                let targets = p
                    .get("targets")?
                    .as_arr()
                    .iter()
                    .filter_map(|t| {
                        let kinds = t.strings("kind");
                        let kind = kinds.first()?.as_str();
                        let kind = match kind {
                            "bin" | "example" | "test" | "bench" => kind,
                            "lib" | "rlib" | "staticlib" | "cdylib" | "dylib" | "proc-macro" => "lib",
                            _ => return None,
                        };
                        Some(Target {
                            name: t.str("name"),
                            kind: kind.into(),
                            source: path(&t.str("src_path")),
                            test: t.bool("test", false),
                            executable: t.strings("crate_types").iter().any(|kind| kind == "bin"),
                        })
                    })
                    .collect();
                Some(Package {
                    name: p.str("name"),
                    manifest: path(&p.str("manifest_path")),
                    default_member: defaults.contains(&id),
                    id,
                    default_run: p.str("default_run"),
                    targets,
                })
            })
            .collect();
        Ok(Self { root: path(&doc.str("workspace_root")), packages })
    }

    pub fn owner(&self, file: &Path) -> Option<&Package> {
        let file = path(&file.to_string_lossy());
        self.packages.iter().find(|p| p.targets.iter().any(|t| t.source == file)).or_else(|| {
            self.packages
                .iter()
                .filter(|p| p.manifest.parent().is_some_and(|dir| file.starts_with(dir)))
                .max_by_key(|p| p.manifest.components().count())
        })
    }

    pub fn runnable(&self, package: &str, selector: &str, file: Option<&Path>) -> Option<(&Package, &Target)> {
        let owner = file.and_then(|f| self.owner(f));
        let source = file.map(|f| path(&f.to_string_lossy()));
        self.packages
            .iter()
            .filter(|p| package.is_empty() || p.name == package)
            .filter_map(|p| {
                let target = p
                    .targets
                    .iter()
                    .filter(|t| t.runnable())
                    .filter_map(|t| {
                        if !selector.is_empty() && t.selector() != selector {
                            return None;
                        }
                        let priority = if source.as_ref() == Some(&t.source) {
                            0
                        } else if t.kind == "bin" && t.name == p.default_run {
                            1
                        } else if t.kind == "bin" {
                            2
                        } else if !selector.is_empty() {
                            3
                        } else {
                            return None;
                        };
                        Some((priority, t))
                    })
                    .min_by_key(|(priority, _)| *priority)?;
                let package_priority = if owner.is_some_and(|owner| owner.name == p.name) {
                    0
                } else if p.default_member {
                    1
                } else {
                    2
                };
                Some(((package_priority, target.0), p, target.1))
            })
            .min_by_key(|(priority, _, _)| *priority)
            .map(|(_, p, t)| (p, t))
    }

    pub fn test_target(&self, file: &Path, selector: &str) -> Option<(&Package, &Target, Vec<String>)> {
        let file = path(&file.to_string_lossy());
        let package = self.owner(&file)?;
        if file.extension()?.to_str()? != "rs" {
            return None;
        }
        let testable = |t: &&Target| t.test || t.kind == "test";
        if let Some(target) = package.targets.iter().find(|t| t.source == file) {
            return testable(&target).then_some((package, target, Vec::new()));
        }
        let candidates = package.targets.iter().filter(testable).filter(|t| selector.is_empty() || t.selector() == selector);
        let (target, dir) = candidates
            .filter_map(|t| {
                let dir = t.source.parent()?;
                (file.starts_with(dir) && file != t.source).then_some((t, dir))
            })
            .max_by_key(|(t, dir)| (dir.components().count(), t.kind == "lib"))?;
        let rel = file.strip_prefix(dir).ok()?;
        let mut modules: Vec<_> = rel.parent()?.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        let stem = rel.file_stem()?.to_str()?;
        if stem != "mod" {
            modules.push(stem.into());
        }
        Some((package, target, modules))
    }
}
