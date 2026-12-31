use super::*;

#[test]
fn problems_sorted_and_filtered() {
        tvision::locale::set_language(tvision::locale::Language::Ru);
    let mut w = ProblemsWindow::new(Rect::new(0, 0, 80, 10));
    assert!(w.lines()[0].contains("нет"));
    let p =
        |kind, f: &str, line, src| Problem { kind, path: PathBuf::from(f), shown: f.into(), line, col: 1, text: format!("t{}", line), source: src };
    w.set_problems(vec![
        p(MsgKind::Warning, "src/a.rs", 3, "cargo"),
        p(MsgKind::Error, "src/b.rs", 9, "LSP"),
        p(MsgKind::Error, "src/a.rs", 7, "cargo"),
    ]);
    let l = w.lines();
    assert_eq!(l.len(), 3);
    assert!(l[0].starts_with("■ src/a.rs:7:1") && l[0].ends_with("[cargo]"), "{:?}", l);
    assert!(l[1].starts_with("■ src/b.rs:9:1") && l[1].ends_with("[LSP]"));
    assert!(l[2].starts_with("▲ src/a.rs:3:1"));
    assert_eq!(w.counts(), (2, 1));
    assert!(w.win.title.contains("■ 2") && w.win.title.contains("▲ 1"));
    // Только предупреждения.
    w.set_filter(PF_WARNINGS);
    assert_eq!(w.lines().len(), 1);
    assert_eq!(w.current().unwrap().line, 3);
    // Только ошибки.
    w.set_filter(PF_ERRORS);
    assert_eq!(w.lines().len(), 2);
    assert_eq!(w.current().unwrap().kind, MsgKind::Error);
}

#[test]
fn cargo_lines() {
    let e = parse_cargo_line("src/main.rs:12:5: error[E0425]: cannot find value `x`");
    assert_eq!(e.kind, MsgKind::Error);
    assert_eq!(e.loc, Some(("src/main.rs".into(), 12, 5)));
    let e = parse_cargo_line("C:\\work\\app\\src\\ui.rs:3:1: warning: unused import");
    assert_eq!(e.kind, MsgKind::Warning);
    assert_eq!(e.loc.unwrap().0, "C:\\work\\app\\src\\ui.rs");
    let e = parse_cargo_line("error: could not compile `app` (bin \"app\") due to 1 previous error");
    assert_eq!(e.kind, MsgKind::Error);
    assert!(e.loc.is_none());
    let e = parse_cargo_line("   Compiling app v0.1.0 (/x)");
    assert_eq!(e.kind, MsgKind::Info);
}

#[test]
fn owned_cargo_lines_preserve_buffer_text_and_locations() {
    let original = String::from("   WARNING: café  \r\n");
    let ptr = original.as_ptr();
    let entry = parse_owned_cargo_line(original);
    assert_eq!(entry.text.as_ptr(), ptr);
    assert_eq!(entry.text, "   WARNING: café");
    assert_eq!((entry.kind, entry.loc), (MsgKind::Warning, None));

    let entry = parse_owned_cargo_line(r"--> C:\проект\src\файл.rs:12:34: warning: заметка".into());
    assert_eq!(entry.kind, MsgKind::Warning);
    assert_eq!(entry.loc, Some((r"C:\проект\src\файл.rs".into(), 12, 34)));
    let entry = parse_owned_cargo_line("src/main.rs:99999999999999999999999999999999:7: help: пример".into());
    assert_eq!(entry.kind, MsgKind::Note);
    assert_eq!(entry.loc, Some(("src/main.rs".into(), 1, 7)));
    assert_eq!(parse_owned_cargo_line("status:12:bad: an ordinary line".into()).loc, None);
}

#[test]
fn test_failures_and_results_are_parsed() {
    // Новый формат паники (Rust 1.73+): место в конце строки.
    let e = parse_cargo_line("thread 'parser::tests::adds' panicked at src/parser.rs:14:9:");
    assert_eq!((e.kind, e.loc), (MsgKind::Error, Some(("src/parser.rs".into(), 14, 9))));
    // Старый формат: сообщение в кавычках, затем место.
    let e = parse_cargo_line("thread 'main' panicked at 'boom, really', src/main.rs:3:5");
    assert_eq!(e.loc, Some(("src/main.rs".into(), 3, 5)));
    // Путь Windows с диском.
    let e = parse_cargo_line(r"thread 't' panicked at C:\w\src\a.rs:2:1:");
    assert_eq!(e.loc, Some((r"C:\w\src\a.rs".into(), 2, 1)));
    // Упавший тест — ошибка без места; успешный — обычная строка.
    assert_eq!(parse_cargo_line("test parser::tests::adds ... FAILED").kind, MsgKind::Error);
    assert_eq!(parse_cargo_line("test parser::tests::subs ... ok").kind, MsgKind::Info);

    let c = test_result_counts("test result: FAILED. 3 passed; 1 failed; 2 ignored; 0 measured; 0 filtered out; finished in 0.01s").unwrap();
    assert_eq!(c, TestCounts { passed: 3, failed: 1, ignored: 2, seen: true });
    let mut total = TestCounts::default();
    total.add(c);
    total.add(test_result_counts("test result: ok. 2 passed; 0 failed; 0 ignored").unwrap());
    assert_eq!((total.passed, total.failed, total.ignored), (5, 1, 2));
    assert!(test_result_counts("running 3 tests").is_none());
}

/// Меню дерева проекта: пункты по порядку, горячие буквы не повторяются.
#[test]
fn project_menu_items_and_unique_hotkeys() {
        tvision::locale::set_language(tvision::locale::Language::Ru);
    use tvision::widgets::menu::MenuItem;
    let menu = project_menu();
    let items: Vec<(&str, u16)> = menu
        .items
        .iter()
        .filter_map(|it| match it {
            MenuItem::Command { name, command, .. } => Some((name.as_str(), *command)),
            _ => None,
        })
        .collect();
    let titles: Vec<String> = items.iter().map(|(n, _)| n.replace('~', "").trim_end_matches("...").to_string()).collect();
    assert_eq!(titles, ["Новый файл", "Переименовать", "Удалить", "Найти в файлах", "Заменить в файлах"]);
    let commands: Vec<u16> = items.iter().map(|(_, c)| *c).collect();
    assert_eq!(commands, [CM_TREE_NEW, CM_TREE_RENAME, CM_TREE_DELETE, CM_FIND_FILES, CM_REPLACE_FILES]);
    let mut hot: Vec<String> = items.iter().map(|(n, _)| n.split('~').nth(1).unwrap().to_lowercase()).collect();
    hot.sort();
    hot.dedup();
    assert_eq!(hot.len(), items.len());
}
