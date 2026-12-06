//! Сведения из `Cargo.toml`: пакеты рабочего пространства, зависимости,
//! имя пакета.

use std::path::{Path, PathBuf};

use crate::json::Json;

use super::normalize;

/// Путь для `Cargo.toml`: прямые косые черты; без приставки `\\?\` длинных
/// путей Windows (её даёт `canonicalize`, а cargo такой путь не понимает):
/// `\\?\D:\x` → `D:/x`, `\\?\UNC\srv\share` → `//srv/share`.
pub fn cargo_path(p: &str) -> String {
    let p = if let Some(rest) = p.strip_prefix(r"\\?\UNC\") { format!(r"\\{}", rest) } else { p.strip_prefix(r"\\?\").unwrap_or(p).to_string() };
    p.replace('\\', "/")
}

/// Пакет (крейт) Cargo: имя и каталог.
#[derive(Clone, Debug, PartialEq)]
pub struct CrateDir {
    /// Имя пакета (`[package] name`).
    pub name: String,
    /// Каталог пакета (с `Cargo.toml`).
    pub dir: PathBuf,
}

/// Состав каталога Cargo: есть ли свой пакет (`[package]`) и участники
/// workspace (`[workspace] members`, без `exclude`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CargoLayout {
    /// В корневом `Cargo.toml` есть `[package]`.
    pub package: bool,
    /// Участники workspace.
    pub members: Vec<CrateDir>,
}

impl CargoLayout {
    /// Каталог участника workspace, которому принадлежит `file`; иначе корень.
    pub fn member_dir_for_file(&self, workspace: &Path, file: &Path) -> PathBuf {
        let f = normalize(file);
        self.members
            .iter()
            .filter(|m| f.starts_with(&m.dir))
            .max_by_key(|m| m.dir.components().count())
            .map(|m| m.dir.clone())
            .unwrap_or_else(|| normalize(workspace))
    }

    /// Пакет для `cargo run -p` (Ctrl+F9) в workspace: участник, где лежит
    /// файл `file` (если у него есть программа — `src/main.rs` или
    /// `src/bin/`); иначе корневой пакет (`None` — cargo выберет сам); без
    /// своего пакета — первый участник с программой. Не workspace — `None`.
    pub fn run_package(&self, file: Option<&Path>) -> Option<String> {
        let has_bin = |d: &Path| d.join("src/main.rs").is_file() || d.join("src/bin").is_dir();
        let owner = file.and_then(|f| {
            let f = normalize(f);
            self.members.iter().filter(|m| f.starts_with(&m.dir)).max_by_key(|m| m.dir.components().count())
        });
        if let Some(m) = owner.filter(|m| has_bin(&m.dir)) {
            return Some(m.name.clone());
        }
        if self.package {
            return None;
        }
        self.members.iter().find(|m| has_bin(&m.dir)).map(|m| m.name.clone())
    }
}

/// Прочитать `dir/Cargo.toml`: свой пакет и участники workspace. Шаблоны
/// участников — `*` и `?` в любой части пути (`crates/*`, `tools/x-*`).
/// Нет файла или он не разбирается — пустой состав.
pub fn cargo_layout(dir: &Path) -> CargoLayout {
    let Ok(text) = std::fs::read_to_string(dir.join("Cargo.toml")) else { return CargoLayout::default() };
    let Ok(j) = crate::toml::parse(&text) else {
        // Не разобрали TOML — хотя бы свой пакет по строке «[package]».
        return CargoLayout { package: text.lines().any(|l| l.trim() == "[package]"), members: vec![] };
    };
    let package = matches!(j.get("package"), Some(Json::Obj(_)));
    let Some(ws) = j.get("workspace") else { return CargoLayout { package, members: vec![] } };
    let exclude: Vec<PathBuf> = ws.strings("exclude").iter().map(|e| normalize(&dir.join(e))).collect();
    let mut members: Vec<CrateDir> = Vec::new();
    for pat in ws.strings("members") {
        for d in expand_member(dir, &pat) {
            let d = normalize(&d);
            if d == normalize(dir) || exclude.contains(&d) || members.iter().any(|m| m.dir == d) {
                continue;
            }
            let Ok(t) = std::fs::read_to_string(d.join("Cargo.toml")) else { continue };
            let name = cargo_package_name(&t).unwrap_or_else(|| d.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
            members.push(CrateDir { name, dir: d });
        }
    }
    CargoLayout { package, members }
}

/// Каталоги участника по шаблону (части пути со `*` / `?` — по каталогам
/// диска, по алфавиту); без шаблона — сам путь.
fn expand_member(root: &Path, pat: &str) -> Vec<PathBuf> {
    let mut cur = vec![root.to_path_buf()];
    for part in pat.split(['/', '\\']).filter(|p| !p.is_empty() && *p != ".") {
        let mut next = Vec::new();
        for base in &cur {
            if part.contains(['*', '?']) {
                let mut found: Vec<PathBuf> =
                    std::fs::read_dir(base).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default();
                found.retain(|p| p.file_name().map(|n| wildcard(part, &n.to_string_lossy())).unwrap_or(false));
                found.sort();
                next.extend(found);
            } else {
                next.push(base.join(part));
            }
        }
        cur = next;
    }
    cur
}

/// Совпадение имени с шаблоном: `*` — любые символы, `?` — один.
pub(super) fn wildcard(pat: &str, name: &str) -> bool {
    let p: Vec<char> = pat.chars().collect();
    let n: Vec<char> = name.chars().collect();
    let (mut i, mut j, mut star, mut mark) = (0, 0, None, 0);
    while j < n.len() {
        if i < p.len() && (p[i] == '?' || p[i] == n[j]) {
            i += 1;
            j += 1;
        } else if i < p.len() && p[i] == '*' {
            star = Some(i);
            mark = j;
            i += 1;
        } else if let Some(s) = star {
            i = s + 1;
            mark += 1;
            j = mark;
        } else {
            return false;
        }
    }
    while i < p.len() && p[i] == '*' {
        i += 1;
    }
    i == p.len()
}

/// Зависимость из `Cargo.toml`: имя, что указано (версия, путь, git,
/// features) и раздел (`dev` — `[dev-dependencies]`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CargoDep {
    /// Имя зависимости (ключ в разделе).
    pub name: String,
    /// Что указано: версия, путь, git, features.
    pub detail: String,
    /// Из `[dev-dependencies]`.
    pub dev: bool,
}

/// Зависимости из `[dependencies]` и `[dev-dependencies]` (по алфавиту в
/// каждом разделе). Не разобрали TOML — `Err` с текстом ошибки.
pub fn cargo_dependencies(toml: &str) -> Result<Vec<CargoDep>, String> {
    let j = crate::toml::parse(toml)?;
    let mut out = Vec::new();
    for (section, dev) in [("dependencies", false), ("dev-dependencies", true)] {
        let Some(Json::Obj(deps)) = j.get(section) else { continue };
        let mut v: Vec<CargoDep> = deps
            .iter()
            .map(|(name, spec)| {
                let detail = match spec {
                    Json::Str(ver) => ver.clone(),
                    Json::Obj(_) => {
                        let mut parts = Vec::new();
                        for key in ["version", "path", "git", "branch", "tag"] {
                            let val = spec.str(key);
                            if !val.is_empty() {
                                parts.push(if key == "version" { val } else { format!("{key}: {val}") });
                            }
                        }
                        let feats = spec.strings("features");
                        if !feats.is_empty() {
                            parts.push(format!("features: {}", feats.join(", ")));
                        }
                        if spec.bool("optional", false) {
                            parts.push("optional".into());
                        }
                        parts.join("; ")
                    }
                    _ => String::new(),
                };
                CargoDep { name: name.clone(), detail, dev }
            })
            .collect();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        out.extend(v);
    }
    Ok(out)
}

/// Имя пакета из текста `Cargo.toml`: `name = "…"` в разделе `[package]`.
/// `None` — раздела нет (например, только `[workspace]`) или имя не строкой.
pub fn cargo_package_name(toml: &str) -> Option<String> {
    let mut in_package = false;
    for line in toml.lines() {
        let l = line.split('#').next().unwrap_or("").trim();
        if l.starts_with('[') {
            in_package = l == "[package]";
            continue;
        }
        if !in_package {
            continue;
        }
        let Some((k, v)) = l.split_once('=') else { continue };
        if k.trim() == "name" {
            let v = v.trim();
            let q = v.chars().next().filter(|c| *c == '"' || *c == '\'')?;
            return v[1..].split(q).next().map(|s| s.to_string()).filter(|s| !s.is_empty());
        }
    }
    None
}
