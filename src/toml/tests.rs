use super::*;

#[test]
fn parses_toml_features() {
    let t = r#"
# комментарий
title = 'буквально \n'   # после значения
"кл юч".x = 0x1F
num = [ 1_000, -2, +3, 0o17, 0b101 ]
fl = [1.5, -0.0, 1e3, 2.5E-1, inf, -inf]
s = """
первая\
    вторая
третья ""кавычки"" """
lit = '''
C:\путь'''
inl = { a = 1, b.c = "x", d = [], e = {} }
arr = [
  "a", # комментарий
  "b",
]

[t.u]
v = true

[[aot]]
x = 1
[aot.sub]
y = 2
[[aot]]
x = 2
[aot.sub]
y = 3
"#;
    let j = parse(t).unwrap();
    assert_eq!(j.str("title"), "буквально \\n");
    assert_eq!(j.get("кл юч").unwrap().int("x", 0), 31);
    let nums: Vec<i64> = j.arr("num").iter().map(|v| v.as_i64().unwrap()).collect();
    assert_eq!(nums, vec![1000, -2, 3, 15, 5]);
    assert_eq!(j.arr("fl")[2], Json::Num(1000.0));
    assert_eq!(j.arr("fl")[3], Json::Num(0.25));
    assert_eq!(j.str("s"), "перваявторая\nтретья \"\"кавычки\"\" ");
    assert_eq!(j.str("lit"), "C:\\путь");
    let inl = j.get("inl").unwrap();
    assert_eq!((inl.int("a", 0), inl.get("b").unwrap().str("c")), (1, "x".to_string()));
    assert_eq!(j.strings("arr"), vec!["a", "b"]);
    assert!(j.get("t").unwrap().get("u").unwrap().bool("v", false));
    let aot = j.arr("aot");
    assert_eq!(aot.len(), 2);
    assert_eq!(aot[1].get("sub").unwrap().int("y", 0), 3);
}

#[test]
fn reports_errors_with_line() {
    tvision::locale::set_language(tvision::locale::Language::Ru);
    for (src, what) in [
        ("a = 1\na = 2\n", "строка 2"),
        ("[t]\n[t]\n", "дважды"),
        ("a = \"не закрыта\n", "не закрыта"),
        ("a = 1 2\n", "лишнее"),
        ("a = 07\n", "неверное число"),
        ("d = 1979-05-27\n", "даты"),
        ("a = [1 2]\n", "«,» или «]»"),
        ("= 1\n", "ключ"),
    ] {
        let e = parse(src).unwrap_err();
        assert!(e.contains(what), "{:?}: {}", src, e);
    }
}
