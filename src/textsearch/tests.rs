use super::*;

fn q(text: &str, case: bool, whole: bool) -> SearchOptions {
    SearchOptions { text: text.into(), case, whole, ..Default::default() }
}

#[test]
fn finds_with_and_without_case_and_whole_words() {
    let line = "let Value = value + values; // VALUE";
    assert_eq!(find_in_line(line, &q("value", false, false)).len(), 4);
    assert_eq!(find_in_line(line, &q("value", true, false)), vec![(12, 17), (20, 25)]);
    assert_eq!(find_in_line(line, &q("value", false, true)).len(), 3, "values — не целое слово");
    assert!(find_in_line(line, &q("", false, false)).is_empty());
    // Кириллица без учёта регистра: позиции — по исходной строке.
    let ru = "Ошибка: ОШИБКА и ошибка";
    let hits = find_in_line(ru, &q("ошибка", false, true));
    assert_eq!(hits.len(), 3);
    assert_eq!(&ru[hits[1].0..hits[1].1], "ОШИБКА");
}

#[test]
fn replaces_every_match_and_counts() {
    let o = SearchOptions { text: "old".into(), replace: "new_name".into(), whole: true, ..Default::default() };
    assert_eq!(replace_in_line("old(old_x, old)", &o), ("new_name(old_x, new_name)".to_string(), 2));
    let (text, n) = replace_in_text("a old\r\nold b\n", &o);
    assert_eq!((text.as_str(), n), ("a new_name\r\nnew_name b\n", 2));
}

#[test]
fn masks_select_files_by_name() {
    assert!(mask_matches("", "main.rs"));
    assert!(mask_matches("*.rs *.toml", "Cargo.toml"));
    assert!(mask_matches("*.RS", "lib.rs"), "регистр не важен");
    assert!(!mask_matches("*.rs", "README.md"));
    assert!(mask_matches("test_?.rs;*.md", "test_1.rs"));
    assert!(!mask_matches("test_?.rs", "test_10.rs"));
}
