use super::*;
use crate::model::Project;

#[test]
fn classifies_debuggers() {
    assert_eq!(classify("rust-lldb"), DebuggerKind::RustWrapper);
    assert_eq!(classify("rust-gdb"), DebuggerKind::RustWrapper);
    assert_eq!(classify("/opt/llvm/bin/lldb"), DebuggerKind::Lldb);
    assert_eq!(classify("gdb"), DebuggerKind::Gdb);
}

#[test]
fn target_dir_respects_profile() {
    let dir = std::env::temp_dir().join(format!("ride_dbg_{}", std::process::id()));
    let o = BuildOptions { profile: "release".into(), ..Default::default() };
    let t = target_exe_dir(&dir, &o);
    assert!(t.ends_with("target/release") || t.to_string_lossy().ends_with("target\\release"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn binary_path_after_layout() {
    let dir = std::env::temp_dir().join(format!("ride_dbg_bin_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let p = Project::create(&dir, "dbg_demo").unwrap();
    let exe_dir = target_exe_dir(&p.dir, &BuildOptions::default());
    std::fs::create_dir_all(&exe_dir).unwrap();
    #[cfg(windows)]
    let exe = exe_dir.join("dbg_demo.exe");
    #[cfg(not(windows))]
    let exe = exe_dir.join("dbg_demo");
    std::fs::write(&exe, b"").unwrap();
    let found = binary_path(&p.dir, &BuildOptions::default(), None).unwrap();
    assert_eq!(found, exe);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn debugger_args_carry_breakpoints_and_program_args() {
    let bin = PathBuf::from("/w/target/debug/app");
    let bps = vec![(PathBuf::from("/w/src/main.rs"), 12), (PathBuf::from("/w/src/my file.rs"), 3)];
    let args = |gdb: bool, prog: &[&str]| -> Vec<String> {
        let prog: Vec<String> = prog.iter().map(|s| s.to_string()).collect();
        debugger_args(gdb, &bin, &prog, &bps).into_iter().map(|a| a.to_string_lossy().into_owned()).collect()
    };
    assert_eq!(
        args(false, &["-v"]),
        [
            "-o",
            "breakpoint set --file main.rs --line 12",
            "-o",
            "breakpoint set --file \"my file.rs\" --line 3",
            "-o",
            "run",
            "--",
            "/w/target/debug/app",
            "-v"
        ]
    );
    // gdb: аргументы программы — до run (раньше `set args` шёл после).
    assert_eq!(
        args(true, &["a b"]),
        ["-q", "-ex", "break main.rs:12", "-ex", "break \"my file.rs\":3", "-ex", "set args \"a b\"", "-ex", "run", "/w/target/debug/app"]
    );
    assert_eq!(args(true, &[]), ["-q", "-ex", "break main.rs:12", "-ex", "break \"my file.rs\":3", "-ex", "run", "/w/target/debug/app"]);
}

#[test]
fn breakpoints_follow_inserted_and_deleted_lines() {
    // Вставили 2 строки после строки 5: точки ниже уехали, выше — на месте.
    assert_eq!(shift_breakpoints(&[3, 5, 8], 5, 2, 22), vec![3, 5, 10]);
    // Удалили строки 6–7: точка из удалённых встаёт на 5 (и не двоится).
    assert_eq!(shift_breakpoints(&[5, 7, 10], 5, -2, 18), vec![5, 8]);
    // Обрезали конец файла.
    assert_eq!(shift_breakpoints(&[2, 30], 1, 0, 10), vec![2, 10]);
}
