use super::*;

#[test]
fn replaces_existing_and_preserves_target_on_failure() {
    let dir = std::env::temp_dir().join(format!("ride_atomic_{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("state.yaml");
    write_atomic(&path, "старое").unwrap();
    write_atomic(&path, "новое").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "новое");
    let permissions = fs::metadata(&path).unwrap().permissions();
    let mut readonly = permissions.clone();
    readonly.set_readonly(true);
    fs::set_permissions(&path, readonly).unwrap();
    let result = write_atomic(&path, "не должно записаться");
    fs::set_permissions(&path, permissions).unwrap();
    assert!(result.is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "новое");
    let blocked = dir.join("directory");
    fs::create_dir_all(&blocked).unwrap();
    assert!(write_atomic(&blocked, "не заменит каталог").is_err());
    assert!(blocked.is_dir());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2, "временный файл удалён после ошибки");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn file_walk_filters_and_limits() {
    let dir = std::env::temp_dir().join(format!("ride-walk-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    for f in ["a.rs", "b.txt", ".h.rs", "forms/f.rs", "target/t.rs", ".git/g.rs", "x/y/z.rs"] {
        let p = dir.join(f);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, "").unwrap();
    }
    let names = |w: &FileWalk| {
        let mut v = Vec::new();
        w.collect(&dir, &mut v);
        v.iter().map(|p| p.strip_prefix(&dir).unwrap().to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/")).collect::<Vec<_>>()
    };
    let rs = FileWalk::new(&["rs"]);
    assert_eq!(names(&rs), [".git/g.rs", ".h.rs", "a.rs", "forms/f.rs", "target/t.rs", "x/y/z.rs"]);
    assert_eq!(names(&FileWalk { skip_dirs: &["forms", "target"], skip_hidden_dirs: true, ..rs }), [".h.rs", "a.rs", "x/y/z.rs"]);
    assert_eq!(names(&FileWalk { skip_hidden_dirs: true, skip_hidden_files: true, max_depth: 1, ..rs }), ["a.rs", "forms/f.rs", "target/t.rs"]);
    assert_eq!(names(&FileWalk { max_files: 2, ..rs }).len(), 2);
    let _ = fs::remove_dir_all(&dir);
}

/// Тип записи каталога берётся из самой записи, а символическая ссылка — по
/// цели: ссылка на каталог обходится как каталог, ссылка на файл — как файл.
#[cfg(unix)]
#[test]
fn entry_is_dir_follows_symlinks() {
    let dir = std::env::temp_dir().join(format!("ride-entry-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("real/sub")).unwrap();
    fs::write(dir.join("real/sub/m.rs"), "").unwrap();
    fs::write(dir.join("real/f.rs"), "").unwrap();
    std::os::unix::fs::symlink(dir.join("real/sub"), dir.join("real/link")).unwrap();
    std::os::unix::fs::symlink(dir.join("real/f.rs"), dir.join("real/file_link.rs")).unwrap();
    let kinds: std::collections::BTreeMap<String, bool> =
        fs::read_dir(dir.join("real")).unwrap().flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), entry_is_dir(&e))).collect();
    assert_eq!(kinds.get("sub"), Some(&true));
    assert_eq!(kinds.get("link"), Some(&true));
    assert_eq!(kinds.get("f.rs"), Some(&false));
    assert_eq!(kinds.get("file_link.rs"), Some(&false));
    let mut files = Vec::new();
    FileWalk::new(&["rs"]).collect(&dir.join("real"), &mut files);
    let mut names: Vec<String> = files.iter().map(|p| p.strip_prefix(dir.join("real")).unwrap().to_string_lossy().into_owned()).collect();
    names.sort();
    assert_eq!(names, ["f.rs", "file_link.rs", "link/m.rs", "sub/m.rs"]);
    let _ = fs::remove_dir_all(&dir);
}
