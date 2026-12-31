use super::*;

/// Сервер для Cargo.toml: по умолчанию crates-lsp; своё значение и
/// «выключен» — остаются.
#[test]
fn toml_server_setting_loads() {
    let load = |v: Option<&str>| {
        let mut pairs = vec![("theme", Json::Num(1.0))];
        if let Some(v) = v {
            pairs.push(("toml_lsp_command", Json::s(v)));
        }
        Config::from_json(&Json::obj(pairs)).toml_lsp_command
    };
    assert_eq!(load(None), "crates-lsp");
    assert_eq!(load(Some("/opt/bin/crates-lsp")), "/opt/bin/crates-lsp", "своё — как есть");
    assert_eq!(load(Some("")), "", "выключен");
}

/// Параметры среды: что показал диалог, то и прочиталось (в том числе
/// сервер Cargo.toml; пустое поле — выключен).
#[test]
fn options_dialog_round_trip() {
    for toml in [TOML_LSP_DEFAULT, "/opt/bin/crates-lsp", ""] {
        let cfg = Config {
            toml_lsp_command: toml.into(),
            lsp_command: "ra".into(),
            hl_col: false,
            auto_close: false,
            auto_complete: false,
            tab_to_spaces: false,
            wrap_lines: false,
            tab_width: 13,
            theme: 1,
            ..Config::default()
        };
        let d = options_dialog(&cfg);
        let mut back = Config::default();
        read_options(&mut back, &d.get_data());
        assert_eq!(back, cfg);
    }
}

#[test]
fn tab_settings_round_trip_json_and_default_for_invalid_width() {
    let cfg = Config { tab_to_spaces: false, tab_width: 16, ..Config::default() };
    let saved = json::parse(&cfg.to_json().to_pretty()).unwrap();
    assert_eq!(Config::from_json(&saved), cfg);
    for raw in ["{}", r#"{"tab_width":0}"#, r#"{"tab_width":17}"#, r#"{"tab_width":3.5}"#, r#"{"tab_width":"8"}"#] {
        let legacy = Config::from_json(&json::parse(raw).unwrap());
        assert!(legacy.tab_to_spaces);
        assert_eq!(legacy.tab_width, DEFAULT_TAB_WIDTH);
    }
}

#[test]
fn wrap_setting_survives_saving_and_loading_a_config_file() {
    let dir = std::env::temp_dir().join(format!("ride_wrap_config_{}", std::process::id()));
    let path = dir.join("ride.json");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(&path, "{}").unwrap();
    assert!(Config::load_from(&path).wrap_lines);
    for wrap_lines in [false, true] {
        Config { wrap_lines, ..Config::default() }.save_to(&path);
        assert_eq!(Config::load_from(&path).wrap_lines, wrap_lines);
    }
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

/// «Новый проект»: тип читается первым; программе на Rust tvision-rs
/// не нужен. Импорт (без вопроса о типе) — всегда tvision-rs.
#[test]
fn build_options_dialog_roundtrip() {
    let o = BuildOptions {
        cargo_target: "bin:tool".into(),
        profile: "bench-fast".into(),
        features: "a, b".into(),
        all_features: false,
        no_default_features: true,
        target: "x86_64-unknown-linux-musl".into(),
        package: "app".into(),
        extra: "--locked".into(),
        run_args: "--x \"y z\"".into(),
        clippy: true,
        run_in_messages: true,
    };
    let d = build_options_dialog(&o, &["app".into(), "lib".into()], &["bin:tool".into()]);
    let r = read_build_options(&d.get_data()).unwrap();
    assert_eq!(r, BuildOptions { features: "a, b".into(), ..o.clone() });
    // Release и Debug — переключателем; пустое имя своего профиля — ошибка.
    let mut v = strs(&d.get_data());
    v[0] = Value::U32(1);
    assert_eq!(read_build_options(&Value::List(v.clone())).unwrap().profile, "release");
    v[0] = Value::U32(0);
    assert_eq!(read_build_options(&Value::List(v.clone())).unwrap().profile, "");
    v[0] = Value::U32(2);
    v[1] = Value::Str(String::new());
    assert!(read_build_options(&Value::List(v)).is_err());
}

#[test]
fn new_project_dialog_reads_name_and_parent() {
    let d = new_project_dialog(&Config::default(), "plain");
    let np = read_new_project(&d.get_data()).unwrap();
    assert_eq!(np.name, "plain");
    let mut v = strs(&d.get_data());
    v[0] = Value::Str("1bad".into());
    assert!(read_new_project(&Value::List(v)).is_err());
}

#[test]
fn quick_pick_ranks_name_matches_first() {
    let it = |text: &str, key: &str| PickItem::new(text, key);
    let main = it("src/main.rs", "main.rs");
    let domain = it("src/domain/model.rs", "model.rs");
    let ui = it("src/ui.rs", "ui.rs");
    // Начало имени — лучше вхождения в путь; буквы вразбивку — хуже всего.
    assert_eq!(score("ma", &main), Some(0));
    assert_eq!(score("ain", &main), Some(1));
    assert_eq!(score("domain", &domain), Some(2));
    assert_eq!(score("mdl", &domain), Some(3));
    assert_eq!(score("sdm", &domain), Some(4));
    assert_eq!(score("xyz", &ui), None);
    assert_eq!(score("", &ui), Some(0));
    assert_eq!(score("UI", &ui), Some(0), "регистр не важен");
}

#[test]
fn quick_pick_tries_the_other_keyboard_layout() {
    let items = vec![PickItem::new("src/main.rs", "main.rs"), PickItem::new("src/ui.rs", "ui.rs")];
    // «ьфшт» — «main», набранное в русской раскладке.
    let l = QuickList::new(items.clone(), "ьфшт");
    assert_eq!(l.shown(), &[0]);
    assert_eq!(l.selected(), Some(0));
    // Совпадение как есть важнее: раскладка пробуется, только если пусто.
    let l = QuickList::new(items, "ui");
    assert_eq!(l.shown(), &[1]);
    assert_eq!(quick::other_layout("ьфшт"), "main");
}

#[test]
fn path_completions_list_matching_entries() {
    let base = std::env::temp_dir().join(format!("ride_paths_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("Projects")).unwrap();
    std::fs::create_dir_all(base.join("photos")).unwrap();
    std::fs::write(base.join("plan.txt"), "").unwrap();
    std::fs::write(base.join("other.txt"), "").unwrap();
    let root = format!("{}/", base.display());
    // Каталоги — первыми, с разделителем; регистр не важен.
    assert_eq!(path_completions(&format!("{root}p")), vec![format!("{root}photos/"), format!("{root}Projects/"), format!("{root}plan.txt")]);
    assert_eq!(path_completions(&format!("{root}PL")), vec![format!("{root}plan.txt")]);
    // Без разделителя — это может быть команда из PATH: подсказок нет.
    assert!(path_completions("rust-analyzer").is_empty());
    assert!(path_completions(&format!("{root}nothing/x")).is_empty());
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn interface_language_is_loaded_from_disk_and_defaults_to_english() {
    use tvision::locale::Language;
    let dir = std::env::temp_dir().join(format!("ride_language_{}", std::process::id()));
    let path = dir.join("ride.json");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(&path, "{}").unwrap();
    assert_eq!(Config::load_from(&path).language, Language::En);
    for language in [Language::Ru, Language::En] {
        Config { language, ..Config::default() }.save_to(&path);
        let cfg = Config::load_from(&path);
        assert_eq!(cfg.language, language);
        let _restart = crate::ide::Ide::new(cfg, true);
        assert_eq!(tvision::locale::language(), language);
    }
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
