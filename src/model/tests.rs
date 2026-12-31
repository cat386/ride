use super::cargo::wildcard;
use super::*;

/// Новый проект: Cargo.toml, main.rs и файл `.ride/project.yaml`;
/// открыть можно по файлу проекта, Cargo.toml или каталогу.
#[test]
fn rust_project() {
    tvision::locale::set_language(tvision::locale::Language::Ru);
    let base = std::env::temp_dir().join(format!("ride_proj_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let p = Project::create(&base, "plain").unwrap();
    let cargo = std::fs::read_to_string(p.dir.join("Cargo.toml")).unwrap();
    assert!(cargo.contains("name = \"plain\"") && !cargo.contains("tvision"), "{}", cargo);
    assert!(std::fs::read_to_string(p.dir.join("src/main.rs")).unwrap().contains("Hello, world!"));
    assert!(Project::is_project_file(&p.file()));
    let text = std::fs::read_to_string(p.file()).unwrap();
    assert!(text.starts_with("format: ride-project\nversion: "), "файл проекта — YAML:\n{}", text);
    for path in [p.file(), p.dir.join("Cargo.toml"), p.dir.clone()] {
        let q = Project::open(&path).unwrap();
        assert_eq!(q.dir, p.dir, "{}", path.display());
        assert_eq!((q.name.as_str(), q.open_files.clone()), ("plain", vec!["src/main.rs".to_string()]), "{}", path.display());
    }
    assert!(Project::create(&base, "plain").is_err(), "второй раз в тот же каталог");
    // Чужой YAML — не файл проекта.
    std::fs::write(p.file(), "format: other\n").unwrap();
    assert!(Project::load(&p.file()).unwrap_err().contains("не файл проекта RIDE"));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn build_options_args() {
    let d = BuildOptions::default();
    assert!(d.cargo_args().is_empty() && d.is_default());
    assert_eq!(d.profile_title(), "Debug");
    let o = BuildOptions {
        profile: "release".into(),
        features: "serde, gui  log".into(),
        all_features: false,
        no_default_features: true,
        target: "x86_64-unknown-linux-musl".into(),
        package: "app".into(),
        cargo_target: "bin:server".into(),
        extra: "--locked -j 4".into(),
        run_args: "--file \"мой файл.txt\" -v".into(),
        clippy: false,
        run_in_messages: false,
    };
    assert_eq!(
        o.cargo_args(),
        [
            "--release",
            "--target",
            "x86_64-unknown-linux-musl",
            "-p",
            "app",
            "--features",
            "serde,gui,log",
            "--no-default-features",
            "--locked",
            "-j",
            "4"
        ]
    );
    assert_eq!(o.profile_args(), ["--release", "--target", "x86_64-unknown-linux-musl", "-p", "app"]);
    assert_eq!(o.program_args(), ["--file", "мой файл.txt", "-v"]);
    assert_eq!(o.profile_title(), "Release");
    let c = BuildOptions { profile: "bench".into(), ..Default::default() };
    assert_eq!((c.cargo_args(), c.profile_title()), (vec!["--profile".to_string(), "bench".into()], "bench".to_string()));
    assert_eq!(BuildOptions::from_json(&o.to_json()), o);
    assert_eq!(split_args(r#"a 'b c' "d \"e\"" "" f"#), ["a", "b c", "d \"e\"", "", "f"]);
}

/// Параметры сборки сохраняются в файле проекта (раздел build — только если задан).
#[test]
fn build_options_saved() {
    let base = std::env::temp_dir().join(format!("ride_buildopts_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut p = Project::create(&base, "opts").unwrap();
    assert!(!std::fs::read_to_string(p.file()).unwrap().contains("build:"));
    p.build.profile = "release".into();
    p.build.run_args = "-x".into();
    p.save().unwrap();
    let text = std::fs::read_to_string(p.file()).unwrap();
    assert!(text.contains("build:\n  profile: release\n  run_args: '-x'\n"), "{}", text);
    assert_eq!(Project::load(&p.file()).unwrap().build, p.build);
    let _ = std::fs::remove_dir_all(&base);
}

/// Пути в Cargo.toml: без приставки `\\?\` и с прямыми косыми.
#[test]
fn cargo_paths() {
    assert_eq!(cargo_path(r"\\?\D:\a\tvision-rs"), "D:/a/tvision-rs");
    assert_eq!(cargo_path(r"\\?\UNC\srv\share\tv"), "//srv/share/tv");
    assert_eq!(cargo_path(r"D:\develop\tvision-rs"), "D:/develop/tvision-rs");
    assert_eq!(cargo_path("../tvision-rs"), "../tvision-rs");
}

/// Workspace: участники по списку и шаблонам, без exclude; имена — из их
/// Cargo.toml; свой пакет в корне — по [package].
#[test]
fn workspace_layout() {
    let base = std::env::temp_dir().join(format!("ride_ws_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mk = |rel: &str, name: &str| {
        let d = base.join(rel);
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::write(d.join("Cargo.toml"), format!("[package]\nname = \"{}\"\nversion = \"0.1.0\"\n", name)).unwrap();
        std::fs::write(d.join("src/lib.rs"), "").unwrap();
    };
    mk("crates/core", "my-core");
    mk("crates/ui", "my-ui");
    mk("crates/old", "my-old");
    mk("tools/gen", "gen");
    std::fs::create_dir_all(base.join("crates/not-a-crate")).unwrap();
    std::fs::write(
            base.join("Cargo.toml"),
            "[workspace]\nresolver = \"2\"\nmembers = [\"crates/*\", \"tools/gen\", \"tools/gen\", \"нет-такого\"]\nexclude = [\"crates/old\"]\n\n[workspace.dependencies]\nserde = { version = \"1\", features = [\"derive\"] }\n",
        )
        .unwrap();
    let l = cargo_layout(&base);
    assert!(!l.package);
    let names: Vec<&str> = l.members.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, vec!["my-core", "my-ui", "gen"]);
    assert_eq!(l.members[0].dir, normalize(&base.join("crates/core")));
    // Проект на Rust из workspace: открыт lib.rs первого участника.
    let p = Project::adopt(&base).unwrap();
    assert_eq!(p.open_files, vec!["crates/core/src/lib.rs".to_string()]);
    // Пакет с workspace в корне (members = ["."] и подкаталог).
    std::fs::write(base.join("Cargo.toml"), "[package]\nname = \"root\"\n\n[workspace]\nmembers = [\".\", \"tools/*\"]\n").unwrap();
    let l = cargo_layout(&base);
    assert!(l.package);
    assert_eq!(l.members.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), vec!["gen"]);
    assert!(wildcard("x-*", "x-gen") && wildcard("a?c", "abc") && !wildcard("x-*", "y-gen") && wildcard("*", "any"));
    // Ctrl+F9: участник открытого файла, если у него есть программа.
    std::fs::write(base.join("tools/gen/src/main.rs"), "fn main() {}").unwrap();
    std::fs::write(base.join("Cargo.toml"), "[workspace]\nmembers = [\"crates/*\", \"tools/*\"]\n").unwrap();
    let l = cargo_layout(&base);
    assert_eq!(l.run_package(Some(&base.join("tools/gen/src/main.rs"))).as_deref(), Some("gen"));
    assert_eq!(l.run_package(Some(&base.join("crates/core/src/lib.rs"))).as_deref(), Some("gen"), "у core нет программы — первая с программой");
    assert_eq!(l.run_package(None).as_deref(), Some("gen"));
    assert_eq!(CargoLayout::default().run_package(None), None);
    let with_root = CargoLayout { package: true, ..l };
    assert_eq!(with_root.run_package(Some(&base.join("crates/core/src/lib.rs"))), None, "корневой пакет — cargo сам");
    let _ = std::fs::remove_dir_all(&base);
}

/// Каталог с Cargo.toml берётся в проект на Rust; имя — из [package].
#[test]
fn adopt_cargo_dir() {
    tvision::locale::set_language(tvision::locale::Language::Ru);
    assert_eq!(cargo_package_name("[package]\nname = \"my-tool\" # имя\n[dependencies]\nname = \"x\"\n").as_deref(), Some("my-tool"));
    assert_eq!(cargo_package_name("[dependencies]\nname = \"x\"\n[package]\nversion = \"1\"\nname='q'\n").as_deref(), Some("q"));
    assert_eq!(cargo_package_name("[workspace]\nmembers = [\"a\"]\n"), None);
    assert_eq!(cargo_package_name("[package]\nname.workspace = true\n"), None);

    let base = std::env::temp_dir().join(format!("ride_adopt_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let dir = base.join("tool dir");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    assert!(Project::adopt(&dir).unwrap_err().starts_with(
        "Нет Cargo.toml в каталоге:
"
    ));
    // Несуществующий Cargo.toml — всё равно его каталог, а не сам путь.
    assert_eq!(Project::dir_of(&dir.join("Cargo.toml")), dir);
    assert_eq!(Project::dir_of(&dir.join("cargo.TOML")), dir);
    assert_eq!(Project::dir_of(&dir), dir);
    std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"my-tool\"\nversion = \"0.1.0\"\n").unwrap();
    std::fs::write(dir.join("src/lib.rs"), "pub fn f() {}\n").unwrap();
    let p = Project::adopt(&dir).unwrap();
    assert_eq!(p.name, "my-tool");
    assert_eq!(p.file(), dir.join(".ride").join("project.yaml"));
    assert_eq!(std::fs::read_to_string(dir.join(".ride/.gitignore")).unwrap(), "*\n", "состояние среды — вне git");
    assert_eq!(p.open_files, vec!["src/lib.rs".to_string()]);
    assert_eq!(std::fs::read_to_string(dir.join("src/lib.rs")).unwrap(), "pub fn f() {}\n", "исходники не тронуты");
    assert!(Project::adopt(&dir).is_err(), "файл проекта уже есть");
    // Workspace без [package] — имя каталога.
    let ws = base.join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    std::fs::write(ws.join("Cargo.toml"), "[workspace]\nmembers = []\n").unwrap();
    let p = Project::adopt(&ws).unwrap();
    assert_eq!((p.name.as_str(), p.open_files.len()), ("ws", 0));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn names() {
    assert!(is_ident("ok_button"));
    assert!(!is_ident("1x"));
    assert!(!is_ident("fn"));
}

#[test]
fn dependencies_are_listed_from_cargo_toml() {
    let toml = "[package]\nname = \"a\"\n\n[dependencies]\nserde = { version = \"1\", features = [\"derive\"] }\nanyhow = \"1.0\"\nlocal = { path = \"../local\" }\n\n[dev-dependencies]\ntempfile = \"3\"\n";
    let deps = cargo_dependencies(toml).unwrap();
    let shown: Vec<(&str, &str, bool)> = deps.iter().map(|d| (d.name.as_str(), d.detail.as_str(), d.dev)).collect();
    assert_eq!(
        shown,
        vec![("anyhow", "1.0", false), ("local", "path: ../local", false), ("serde", "1; features: derive", false), ("tempfile", "3", true)]
    );
    assert!(cargo_dependencies("[dependencies\n").is_err());
}

#[test]
fn breakpoints_are_saved_with_the_project() {
    let base = std::env::temp_dir().join(format!("ride_bp_model_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut p = Project::create(&base, "bp").unwrap();
    assert!(!std::fs::read_to_string(p.file()).unwrap().contains("breakpoints"), "пустой список не пишется");
    p.breakpoints = vec![("src/main.rs".into(), 2), ("src/a b.rs".into(), 10)];
    p.save().unwrap();
    let back = Project::load(&p.file()).unwrap();
    assert_eq!(back.breakpoints, p.breakpoints);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn cursor_is_saved_with_the_project_and_invalid_values_are_ignored() {
    let base = std::env::temp_dir().join(format!("ride_cursor_model_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut p = Project::create(&base, "cursor").unwrap();
    p.open_files = vec!["src/main.rs".into()];
    p.cursor = Some(("src/main.rs".into(), 4, 7));
    p.save().unwrap();

    let back = Project::load(&p.file()).unwrap();
    assert_eq!(back.cursor, Some(("src/main.rs".into(), 4, 7)));

    std::fs::write(p.file(), "format: ride-project\nversion: 1\nname: cursor\nopen_files: []\ncursor:\n  file: ''\n  line: 0\n  column: 0\n")
        .unwrap();
    let back = Project::load(&p.file()).unwrap();
    assert_eq!(back.cursor, None);

    let _ = std::fs::remove_dir_all(&base);
}
