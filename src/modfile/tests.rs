use super::*;

#[test]
fn adds_renames_and_removes_declarations() {
    let main = "//! Программа.\n\nmod ui;\npub mod forms;\n\nfn main() {}\n";
    assert_eq!(add_mod(main, "parser").unwrap(), "//! Программа.\n\nmod ui;\npub mod forms;\nmod parser;\n\nfn main() {}\n");
    assert!(add_mod(main, "ui").is_none(), "уже объявлен");
    // Без объявлений — после вступления, с пустой строкой перед кодом.
    assert_eq!(add_mod("#![allow(dead_code)]\nfn main() {}\n", "util").unwrap(), "#![allow(dead_code)]\nmod util;\n\nfn main() {}\n");
    assert_eq!(rename_mod(main, "forms", "views").unwrap(), "//! Программа.\n\nmod ui;\npub mod views;\n\nfn main() {}\n");
    assert!(rename_mod(main, "nope", "x").is_none());
    assert_eq!(remove_mod(main, "ui").unwrap(), "//! Программа.\n\npub mod forms;\n\nfn main() {}\n");
    // `mod tests {` — не объявление файла.
    assert!(remove_mod("mod tests {\n}\n", "tests").is_none());
}

#[test]
fn parent_module_follows_the_file_layout() {
    let base = std::env::temp_dir().join(format!("ride_modfile_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let src = base.join("src");
    std::fs::create_dir_all(src.join("net")).unwrap();
    std::fs::create_dir_all(src.join("bin")).unwrap();
    std::fs::create_dir_all(src.join("old")).unwrap();
    for f in ["main.rs", "net.rs", "old/mod.rs"] {
        std::fs::write(src.join(f), "").unwrap();
    }
    assert_eq!(parent_module(&src.join("parser.rs")), Some(src.join("main.rs")));
    assert_eq!(parent_module(&src.join("net").join("http.rs")), Some(src.join("net.rs")));
    assert_eq!(parent_module(&src.join("old").join("x.rs")), Some(src.join("old").join("mod.rs")));
    assert_eq!(parent_module(&src.join("old").join("mod.rs")), Some(src.join("main.rs")));
    assert_eq!(parent_module(&src.join("bin").join("tool.rs")), None);
    assert_eq!(parent_module(&src.join("main.rs")), None);
    // Есть lib.rs — модули объявляются в нём.
    std::fs::write(src.join("lib.rs"), "").unwrap();
    assert_eq!(parent_module(&src.join("parser.rs")), Some(src.join("lib.rs")));
    let _ = std::fs::remove_dir_all(&base);
}
