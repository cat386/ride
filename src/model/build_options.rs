//! Параметры cargo для проверки, сборки, запуска и тестов проекта.

use crate::json::Json;

/// Параметры cargo для проверки, сборки, запуска и тестов проекта.
/// Хранятся в файле проекта (раздел `build`, только если что-то задано).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct BuildOptions {
    /// Профиль: пусто — dev (Debug), `release` — `--release`, другое имя — `--profile имя`.
    pub profile: String,
    /// Features через запятую или пробел (`--features`).
    pub features: String,
    /// Все features (`--all-features`).
    pub all_features: bool,
    /// Без features по умолчанию (`--no-default-features`).
    pub no_default_features: bool,
    /// Целевая платформа (`--target`), пусто — своя.
    pub target: String,
    /// Пакет workspace (`-p`), пусто — как выберет среда.
    pub package: String,
    /// Цель Cargo внутри пакета, например bin:server или lib.
    pub cargo_target: String,
    /// Дополнительные аргументы cargo (как в командной строке).
    pub extra: String,
    /// Аргументы программы при запуске (`cargo run … -- аргументы`).
    pub run_args: String,
    /// Проверка кода (Alt+F9) — `cargo clippy` вместо `cargo check`.
    pub clippy: bool,
    /// Запуск (Ctrl+F9) в фоне с выводом в окно сообщений, а не в терминале
    /// (для консольных программ без ввода с клавиатуры).
    pub run_in_messages: bool,
}

impl BuildOptions {
    /// Параметры не менялись: в `project.yaml` их можно не записывать.
    pub fn is_default(&self) -> bool {
        *self == BuildOptions::default()
    }

    /// Профиль для показа: Debug, Release или имя своего профиля.
    pub fn profile_title(&self) -> String {
        match self.profile.trim() {
            "" | "dev" | "debug" => "Debug".into(),
            "release" => "Release".into(),
            p => p.to_string(),
        }
    }

    /// Аргументы профиля, платформы и пакета (годятся и для `cargo clean`).
    pub fn profile_args(&self) -> Vec<String> {
        let mut v = Vec::new();
        match self.profile.trim() {
            "" | "dev" | "debug" => {}
            "release" => v.push("--release".into()),
            p => v.extend(["--profile".to_string(), p.to_string()]),
        }
        if !self.target.trim().is_empty() {
            v.extend(["--target".to_string(), self.target.trim().to_string()]);
        }
        if !self.package.trim().is_empty() {
            v.extend(["-p".to_string(), self.package.trim().to_string()]);
        }
        v
    }

    /// Все аргументы для `check` / `build` / `run` / `test`.
    pub fn cargo_args(&self) -> Vec<String> {
        let mut v = self.profile_args();
        let feats: Vec<&str> = self.features.split([',', ' ']).map(|f| f.trim()).filter(|f| !f.is_empty()).collect();
        if !feats.is_empty() {
            v.extend(["--features".to_string(), feats.join(",")]);
        }
        if self.all_features {
            v.push("--all-features".into());
        }
        if self.no_default_features {
            v.push("--no-default-features".into());
        }
        v.extend(split_args(&self.extra));
        v
    }

    /// Аргументы программы для `cargo run -- …`.
    pub fn program_args(&self) -> Vec<String> {
        split_args(&self.run_args)
    }

    /// Записать параметры для `project.yaml`: только отличающиеся от умолчаний.
    pub fn to_json(&self) -> Json {
        let mut v: Vec<(&str, Json)> = Vec::new();
        let mut s = |k: &'static str, x: &str| {
            if !x.trim().is_empty() {
                v.push((k, Json::s(x.trim())));
            }
        };
        s("profile", &self.profile);
        s("features", &self.features);
        s("target", &self.target);
        s("package", &self.package);
        s("cargo_target", &self.cargo_target);
        s("extra", &self.extra);
        s("run_args", &self.run_args);
        if self.all_features {
            v.push(("all_features", Json::Bool(true)));
        }
        if self.no_default_features {
            v.push(("no_default_features", Json::Bool(true)));
        }
        if self.clippy {
            v.push(("clippy", Json::Bool(true)));
        }
        if self.run_in_messages {
            v.push(("run_in_messages", Json::Bool(true)));
        }
        Json::obj(v)
    }

    /// Прочитать параметры из `project.yaml` (недостающее — по умолчанию).
    pub fn from_json(j: &Json) -> Self {
        BuildOptions {
            profile: j.str("profile"),
            features: j.str("features"),
            all_features: j.bool("all_features", false),
            no_default_features: j.bool("no_default_features", false),
            target: j.str("target"),
            package: j.str("package"),
            cargo_target: j.str("cargo_target"),
            extra: j.str("extra"),
            run_args: j.str("run_args"),
            clippy: j.bool("clippy", false),
            run_in_messages: j.bool("run_in_messages", false),
        }
    }
}

/// Разбить строку на аргументы как командная строка: пробелы разделяют,
/// `"…"` и `'…'` объединяют (кавычки убираются), `\"` внутри `"…"` — кавычка.
pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut has = false;
    let mut q: Option<char> = None;
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match q {
            Some('"') if c == '\\' && matches!(it.peek(), Some('"') | Some('\\')) => cur.push(it.next().unwrap()),
            Some(x) if c == x => q = None,
            Some(_) => cur.push(c),
            None if c == '"' || c == '\'' => {
                q = Some(c);
                has = true;
            }
            None if c.is_whitespace() => {
                if has || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            None => cur.push(c),
        }
    }
    if has || !cur.is_empty() {
        out.push(cur);
    }
    out
}
