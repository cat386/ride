//! Проект RIDE: каталог с `Cargo.toml` и состояние среды в
//! `.ride/project.yaml` (открытые файлы, параметры сборки, точки останова).

use std::{collections::BTreeMap, path::{Path, PathBuf}};

use crate::json::Json;

use super::{cargo_layout, cargo_package_name, is_crate_name, BuildOptions};

/// Каталог состояния среды внутри проекта.
pub const STATE_DIR: &str = ".ride";
/// Имя файла проекта в [`STATE_DIR`].
pub const PROJECT_FILE: &str = "project.yaml";
/// Значение поля `format` в файле проекта.
const FORMAT: &str = "ride-project";

/// Строки начала и конца свёрнутого блока.
pub type FoldAnchor = (String, String);

/// Проект RIDE.
#[derive(Clone, Debug)]
pub struct Project {
    /// Каталог проекта (там же `Cargo.toml`).
    pub dir: PathBuf,
    /// Имя проекта = имя пакета Cargo.
    pub name: String,
    /// Файлы, открытые в редакторе при прошлом сохранении (относительные пути).
    pub open_files: Vec<String>,
    /// Активный файл и позиция курсора с нумерацией с 1.
    pub cursor: Option<(String, usize, usize)>,
    /// Параметры сборки (профиль, features, платформа…).
    pub build: BuildOptions,
    /// Точки останова: (путь от каталога проекта через «/», строка с 1).
    pub breakpoints: Vec<(String, usize)>,
    pub(crate) folds: BTreeMap<String, Vec<FoldAnchor>>,
}

impl Project {
    /// Путь к файлу проекта в каталоге `dir`.
    pub fn file_in(dir: &Path) -> PathBuf {
        dir.join(STATE_DIR).join(PROJECT_FILE)
    }

    /// Путь к файлу проекта.
    pub fn file(&self) -> PathBuf {
        Self::file_in(&self.dir)
    }

    /// Это файл проекта RIDE (`…/.ride/project.yaml`)?
    pub fn is_project_file(p: &Path) -> bool {
        p.file_name().is_some_and(|n| n == PROJECT_FILE) && p.parent().and_then(|d| d.file_name()).is_some_and(|n| n == STATE_DIR)
    }

    /// Каталог проекта по пути, который указал пользователь: файл проекта,
    /// `Cargo.toml` (даже несуществующий) или сам каталог.
    pub fn dir_of(p: &Path) -> PathBuf {
        let cargo = p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("Cargo.toml"));
        if Self::is_project_file(p) {
            p.parent().and_then(Path::parent).map(Path::to_path_buf).unwrap_or_default()
        } else if cargo || p.is_file() {
            p.parent().map(Path::to_path_buf).unwrap_or_default()
        } else {
            p.to_path_buf()
        }
    }

    /// Путь относительно каталога проекта (для заголовков и сообщений).
    pub fn rel(&self, p: &Path) -> String {
        p.strip_prefix(&self.dir).unwrap_or(p).display().to_string().replace('\\', "/")
    }

    /// Состояние среды для записи в `.ride/project.yaml`.
    pub fn to_json(&self) -> Json {
        let mut j = Json::obj(vec![
            ("format", Json::s(FORMAT)),
            ("version", Json::i(1)),
            ("name", Json::s(&self.name)),
            ("open_files", Json::from_strings(&self.open_files)),
        ]);
        if let Json::Obj(v) = &mut j {
            if !self.build.is_default() {
                v.push(("build".into(), self.build.to_json()));
            }
            if !self.breakpoints.is_empty() {
                let list: Vec<String> = self.breakpoints.iter().map(|(f, l)| format!("{f}:{l}")).collect();
                v.push(("breakpoints".into(), Json::from_strings(&list)));
            }
            if !self.folds.is_empty() {
                let files = self.folds.iter().map(|(file, blocks)| {
                    let blocks = blocks.iter().map(|(start, end)| Json::obj(vec![("start", Json::s(start)), ("end", Json::s(end))])).collect();
                    Json::obj(vec![("file", Json::s(file)), ("blocks", Json::Arr(blocks))])
                }).collect();
                v.push(("folds".into(), Json::Arr(files)));
            }
            if let Some((file, line, col)) = &self.cursor {
                v.push((
                    "cursor".into(),
                    Json::obj(vec![("file", Json::s(file)), ("line", Json::i(*line as i64)), ("column", Json::i(*col as i64))]),
                ));
            }
        }
        j
    }

    /// Загрузить проект из файла `.ride/project.yaml`.
    pub fn load(path: &Path) -> Result<Self, String> {
        let s = std::fs::read_to_string(path).map_err(|e| format!("{}: {}", path.display(), e))?;
        let j = crate::yaml::parse(&s).map_err(|e| format!("{}: {}", path.display(), e))?;
        if j.str("format") != FORMAT {
            return Err(crate::ui_format!("{}: это не файл проекта RIDE", "{} is not a RIDE project file", path.display()));
        }
        let dir = Self::dir_of(&tvision::widgets::editor::absolute(path));
        let cursor = j.get("cursor").and_then(|cursor| {
            let file = cursor.str("file");
            let line = usize::try_from(cursor.int("line", 0)).ok().filter(|n| *n > 0)?;
            let col = usize::try_from(cursor.int("column", 0)).ok().filter(|n| *n > 0)?;
            if file.is_empty() {
                None
            } else {
                Some((file, line, col))
            }
        });
        Ok(Project {
            dir,
            name: j.str("name"),
            open_files: j.strings("open_files"),
            cursor,
            build: BuildOptions::from_json(j.get("build").unwrap_or(&Json::Null)),
            folds: j.arr("folds").iter().filter_map(|entry| {
                let file = entry.str("file");
                let blocks: Vec<_> = entry.arr("blocks").iter().filter_map(|block| {
                    Some((block.get("start")?.as_str()?.into(), block.get("end")?.as_str()?.into()))
                }).collect();
                (!file.is_empty() && !blocks.is_empty()).then_some((file, blocks))
            }).collect(),
            breakpoints: j
                .strings("breakpoints")
                .iter()
                .filter_map(|b| b.rsplit_once(':').and_then(|(f, l)| Some((f.to_string(), l.parse().ok().filter(|l| *l > 0)?))))
                .collect(),
        })
    }

    /// Сохранить файл проекта в YAML (каталог `.ride` создаётся с
    /// `.gitignore`, чтобы состояние среды не попадало в git).
    pub fn save(&self) -> Result<(), String> {
        let p = self.file();
        let state = self.dir.join(STATE_DIR);
        if !state.is_dir() {
            std::fs::create_dir_all(&state).map_err(|e| format!("{}: {}", state.display(), e))?;
            let ignore = state.join(".gitignore");
            std::fs::write(&ignore, "*\n").map_err(|e| format!("{}: {}", ignore.display(), e))?;
        }
        let text = crate::yaml::to_string(&self.to_json());
        crate::fileio::write_atomic(&p, &text).map_err(|e| format!("{}: {}", p.display(), e))
    }

    /// Открыть проект по пути (файл проекта, `Cargo.toml` или каталог):
    /// есть `.ride/project.yaml` — загрузить его, иначе взять каталог в
    /// проект ([`Project::adopt`]).
    pub fn open(p: &Path) -> Result<Self, String> {
        let dir = Self::dir_of(p);
        let file = Self::file_in(&dir);
        if file.is_file() {
            Self::load(&file)
        } else {
            Self::adopt(&dir)
        }
    }

    /// Каталог нового проекта `parent/name` (имя и отсутствие проекта проверены).
    fn new_dir(parent: &Path, name: &str) -> Result<PathBuf, String> {
        if !is_crate_name(name) {
            return Err(crate::ui_format!("«{}» не годится как имя пакета (латинские буквы, цифры, _ и -)", "“{}” is not a valid package name. Use ASCII letters, digits, _ and -.", name));
        }
        let dir = tvision::widgets::editor::absolute(&parent.join(name));
        if dir.join("Cargo.toml").exists() {
            return Err(crate::ui_format!("в каталоге {} уже есть проект Cargo", "{} already contains a Cargo project", dir.display()));
        }
        Ok(dir)
    }

    /// Создать проект — программу на Rust: каталог, `Cargo.toml` без
    /// зависимостей, `src/main.rs` и файл проекта.
    pub fn create(parent: &Path, name: &str) -> Result<Self, String> {
        let dir = Self::new_dir(parent, name)?;
        let src = dir.join("src");
        std::fs::create_dir_all(&src).map_err(|e| format!("{}: {}", src.display(), e))?;
        let write = |p: PathBuf, s: String| std::fs::write(&p, s).map_err(|e| format!("{}: {}", p.display(), e));
        write(dir.join("Cargo.toml"), format!("[package]\nname = \"{}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n", name))?;
        write(dir.join(".gitignore"), "/target\n".into())?;
        write(src.join("main.rs"), "fn main() {\n    println!(\"Hello, world!\");\n}\n".into())?;
        let p = Project {
            dir,
            name: name.into(),
            open_files: vec!["src/main.rs".into()],
            cursor: None,
            build: BuildOptions::default(),
            breakpoints: Vec::new(),
            folds: Default::default(),
        };
        p.save()?;
        Ok(p)
    }

    /// Взять в проект готовые исходники на Rust: каталог `dir` с `Cargo.toml`.
    /// В `dir/.ride` создаётся файл проекта (имя — из `[package] name`,
    /// иначе имя каталога); исходники не трогаются. Открыты будут
    /// `src/main.rs` или `src/lib.rs`.
    pub fn adopt(dir: &Path) -> Result<Self, String> {
        let dir = tvision::widgets::editor::absolute(dir);
        let cargo = dir.join("Cargo.toml");
        let text = std::fs::read_to_string(&cargo).map_err(|_| crate::ui_format!("Нет Cargo.toml в каталоге:\n{}", "No Cargo.toml found in:\n{}", dir.display()))?;
        let name = cargo_package_name(&text)
            .or_else(|| dir.file_name().map(|n| n.to_string_lossy().to_string()))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "project".into());
        // Открыть main.rs / lib.rs корневого пакета, а у workspace без
        // своего пакета — первого участника, где он есть.
        let layout = cargo_layout(&dir);
        let roots = std::iter::once(dir.clone()).chain(layout.members.iter().map(|m| m.dir.clone()));
        let open_files = roots
            .flat_map(|d| ["src/main.rs", "src/lib.rs"].map(|f| d.join(f)))
            .find(|f| f.is_file())
            .and_then(|f| f.strip_prefix(&dir).ok().map(|r| r.to_string_lossy().replace('\\', "/")))
            .map(|f| vec![f])
            .unwrap_or_default();
        let p = Project { dir, name, open_files, cursor: None, build: BuildOptions::default(), breakpoints: Vec::new(), folds: Default::default() };
        if p.file().exists() {
            return Err(crate::ui_format!("файл проекта {} уже есть", "project file {} already exists", p.file().display()));
        }
        p.save()?;
        Ok(p)
    }
}

/// Убрать из пути `.` и `..` без обращения к диску (каталога проекта
/// ещё нет, и ОС не раскрыла бы `..` через него).
pub fn normalize(p: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}
