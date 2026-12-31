use super::*;

fn have_rustfmt() -> bool {
    Command::new("rustfmt").arg("--version").output().map(|o| o.status.success()).unwrap_or(false)
}

/// Переводы строк результата — как у исходного текста.
#[test]
fn keeps_newline_style() {
    assert_eq!(same_newlines("a\nb", "x\r\ny\r\n".into()), "x\ny\n");
    assert_eq!(same_newlines("ab", "x\r\n".into()), "x\n");
    assert_eq!(same_newlines("a\r\nb", "x\r\ny\r\n".into()), "x\r\ny\r\n");
    assert_eq!(same_newlines("a\nb", "x\ny\n".into()), "x\ny\n");
}

#[test]
fn formats_and_reports_errors() {
    if !have_rustfmt() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("ride_fmt_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"x\"\nedition = \"2021\"\n").unwrap();
    let f = dir.join("a.rs");
    assert_eq!(edition_for(&f), "2021");
    let out = format("fn  main( ){let x=1;println!(\"{}\",x);}", &f, "rustfmt").unwrap();
    assert_eq!(out, "fn main() {\n    let x = 1;\n    println!(\"{}\", x);\n}\n");
    assert!(format("fn main( {", &f, "rustfmt").is_err());
    // Многострочный текст с \n — результат тоже с \n (на любой ОС).
    let out = format("fn main() {\nlet x=1;\n}\n", &f, "rustfmt").unwrap();
    assert_eq!(out, "fn main() {\n    let x = 1;\n}\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn drains_stderr_while_stdout_is_still_open() {
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args(["--exact", "rustfmt::tests::formatter_with_full_stderr", "--nocapture"]);
    let result = run_formatter(cmd, "input\n", &AtomicBool::new(false), Duration::from_secs(3)).unwrap();
    assert!(result.contains("formatted output"), "{result}");
}

#[test]
fn formatter_with_full_stderr() {
    if std::env::args().any(|arg| arg == "--exact") {
        std::io::stderr().write_all(&vec![b'x'; 512 * 1024]).unwrap();
        println!("formatted output");
    }
}

#[test]
fn stops_formatter_at_deadline() {
    tvision::locale::set_language(tvision::locale::Language::Ru);
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args(["--exact", "rustfmt::tests::stalled_formatter", "--nocapture"]);
    let started = Instant::now();
    let result = run_formatter(cmd, "", &AtomicBool::new(false), Duration::from_millis(150));
    assert!(result.unwrap_err().contains("форматтер не завершился"));
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[test]
fn stalled_formatter() {
    if std::env::args().any(|arg| arg == "--exact") {
        std::thread::sleep(Duration::from_secs(8));
    }
}
