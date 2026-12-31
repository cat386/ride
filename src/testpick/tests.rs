use super::*;

const SRC: &str = r#"use std::fmt;

fn helper() -> u32 {
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds() {
        let s = "}{ not a brace";
        assert_eq!(helper(), 1);
    }

    #[test]
    #[should_panic]
    fn panics() {
        panic!("x");
    }

    fn not_a_test() {}

    mod nested {
        #[tokio::test(flavor = "current_thread")]
        async fn inner() {}
    }
}
"#;

fn at(rel: &str, line: usize) -> Option<TestTarget> {
    test_at(Path::new(rel), SRC, line)
}

fn args(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn test_function_under_cursor_runs_exactly() {
    tvision::locale::set_language(tvision::locale::Language::Ru);
    // Заголовок, тело и закрывающая скобка.
    for line in [11, 12, 13, 14] {
        let t = at("src/parser.rs", line).unwrap();
        assert_eq!(t.args, args(&["parser::tests::adds", "--", "--exact"]), "строка {line}");
        assert_eq!(t.label, "тест parser::tests::adds");
    }
    assert_eq!(at("src/parser.rs", 20).unwrap().args[0], "parser::tests::panics");
    // Атрибут с аргументами и вложенный модуль.
    assert_eq!(at("src/parser.rs", 26).unwrap().args[0], "parser::tests::nested::inner");
    // Строка открытия модуля — его тесты.
    assert_eq!(at("src/parser.rs", 24).unwrap().args[0], "parser::tests::nested::");
}

#[test]
fn outside_a_test_runs_the_module() {
    tvision::locale::set_language(tvision::locale::Language::Ru);
    // Обычная функция в модуле тестов и пустая строка модуля.
    assert_eq!(at("src/parser.rs", 22).unwrap().args, args(&["parser::tests::"]));
    assert_eq!(at("src/parser.rs", 9).unwrap().label, "тесты модуля parser::tests");
    // Вне модуля tests — модуль файла.
    assert_eq!(at("src/parser.rs", 3).unwrap().args, args(&["parser::"]));
    // Корень крейта — все тесты.
    assert_eq!(at("src/main.rs", 3).unwrap(), TestTarget { args: vec![], label: "все тесты".into() });
    assert_eq!(at("src/lib.rs", 13).unwrap().args, args(&["tests::adds", "--", "--exact"]));
}

#[test]
fn module_path_comes_from_the_file_path() {
    assert_eq!(at("src/net/http.rs", 13).unwrap().args[0], "net::http::tests::adds");
    assert_eq!(at("src/net/mod.rs", 13).unwrap().args[0], "net::tests::adds");
}

#[test]
fn integration_tests_binaries_and_examples_get_their_target() {
    assert_eq!(at("tests/api.rs", 13).unwrap().args, args(&["--test", "api", "tests::adds", "--", "--exact"]));
    assert_eq!(at("tests/api.rs", 3).unwrap().args, args(&["--test", "api"]));
    assert_eq!(at("tests/suite/main.rs", 13).unwrap().args[..3], args(&["--test", "suite", "tests::adds"])[..]);
    assert_eq!(at("src/bin/tool.rs", 13).unwrap().args[..3], args(&["--bin", "tool", "tests::adds"])[..]);
    assert_eq!(at("examples/demo.rs", 3).unwrap().args, args(&["--example", "demo"]));
    assert!(at("build.rs", 3).is_none());
    assert!(at("benches/b.rs", 3).is_none());
}

#[test]
fn strings_comments_and_cfg_test_do_not_confuse_braces() {
    let src = "/* { */\n#[cfg(test)]\nfn not_test() {\n    let c = '{';\n}\n// }\n#[test]\nfn real() {\n}\n";
    let t = test_at(Path::new("src/a.rs"), src, 3).unwrap();
    assert_eq!(t.args, args(&["a::"]), "#[cfg(test)] — не атрибут теста");
    let t = test_at(Path::new("src/a.rs"), src, 7).unwrap();
    assert_eq!(t.args, args(&["a::real", "--", "--exact"]));
}
