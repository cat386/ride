//! Проверка среды на «невидимом» терминале (`HeadlessBackend`):
//! события подаются в очередь программы, результат проверяется по
//! проекту и тексту на экране.

use std::path::PathBuf;

use ride::cmds::*;
use ride::codeedit::CodeWindow;
use ride::dialogs::Config;
use ride::ide::{menu_bar, status_line, Ide};
use ride::model::Project;
use ride::toolwins::ProjectWindow;
use tvision::platform::HeadlessBackend;
use tvision::widgets::treeview::TreeView;
use tvision::*;

struct T {
    app: Program,
    ide: Ide,
    dir: PathBuf,
}

impl T {
    fn new(name: &str) -> T {
        let mut b = HeadlessBackend::new(120, 40);
        b.esc_budget = 0;
        Self::with_backend(name, Box::new(b))
    }

    fn compact(name: &str) -> T {
        let mut backend = HeadlessBackend::new(80, 24);
        backend.esc_budget = 0;
        Self::with_backend(name, Box::new(backend))
    }

    fn with_backend(name: &str, backend: Box<dyn tvision::platform::Backend>) -> T {
        let base = std::env::temp_dir().join(format!("ride_ui_{}_{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let mut p = Project::create(&base, "demo").unwrap();
        // Без открытых файлов: тесты сами открывают нужные.
        p.open_files.clear();
        p.save().unwrap();
        let mut app = Program::new(backend, Some(menu_bar()), Some(status_line()));
        // Сервер LSP проверяется отдельно (tests/lsp.rs).
        let cfg = Config { language: tvision::locale::Language::Ru, lsp_enabled: false, ..Config::default() };
        let mut ide = Ide::new(cfg, true);
        ide.startup(&mut app, vec![p.file().display().to_string()]);
        app.pump(&mut ide);
        T { app, ide, dir: p.dir }
    }

    fn pump(&mut self) {
        self.app.pump(&mut self.ide);
        // Синхронизация окон — в простое.
        self.app.pump(&mut self.ide);
    }

    fn wait_for_message(&mut self, text: &str) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            self.pump();
            let output = messages(self);
            if output.iter().any(|line| line.contains(text)) {
                return;
            }
            assert!(std::time::Instant::now() < deadline, "{text}: {output:?}");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    fn wait_for_search_results(&mut self, text: &str) -> ViewId {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            self.pump();
            if let Some(id) = self.ide.search_results {
                if self.app.find::<ride::toolwins::SearchResultsWindow>(id).is_some_and(|w| w.entries.iter().any(|e| e.text == text)) {
                    return id;
                }
            }
            assert!(std::time::Instant::now() < deadline, "{}", self.screen());
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    fn key(&mut self, k: KeyEvent) {
        self.app.put_event(Event::KeyDown(k));
        self.pump();
    }

    fn keys(&mut self, ks: &[KeyEvent]) {
        for k in ks {
            self.app.put_event(Event::KeyDown(*k));
        }
        self.pump();
    }

    fn typed(&mut self, s: &str) -> Vec<KeyEvent> {
        s.chars().map(|c| KeyEvent::new(Key::Char(c), Mods::NONE)).collect()
    }

    fn cmd(&mut self, c: u16) {
        self.app.put_event(Event::command_event(c));
        self.pump();
    }

    fn screen(&self) -> String {
        self.app.screen_text()
    }
}

#[test]
fn compact_code_folding_uses_gutter_keyboard_and_reveals_nested_targets() {
    let mut t = T::compact("folding");
    let file = t.dir.join("src/main.rs");
    let source = "fn outer() {\n    if true {\n        let hidden_nested = 42;\n    }\n    let outer_body = 7;\n}\nfn after() {}\n";
    std::fs::write(&file, source).unwrap();
    let id = t.ide.open_file(&mut t.app, &file, None).unwrap();
    t.pump();

    use emojis_rs::{EMOJI_MINUS, EMOJI_PLUS};

    let project = t.ide.project.as_mut().unwrap();
    project.breakpoints.push((project.rel(&file), 2));
    t.pump();
    let gutter = t.screen().lines().enumerate().find_map(|(y, row)| {
        let (before, after) = row.split_once(EMOJI_MINUS)?;
        after.starts_with("│    if true").then(|| Point::new(tvision::text::str_width(before) as i32, y as i32))
    }).unwrap_or_else(|| panic!("{}", t.screen()));
    let check_gutter = |t: &T, icon: &str| {
        let screen = t.app.screen();
        let (x, y) = (gutter.x as usize, gutter.y as usize);
        assert_eq!(screen.get(x - 6, y).ch, '♦');
        assert_eq!(screen.get(x - 1, y).ch, '2');
        assert_eq!(screen.get(x, y).ch, icon.chars().next().unwrap());
        assert!(screen.get(x + 1, y).is_wide_tail());
        assert_eq!(screen.get(x + 2, y).ch, '│');
    };
    check_gutter(&t, EMOJI_MINUS);
    for (cell, icon) in [(0, EMOJI_PLUS), (1, EMOJI_MINUS), (1, EMOJI_PLUS)] {
        let pos = gutter + Point::new(cell, 0);
        let mouse = MouseEvent { pos, buttons: tvision::event::MB_LEFT, double: false, mods: Mods::NONE, wheel: 0 };
        t.app.put_event(Event::MouseDown(mouse));
        t.app.put_event(Event::MouseUp(mouse));
        t.pump();
        check_gutter(&t, icon);
        assert_eq!(t.screen().contains("hidden_nested"), icon == EMOJI_MINUS);
    }
    assert!(t.screen().contains("➕│    if true { …"), "{}", t.screen());
    assert!(t.screen().contains("outer_body"));

    t.key(kb::ctrl_f(3));
    assert!(t.screen().contains("➕│fn outer() { …"), "{}", t.screen());
    assert!(!t.screen().contains("outer_body"));
    t.key(kb::key(Key::Down));
    assert_eq!(t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor.cursor().line, 6);

    t.ide.open_file(&mut t.app, &file, Some((3, 13)));
    t.pump();
    let window = t.app.find::<CodeWindow>(id).unwrap();
    assert_eq!(window.editor().fe.editor.cursor(), Pos::new(2, 12));
    assert_eq!(window.editor().fe.editor.text(), source);
    assert!(!window.editor().fe.editor.modified);
    assert!(t.screen().contains("hidden_nested") && t.screen().contains("outer_body"));
}

#[test]
fn compact_code_folding_finds_comments_and_blocks_in_large_files_without_lsp() {
    let mut t = T::compact("folding_large");
    let file = t.dir.join("src/main.rs");
    let source = format!("/* documentation\n   comment_body {{ ignored }}\n*/\nstruct Record {{\n    field: u32,\n}}\n{}", "const LINE: i32 = 0;\n".repeat(3_000));
    std::fs::write(&file, &source).unwrap();
    let id = t.ide.open_file(&mut t.app, &file, None).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !t.screen().contains("➖│/* documentation") {
        assert!(std::time::Instant::now() < deadline, "{}", t.screen());
        t.pump();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    t.key(kb::ctrl_f(3));
    assert!(!t.screen().contains("comment_body"));
    assert!(t.screen().contains("➖│struct Record"), "{}", t.screen());
    t.key(kb::key(Key::Down));
    t.key(kb::ctrl_f(3));
    assert!(t.screen().contains("➕│struct Record") && !t.screen().contains("field: u32"), "{}", t.screen());
    assert_eq!(t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor.text(), source);
}

#[test]
fn compact_code_folding_survives_restart_and_ignores_ambiguous_anchors() {
    let mut t = T::compact("persist_folding");
    let file = t.dir.join("src/main.rs");
    let header = format!("fn long_signature({}: u8) {{", "parameter_".repeat(10));
    let source = format!("{header}\n    let wrapped_body = 42;\n}}\nfn after() {{}}\n");
    std::fs::write(&file, &source).unwrap();
    let id = t.ide.open_file(&mut t.app, &file, None).unwrap();
    t.pump();
    t.key(kb::ctrl_f(3));
    assert!(t.screen().contains("➕│fn long_signature(") && t.screen().contains('…'), "{}", t.screen());
    assert!(!t.screen().contains("wrapped_body"));
    assert!(t.screen().contains("fn after"));
    assert_eq!(t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor.text(), source);
    let project_file = t.ide.project.as_ref().unwrap().file();
    t.ide.shutdown(&mut t.app);

    let start = |wrap_lines| {
        let mut backend = HeadlessBackend::new(80, 24);
        backend.esc_budget = 0;
        let mut app = Program::new(Box::new(backend), Some(menu_bar()), Some(status_line()));
        let cfg = Config { language: tvision::locale::Language::Ru, lsp_enabled: false, wrap_lines, ..Config::default() };
        let mut ide = Ide::new(cfg, true);
        ide.startup(&mut app, vec![project_file.display().to_string()]);
        app.pump(&mut ide);
        (app, ide)
    };
    let (app, _) = start(false);
    let screen = app.screen_text();
    assert!(screen.contains("➕│fn long_signature("), "{screen}");
    assert!(!screen.contains("wrapped_body"), "{screen}");
    assert!(screen.contains("fn after"));

    std::fs::write(&file, format!("{source}{source}")).unwrap();
    let (app, _) = start(true);
    let screen = app.screen_text();
    assert!(!screen.contains("➕│fn long_signature("), "{screen}");
    assert!(screen.contains("wrapped_body"), "{screen}");
}

#[test]
fn compact_folding_context_menu_persists_all_nested_folds_and_preserves_cursor() {
    let mut t = T::compact("fold_all_menu");
    let file = t.dir.join("src/main.rs");
    let source = "fn outer() {\n    if true {\n        let inner_body = 1;\n    }\n    let outer_body = 2;\n}\nfn sibling() {\n    let sibling_body = 3;\n}\n";
    std::fs::write(&file, source).unwrap();
    let id = t.ide.open_file(&mut t.app, &file, Some((3, 15))).unwrap();
    t.pump();

    let context = KeyEvent::new(Key::F(10), Mods::SHIFT);
    t.key(context);
    assert!(t.screen().contains("Свернуть все") && t.screen().contains("Развернуть все"), "{}", t.screen());
    t.key(kb::key(Key::Char('с')));
    let folded = t.screen();
    assert!(folded.contains("➕│fn outer()") && folded.contains("➕│fn sibling()"), "{folded}");
    assert!(!folded.contains("inner_body") && !folded.contains("sibling_body"), "{folded}");
    assert_eq!(t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor.cursor(), Pos::new(0, 0));

    let project = t.ide.project.as_ref().unwrap().file();
    t.ide.shutdown(&mut t.app);
    let restart = |t: &mut T| {
        let mut backend = HeadlessBackend::new(80, 24);
        backend.esc_budget = 0;
        t.app = Program::new(Box::new(backend), Some(menu_bar()), Some(status_line()));
        t.ide = Ide::new(Config { language: tvision::locale::Language::Ru, lsp_enabled: false, ..Config::default() }, true);
        t.ide.startup(&mut t.app, vec![project.display().to_string()]);
        t.pump();
    };
    restart(&mut t);
    assert!(t.screen().contains("➕│fn outer()") && t.screen().contains("➕│fn sibling()"), "{}", t.screen());
    t.key(kb::ctrl_f(3));
    assert!(t.screen().contains("➕│    if true") && !t.screen().contains("inner_body"), "{}", t.screen());

    let id = t.ide.open_file(&mut t.app, &file, Some((2, 7))).unwrap();
    let cursor = t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor.cursor();
    t.key(context);
    t.key(kb::key(Key::Char('р')));
    let unfolded = t.screen();
    assert!(unfolded.contains("inner_body") && unfolded.contains("sibling_body"), "{unfolded}");
    let editor = &t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor;
    assert_eq!(editor.cursor(), cursor);
    assert_eq!(editor.text(), source);
    assert!(!editor.modified);

    t.ide.shutdown(&mut t.app);
    restart(&mut t);
    assert!(t.screen().contains("inner_body") && t.screen().contains("sibling_body"), "{}", t.screen());
    assert!(!std::fs::read_to_string(project).unwrap().contains("folds:"));
}

#[test]
fn compact_fold_all_applies_to_ranges_from_background_scan() {
    let mut t = T::compact("fold_all_pending");
    let file = t.dir.join("src/main.rs");
    let source = format!("fn outer() {{\n    let background_body = 1;\n}}\n{}", "const LINE: i32 = 0;\n".repeat(3_000));
    std::fs::write(&file, source).unwrap();
    let id = t.ide.open_file(&mut t.app, &file, Some((2, 9))).unwrap();
    t.cmd(CM_FOLD_ALL);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !t.screen().contains("➕│fn outer()") {
        assert!(std::time::Instant::now() < deadline, "{}", t.screen());
        t.pump();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(!t.screen().contains("background_body"), "{}", t.screen());
    assert_eq!(t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor.cursor(), Pos::new(0, 0));
    t.cmd(CM_UNFOLD_ALL);
    assert!(t.screen().contains("background_body"), "{}", t.screen());
}

#[test]
fn closing_project_preserves_untitled_document_when_save_is_cancelled() {
    let mut t = T::new("close_untitled_cancel");
    let id = t.ide.open_file(&mut t.app, std::path::Path::new(""), None).unwrap();
    let text = "// unsaved draft\n";
    t.app.find_mut::<CodeWindow>(id).unwrap().editor_mut().fe.editor.insert_text(text, false);

    for cmd in [CM_CLOSE_PROJECT, cm::YES, cm::CANCEL, cm::OK] {
        t.app.put_event(Event::command_event(cmd));
    }
    t.pump();

    assert!(t.ide.project.is_some());
    let editor = t.app.find::<CodeWindow>(id).unwrap().editor();
    assert!(editor.fe.file_name.as_os_str().is_empty());
    assert!(editor.fe.editor.modified);
    assert_eq!(editor.fe.editor.text().trim_end(), text.trim_end());
}

#[test]
fn closing_project_saves_untitled_document_to_selected_path() {
    let mut t = T::new("close_untitled_save");
    let id = t.ide.open_file(&mut t.app, std::path::Path::new(""), None).unwrap();
    let text = "unsaved draft";
    t.app.find_mut::<CodeWindow>(id).unwrap().editor_mut().fe.editor.insert_text(text, false);
    let path = t.dir.join("draft.txt");

    t.app.put_event(Event::command_event(CM_CLOSE_PROJECT));
    t.app.put_event(Event::command_event(cm::YES));
    for key in t.typed(path.to_str().unwrap()) {
        t.app.put_event(Event::KeyDown(key));
    }
    t.app.put_event(Event::command_event(cm::OK));
    t.pump();

    assert!(t.ide.project.is_none(), "{}", t.screen());
    assert!(t.app.find::<CodeWindow>(id).is_none());
    assert_eq!(std::fs::read_to_string(path).unwrap().trim_end(), text);
}

impl Drop for T {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.dir.parent().unwrap());
    }
}

#[test]
fn project_restores_cursor_and_ignores_a_deleted_file() {
    let mut t = T::new("project_cursor");
    let file = t.dir.join("src").join("cursor.rs");
    std::fs::write(&file, "fn main() {\n    let value = 1;\n}\n").unwrap();

    let id = t.ide.open_file(&mut t.app, &file, None).unwrap();
    if let Some(window) = t.app.find_mut::<CodeWindow>(id) {
        let p = Pos::new(1, 7);
        window.editor_mut().fe.editor.set_select(p, p);
        window.editor_mut().fe.editor.track_cursor(true);
    }
    t.pump();
    assert!(t.ide.close_project(&mut t.app));

    t.ide.open_project(&mut t.app, &t.dir);
    t.pump();
    let restored = Ide::windows::<CodeWindow>(&t.app)
        .into_iter()
        .find_map(|id| t.app.find::<CodeWindow>(id).filter(|window| window.path() == file).map(|window| window.editor().fe.editor.cursor()))
        .expect("файл с сохранённой позицией открыт");
    assert_eq!(restored, Pos::new(1, 7));

    assert!(t.ide.close_project(&mut t.app));
    std::fs::remove_file(&file).unwrap();
    t.ide.open_project(&mut t.app, &t.dir);
    t.pump();
    assert!(
        Ide::windows::<CodeWindow>(&t.app).iter().all(|&id| t.app.find::<CodeWindow>(id).is_none_or(|window| window.path() != file)),
        "{}",
        t.screen()
    );
}

#[test]
fn startup_shows_tools_and_project() {
    let t = T::new("start");
    let s = t.screen();
    for title in ["Проект", "Сообщения"] {
        assert!(s.contains(title), "нет окна «{}»:\n{}", title, s);
    }
    for gone in ["Компоненты", "Инспектор", "Формы", "Модель приложения"] {
        assert!(!s.contains(gone), "«{}» на экране:\n{}", gone, s);
    }
    assert!(s.contains("📁 src") && s.contains("Cargo.toml"), "дерево проекта:\n{}", s);
    assert!(s.contains("Открыт проект demo"), "{}", s);
    assert!(s.contains("Проект") && s.contains("Сборка") && !s.lines().next().unwrap().contains("Форма"), "строка меню");
}

#[test]
fn menu_file_selector_focuses_the_selected_editor() {
    let backend = HeadlessBackend::new(180, 40);
    let mut t = T::with_backend("menu_file_selector", Box::new(backend));
    let one = t.dir.join("src").join("one.rs");
    let two = t.dir.join("src").join("two.rs");
    std::fs::write(&one, "fn one() {}\n").unwrap();
    std::fs::write(&two, "fn two() {}\n").unwrap();
    let one_id = t.ide.open_file(&mut t.app, &one, None).unwrap();
    let two_id = t.ide.open_file(&mut t.app, &two, None).unwrap();
    t.pump();

    let first_line = t.screen().lines().next().unwrap().to_string();
    let name_at = first_line.find("two.rs").expect("active file appears in menu selector");
    let x = tvision::text::str_width(&first_line[..name_at]) as i32;
    t.app.put_event(Event::MouseDown(MouseEvent {
        pos: Point::new(x, 0),
        buttons: tvision::event::MB_LEFT,
        double: false,
        mods: Mods::NONE,
        wheel: 0,
    }));
    t.app.put_event(Event::KeyDown(kb::key(Key::End)));
    t.app.put_event(Event::KeyDown(kb::ENTER));
    t.pump();
    assert_eq!(Ide::current_window(&t.app), Some(one_id), "{}", t.screen());
    assert_ne!(Ide::current_window(&t.app), Some(two_id));
}

#[test]
fn delete_in_code_and_alt_f3_close_keep_their_native_meaning() {
    let mut t = T::new("editor_shortcuts");
    let file = t.dir.join("shortcut.txt");
    std::fs::write(&file, "abc").unwrap();
    let id = t.ide.open_file(&mut t.app, &file, None).unwrap();
    t.pump();
    t.key(kb::key(Key::Del));
    assert_eq!(t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor.text(), "bc");
    t.cmd(cm::SAVE);
    t.key(kb::ALT_F3);
    assert!(t.app.find::<CodeWindow>(id).is_none(), "Alt+F3 закрывает окно, а не открывает замену");
}

/// Параметры сборки: Release выбирается в диалоге, «Собрать» сохраняет
/// их в проекте и запускает cargo build с --release.
#[test]
fn build_options_dialog_sets_release() {
    let mut t = T::compact("buildopts");
    // Run a selected target so metadata is ready before handing keys to the modal dialog.
    t.ide.project.as_mut().unwrap().build.cargo_target = "bin:demo".into();
    t.cmd(CM_CHECK);
    t.wait_for_message("Проверка: успешно");
    t.ide.project.as_mut().unwrap().build.cargo_target.clear();
    t.app.put_event(Event::command_event(CM_BUILD_OPTS));
    // Переключатель профиля в фокусе: ↓ — Release; Enter — «Сохранить».
    t.app.put_event(Event::KeyDown(KeyEvent::new(Key::Down, Mods::NONE)));
    t.app.put_event(Event::KeyDown(kb::ENTER));
    t.pump();
    let p = t.ide.project.as_ref().unwrap();
    assert_eq!(p.build.profile, "release");
    assert!(std::fs::read_to_string(p.file()).unwrap().contains("profile: release"));
    assert!(t.ide.job.is_none(), "Enter только сохраняет параметры");
    t.app.put_event(Event::command_event(CM_BUILD_OPTS));
    t.app.put_event(Event::command_event(cm::YES));
    t.pump();
    assert!(t.ide.job.is_some(), "явное действие запускает сборку");
    let first = t.ide.messages.and_then(|id| t.app.find::<ride::toolwins::MessagesWindow>(id)).map(|m| m.entries[0].text.clone()).unwrap();
    assert!(first.contains("(Release)") && first.contains("build --release --message-format=json-diagnostic-short"), "{}", first);
    t.cmd(CM_STOP);
}

#[test]
fn compact_build_window_tracks_progress_and_stops_on_first_error() {
    use ride::toolwins::BuildWindow;
    use std::time::{Duration, Instant};

    let mut t = T::compact("build_progress");
    let source = t.dir.join("src/main.rs");
    std::fs::write(&source, "fn main() {\n    invalid();\n}\n").unwrap();
    let editor = t.ide.open_file(&mut t.app, &source, None).unwrap();

    // The test subprocess continues working after its first error until RIDE
    // terminates it. A real rustc can exit too soon to distinguish this from
    // Cargo's default failure handling.
    let fixture = t.dir.join("fake_cargo.rs");
    std::fs::write(&fixture, r###"
use std::{io::{self, Write}, path::Path, thread, time::{Duration, Instant}};

fn main() {
    if std::env::args().nth(1).as_deref() != Some("build") {
        return;
    }
    assert_eq!(std::env::var("CARGO_TERM_PROGRESS_WHEN").as_deref(), Ok("always"));
    let width: usize = std::env::var("CARGO_TERM_PROGRESS_WIDTH").unwrap().parse().unwrap();
    eprintln!("   Compiling alpha v0.1.0");
    eprint!("{:<width$}", "    Building [========>                     ] 2/6: alpha(lib), beta(bin)", width = width - 2);
    io::stderr().flush().unwrap();
    println!(r#"{{"reason":"compiler-message","message":{{"level":"warning","rendered":"src/main.rs:1:1: warning: fixture warning\n"}}}}"#);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !Path::new("fail-now").exists() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    println!(r#"{{"reason":"compiler-message","message":{{"level":"error","rendered":"src/main.rs:2:5: error[E0425]: deliberate failure\n"}}}}"#);
    io::stdout().flush().unwrap();
    thread::sleep(Duration::from_secs(10));
    println!("unexpected late output");
}
"###).unwrap();
    let mut cargo = t.dir.join("fake_cargo");
    cargo.set_extension(std::env::consts::EXE_EXTENSION);
    let result = std::process::Command::new("rustc").arg(&fixture).arg("-o").arg(&cargo).output().unwrap();
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    t.ide.cfg.cargo = cargo.to_string_lossy().into_owned();

    t.cmd(CM_BUILD_WINDOW);
    assert!(t.screen().contains("Объём неизвестен"), "{}", t.screen());
    let first = Ide::current_window(&t.app).unwrap();
    t.cmd(CM_BUILD);
    t.wait_for_message("fixture warning");
    let deadline = Instant::now() + Duration::from_secs(5);
    while !t.screen().contains("00:00:01") && !t.screen().contains("00:00:02") {
        assert!(Instant::now() < deadline, "{}", t.screen());
        t.pump();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(Ide::windows::<BuildWindow>(&t.app), [first]);
    let screen = t.screen();
    for label in ["2/6", "Осталось 4", "alpha(lib)", "beta(bin)", "Ошибки: 0", "Предупреждения: 1", "Остановить"] {
        assert!(screen.contains(label), "{label}:\n{screen}");
    }

    t.cmd(CM_FOCUS_EDITOR);
    assert_eq!(Ide::current_window(&t.app), Some(editor));
    t.cmd(CM_BUILD_WINDOW);
    t.key(kb::ALT_F3);
    assert!(Ide::windows::<BuildWindow>(&t.app).is_empty());
    assert!(t.ide.job.is_some());
    t.cmd(CM_BUILD_WINDOW);
    assert!(t.screen().contains("Предупреждения: 1"), "{}", t.screen());

    std::fs::write(t.dir.join("fail-now"), "").unwrap();
    t.wait_for_message("Сборка: остановлено из-за ошибки");
    assert!(t.ide.job.is_none());
    assert!(t.screen().contains("Ошибки: 1"), "{}", t.screen());
    assert!(!messages(&t).iter().any(|line| line.contains("unexpected late output")));
    t.cmd(CM_SHOW_MESSAGES);
    t.key(kb::ENTER);
    let active = Ide::current_window(&t.app).unwrap();
    let editor = t.app.find::<CodeWindow>(active).unwrap();
    assert!(ride::ide::same_file(&editor.path(), &source));
    assert_eq!(editor.editor().fe.editor.cursor().line, 1);

    std::fs::remove_file(t.dir.join("fail-now")).unwrap();
    t.cmd(CM_BUILD);
    t.wait_for_message("fixture warning");
    t.key(kb::TAB);
    t.key(kb::ENTER);
    t.wait_for_message("Сборка: остановлено");
    assert!(!t.screen().contains("Остановлено из-за ошибки"), "{}", t.screen());
    assert!(t.screen().contains("Ошибки: 0"), "{}", t.screen());
}

#[test]
fn build_window_centers_on_resize_and_keeps_crate_selection() {
    use ride::toolwins::BuildWindow;
    use std::{cell::Cell, rc::Rc, time::Duration};
    use tvision::platform::{Backend, RawEvent};

    struct Resizable {
        inner: HeadlessBackend,
        resize: Rc<Cell<Option<Point>>>,
    }

    impl Backend for Resizable {
        fn size(&self) -> Point {
            self.inner.size()
        }

        fn read(&mut self, timeout: Duration) -> Option<RawEvent> {
            self.resize.take().map(RawEvent::Resize).or_else(|| self.inner.read(timeout))
        }

        fn flush(&mut self, screen: &ScreenBuffer, cursor: Option<Point>, insert: bool) {
            self.inner.flush(screen, cursor, insert);
        }

        fn last_frame(&self) -> Option<&ScreenBuffer> {
            self.inner.last_frame()
        }
    }

    let resize = Rc::new(Cell::new(None));
    let mut inner = HeadlessBackend::new(80, 24);
    inner.esc_budget = 0;
    let mut t = T::with_backend("build_resize", Box::new(Resizable { inner, resize: resize.clone() }));
    t.cmd(CM_BUILD_WINDOW);
    let id = Ide::current_window(&t.app).unwrap();
    let get_bounds = |t: &T| t.app.find::<BuildWindow>(id).unwrap().vs().bounds();
    let original = get_bounds(&t);
    assert_eq!(original, Rect::new(14, 4, 66, 18));
    let window = t.app.find_mut::<BuildWindow>(id).unwrap();
    let list_id = window.win.group.children.iter().find(|child| child.as_any().is::<ListBox>()).unwrap().vs().id;
    let list = window.win.group.find_mut::<ListBox>(list_id).unwrap();
    list.set_items((1..=15).map(|n| format!("crate-{n:02}")).collect());
    t.key(KeyEvent::new(Key::End, Mods::CTRL));
    let get_list = |t: &T| {
        let list = t.app.find::<BuildWindow>(id).unwrap().win.group.find::<ListBox>(list_id).unwrap();
        (list.focused, list.top_item, list.vs.size.y as usize)
    };
    let initial_scroll = get_list(&t);
    assert_eq!(initial_scroll.0, 14);
    assert!(initial_scroll.1 > 0);

    for size in [Point::new(120, 40), Point::new(48, 14), Point::new(80, 24)] {
        resize.set(Some(size));
        t.pump();
        let bounds = get_bounds(&t);
        let desktop = t.app.desktop().group.vs.size;
        assert_eq!(desktop, Point::new(size.x, size.y - 2));
        assert_eq!(bounds.a.x, (desktop.x - bounds.width()) / 2);
        assert_eq!(bounds.a.y, (desktop.y - bounds.height()) / 2);
        assert!(bounds.b.x <= desktop.x && bounds.b.y <= desktop.y);
        assert_eq!(Ide::current_window(&t.app), Some(id));
        let (focused, top, rows) = get_list(&t);
        assert_eq!(focused, 14);
        assert!((top..top + rows).contains(&focused));

        let screen = t.screen();
        for label in ["Сборка", "Время 00:00:00", "Ошибки: 0", "Предупреждения: 0", "Объём неизвестен", "crate-15", "Остановить"] {
            assert!(screen.contains(label), "{label}:\n{screen}");
        }
    }
    assert_eq!(get_bounds(&t), original);
    assert_eq!(get_list(&t), initial_scroll);
}

#[test]
fn compact_build_window_keeps_warning_on_success() {
    let mut t = T::compact("build_progress_success");
    std::fs::write(t.dir.join("src/main.rs"), "fn main() { let unused = 42; }\n").unwrap();
    t.cmd(CM_BUILD);
    t.wait_for_message("Сборка: успешно");
    let screen = t.screen();
    assert!(screen.contains("Завершено"), "{screen}");
    assert!(screen.contains("Ошибки: 0") && screen.contains("Предупреждения: 1"), "{screen}");
    assert!(messages(&t).iter().any(|line| line.contains("unused variable")));
}


/// Полный цикл: проект собирается cargo, ошибка в main.rs находится,
/// F8 открывает файл на строке ошибки, в полосе номеров — пометка.
#[test]
fn build_finds_error_and_jumps() {
    let mut t = T::new("build");
    let main = t.dir.join("src/main.rs");
    let mut src = std::fs::read_to_string(&main).unwrap();
    src.push_str("\nfn broken() -> u32 {\n    \"не число\"\n}\n");
    std::fs::write(&main, src.clone()).unwrap();
    let err_line = src.lines().position(|l| l.contains("не число")).unwrap() + 1;
    t.cmd(CM_CHECK);
    let t0 = std::time::Instant::now();
    while t.ide.job.is_some() && t0.elapsed().as_secs() < 240 {
        std::thread::sleep(std::time::Duration::from_millis(50));
        t.pump();
    }
    assert!(t.ide.job.is_none(), "cargo не завершился");
    let s = t.screen();
    assert!(s.contains("Остановлено из-за ошибки"), "итог сборки:\n{}", s);
    t.cmd(CM_NEXT_ERR);
    let ids = Ide::windows::<CodeWindow>(&t.app);
    let msgs: Vec<String> = t
        .ide
        .messages
        .and_then(|id| t.app.find::<ride::toolwins::MessagesWindow>(id))
        .map(|m| m.entries.iter().map(|e| format!("{:?} {:?} {}", e.kind, e.loc, e.text)).collect())
        .unwrap_or_default();
    let Some(&last) = ids.last() else { panic!("F8 не открыл файл; сообщения:\n{}", msgs.join("\n")) };
    let w = t.app.find::<CodeWindow>(last).unwrap();
    assert!(w.path().ends_with("src/main.rs"));
    assert_eq!(w.editor().fe.editor.cursor().line + 1, err_line);
    assert!(t.screen().contains('●'), "пометка ошибки в полосе номеров");
    // Окно «Ошибки и предупреждения» (Ctrl+F8): ошибка сборки, Enter — к месту.
    t.key(kb::ctrl_f(8));
    let pid = t.ide.problems.expect("окно ошибок открыто");
    let lines = t.app.find::<ride::toolwins::ProblemsWindow>(pid).unwrap().lines();
    let want = format!("■ src/main.rs:{}:", err_line);
    assert!(lines.iter().any(|l| l.starts_with(&want) && l.ends_with("[cargo]")), "{:?}", lines);
    assert!(t.screen().contains("Ошибки и предупреждения: ■"), "{}", t.screen());
    let i = lines.iter().position(|l| l.starts_with(&want)).unwrap();
    for _ in 0..i {
        t.key(KeyEvent::new(Key::Down, Mods::NONE));
    }
    t.key(KeyEvent::new(Key::Enter, Mods::NONE));
    let cur = Ide::current_window(&t.app).and_then(|id| t.app.find::<CodeWindow>(id)).expect("Enter открыл файл");
    assert_eq!(cur.editor().fe.editor.cursor().line + 1, err_line);
    // Исправляем и собираем снова — ошибок нет.
    std::fs::write(&main, src.replace("\"не число\"", "42")).unwrap();
    {
        let w = t.app.find_mut::<CodeWindow>(*ids.last().unwrap()).unwrap();
        w.editor_mut().fe.load_file();
    }
    t.cmd(CM_CHECK);
    let t0 = std::time::Instant::now();
    while t.ide.job.is_some() && t0.elapsed().as_secs() < 240 {
        std::thread::sleep(std::time::Duration::from_millis(50));
        t.pump();
    }
    // Окно ошибок поверх сообщений — итог сборки смотрим в самих сообщениях.
    let done = t
        .ide
        .messages
        .and_then(|id| t.app.find::<ride::toolwins::MessagesWindow>(id))
        .map(|m| m.entries.iter().any(|e| e.text.contains("успешно")))
        .unwrap_or(false);
    assert!(done, "{}", t.screen());
    // После исправления ошибок в окне больше нет.
    let pw = t.app.find::<ride::toolwins::ProblemsWindow>(pid).unwrap();
    assert_eq!(pw.counts().0, 0, "{:?}", pw.lines());
}

#[test]
fn cursor_line_and_column_highlight() {
    let mut t = T::new("hl");
    let f = t.dir.join("src").join("hl.rs");
    std::fs::write(&f, "aaaa1\nbbbb2\ncccc3\ndddd4\n").unwrap();
    let id = t.ide.open_file(&mut t.app, &f, Some((3, 5))).unwrap();
    t.pump();
    // Где на экране строки файла.
    let text = t.screen();
    let rows: Vec<&str> = text.lines().collect();
    let find = |s: &str| {
        let y = rows.iter().position(|r| r.contains(s)).unwrap();
        let cs: Vec<char> = rows[y].chars().collect();
        let x = cs.windows(s.chars().count()).position(|w| w.iter().collect::<String>() == s).unwrap();
        (x as i32, y as i32)
    };
    let (xa, ya) = find("aaaa1");
    let (xc, yc) = find("cccc3");
    let at = |t: &T, x: i32, y: i32| t.app.screen().get(x as usize, y as usize).attr;
    // Строка курсора — другим фоном, чем обычная строка.
    assert_ne!(at(&t, xc + 1, yc), at(&t, xa + 1, ya), "строка курсора не подсвечена");
    // Столбец курсора (5-й символ) подсвечен и в других строках — тем же фоном.
    assert_ne!(at(&t, xa + 4, ya), at(&t, xa + 3, ya), "столбец курсора не подсвечен");
    assert_eq!(at(&t, xa + 4, ya), at(&t, xc + 1, yc));
    // Выключили — всё одним цветом.
    {
        let w = t.app.find_mut::<CodeWindow>(id).unwrap();
        w.editor_mut().hl_line = false;
        w.editor_mut().hl_col = false;
    }
    t.pump();
    assert_eq!(at(&t, xc + 1, yc), at(&t, xa + 1, ya));
    assert_eq!(at(&t, xa + 4, ya), at(&t, xa + 3, ya));
}

#[test]
fn wrapped_rows_follow_edit_undo_and_redo() {
    let mut t = T::compact("wrap_edit_undo");
    let path = t.dir.join("src/widths.txt");
    let first = format!("\t{} wide_end", "界".repeat(90));
    std::fs::write(&path, format!("{first}\n{} ascii_end\n", "x".repeat(140))).unwrap();
    let id = t.ide.open_file(&mut t.app, &path, None).unwrap();
    t.pump();

    let check = |t: &T, has_first| {
        let editor = &t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor;
        assert!(editor.h_scroll.is_none());
        let screen = t.screen();
        assert_eq!(screen.contains("wide_end"), has_first, "{screen}");
        assert!(screen.contains("ascii_end"), "{screen}");
    };
    check(&t, true);
    t.app.find_mut::<CodeWindow>(id).unwrap().editor_mut().fe.editor.set_select(Pos::new(0, 0), Pos::new(1, 0));
    t.cmd(cm::CLEAR);
    check(&t, false);
    t.cmd(cm::UNDO);
    check(&t, true);
    t.cmd(cm::REDO);
    check(&t, false);
}

#[test]
fn compact_wrapped_continuation_supports_clicks_and_keyboard_selection() {
    let mut t = T::compact("wrap_click_and_keys");
    let id = t.ide.open_file(&mut t.app, std::path::Path::new(""), None).unwrap();
    let window = t.app.find_mut::<CodeWindow>(id).unwrap();
    let window_origin = window.vs().origin + t.app.desktop().group.vs.origin;
    let window = t.app.find_mut::<CodeWindow>(id).unwrap();
    let editor = &mut window.editor_mut().fe.editor;
    let width = editor.vs.size.x as usize;
    let origin = window_origin + editor.vs.origin;
    editor.set_text(&format!("{}👩‍💻z\nnext\n", "x".repeat(width)));
    t.pump();
    let screen = t.screen();
    let row = screen.lines().nth(origin.y as usize + 1).unwrap();
    assert!(row.contains('👩'), "{screen}");
    assert_eq!(row.chars().position(|ch| ch == '👩'), Some(origin.x as usize + 4), "{screen}");
    assert_eq!(row.chars().nth(origin.x as usize - 2), Some(' '), "{screen}");

    let mouse = MouseEvent {
        pos: origin + Point::new(5, 1),
        buttons: tvision::event::MB_LEFT,
        double: false,
        mods: Mods::NONE,
        wheel: 0,
    };
    t.app.put_event(Event::MouseDown(mouse));
    t.app.put_event(Event::MouseUp(mouse));
    t.pump();
    let cursor = |t: &T| t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor.cursor();
    assert_eq!(cursor(&t), Pos::new(0, width));
    t.key(KeyEvent::new(Key::Right, Mods::SHIFT));
    assert_eq!(cursor(&t), Pos::new(0, width + 3));
    let editor = &t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor;
    assert_eq!(editor.selection(), Some((Pos::new(0, width), Pos::new(0, width + 3))));
    t.key(kb::key(Key::Up));
    assert_eq!(cursor(&t), Pos::new(0, 6));
}

#[test]
fn wrap_setting_updates_open_and_new_editors_in_80_by_24() {
    let mut t = T::compact("wrap_setting");
    let source = format!("head{}\t界end_marker\nnext_line\n", "x".repeat(145));
    let open = |t: &mut T, name| {
        let path = t.dir.join(name);
        std::fs::write(&path, &source).unwrap();
        t.ide.open_file(&mut t.app, &path, None).unwrap()
    };
    let first = open(&mut t, "first.txt");
    let second = open(&mut t, "second.txt");
    t.pump();
    assert!(t.screen().contains("end_marker"));
    let from = Pos::new(0, 3);
    let to = Pos::new(0, 10);
    for id in [first, second] {
        t.app.find_mut::<CodeWindow>(id).unwrap().editor_mut().fe.editor.set_select(from, to);
    }
    let toggle = |t: &mut T| {
        t.app.put_event(Event::command_event(CM_OPTIONS));
        t.app.put_event(Event::KeyDown(KeyEvent::new(Key::PgUp, Mods::CTRL)));
        for _ in 0..6 {
            t.app.put_event(Event::KeyDown(kb::key(Key::Down)));
        }
        t.app.put_event(Event::KeyDown(kb::key(Key::Char(' '))));
        t.app.put_event(Event::KeyDown(kb::ENTER));
        t.pump();
    };
    toggle(&mut t);
    assert!(!t.ide.cfg.wrap_lines);
    for id in [first, second] {
        let ed = &t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor;
        assert!(ed.h_scroll.is_some());
        assert_eq!(ed.selection(), Some((from, to)));
        assert_eq!(ed.cursor(), to);
        assert_eq!(ed.text(), source);
        assert!(!ed.modified);
    }

    let third = open(&mut t, "third.txt");
    t.pump();
    assert!(!t.screen().contains("end_marker"));
    let window = t.app.find::<CodeWindow>(third).unwrap();
    let bar_id = window.editor().fe.editor.h_scroll.unwrap();
    let bar = t.app.find::<ScrollBar>(bar_id).unwrap();
    assert!(bar.vs.is_visible());
    let pos = t.app.desktop().group.vs.origin + window.vs().origin + bar.vs.origin + Point::new(bar.vs.size.x - 1, 0);
    let mouse = MouseEvent { pos, buttons: tvision::event::MB_LEFT, double: false, mods: Mods::NONE, wheel: 0 };
    t.app.put_event(Event::MouseDown(mouse));
    t.app.put_event(Event::MouseUp(mouse));
    t.pump();
    assert_eq!(t.app.find::<CodeWindow>(third).unwrap().editor().fe.editor.delta.x, 1);
    t.key(kb::key(Key::End));
    assert!(t.app.find::<CodeWindow>(third).unwrap().editor().fe.editor.delta.x > 1);
    assert!(t.screen().contains("end_marker"));

    toggle(&mut t);
    assert!(t.ide.cfg.wrap_lines);
    assert!(!t.app.find::<ScrollBar>(bar_id).unwrap().vs.is_visible());
    for id in [first, second, third] {
        let ed = &t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor;
        assert!(ed.h_scroll.is_none());
        assert_eq!(ed.delta.x, 0);
        assert_eq!(ed.text(), source);
    }
}

#[test]
fn tab_options_apply_to_open_and_new_editors_without_touching_text() {
    let mut t = T::new("tab_options");
    let path = t.dir.join("src/tabs.txt");
    let original = "界x\n\tline\n";
    std::fs::write(&path, original).unwrap();
    let id = t.ide.open_file(&mut t.app, &path, None).unwrap();
    t.app.find_mut::<CodeWindow>(id).unwrap().goto(1, 2);
    t.key(kb::key(Key::Tab));
    let editor = |t: &T| t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor.text();
    assert!(editor(&t).starts_with("界  x\n\tline"));
    t.cmd(cm::UNDO);
    let before = editor(&t);
    let ed = &t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor;
    let revision = ed.revision();
    let modified = ed.modified;
    assert_eq!(ed.col_to_x(1, 1), 4);

    t.app.put_event(Event::command_event(CM_OPTIONS));
    let keys = [KeyEvent::new(Key::PgUp, Mods::CTRL)].into_iter().chain(std::iter::repeat_n(kb::key(Key::Down), 5)).chain([
        kb::key(Key::Char(' ')),
        kb::key(Key::Tab),
        kb::key(Key::Up),
        kb::key(Key::Up),
        kb::ENTER,
    ]);
    for key in keys {
        t.app.put_event(Event::KeyDown(key));
    }
    t.pump();
    assert_eq!(t.ide.cfg.tab_width, 6);
    assert!(!t.ide.cfg.tab_to_spaces);
    let ed = &t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor;
    assert_eq!(ed.col_to_x(1, 1), 6);
    assert_eq!(ed.revision(), revision);
    assert_eq!(ed.modified, modified);
    assert_eq!(ed.text(), before);
    assert_eq!(std::fs::read_to_string(path).unwrap(), original);

    t.app.find_mut::<CodeWindow>(id).unwrap().goto(1, 2);
    t.key(kb::key(Key::Tab));
    assert!(editor(&t).starts_with("界\tx\n\tline"));
    let new = t.ide.open_file(&mut t.app, std::path::Path::new(""), None).unwrap();
    t.key(kb::key(Key::Tab));
    let ed = &t.app.find::<CodeWindow>(new).unwrap().editor().fe.editor;
    assert_eq!(ed.tab_width(), 6);
    assert_eq!(ed.text(), "\t");
}

#[test]
fn tab_to_spaces_uses_configured_screen_columns() {
    let mut t = T::new("tab_screen_columns");
    t.ide.cfg.tab_width = 5;
    let path = t.dir.join("src/columns.txt");
    std::fs::write(&path, "\t界x\n").unwrap();
    let id = t.ide.open_file(&mut t.app, &path, None).unwrap();
    t.app.find_mut::<CodeWindow>(id).unwrap().goto(1, 3);
    t.key(kb::key(Key::Tab));
    let ed = &t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor;
    assert_eq!(ed.line(0), "\t界   x");
    assert_eq!(ed.col_to_x(0, ed.cursor().col), 10);
}

#[test]
fn matching_bracket_highlight() {
    let mut t = T::new("pair");
    let f = t.dir.join("src").join("pair.rs");
    std::fs::write(
        &f,
        "fn f(a: u8) {}
let zz = 1;
",
    )
    .unwrap();
    // Курсор перед `(` (строка 1, столбец 5).
    let id = t.ide.open_file(&mut t.app, &f, Some((1, 5))).unwrap();
    t.pump();
    let text = t.screen();
    let y = text.lines().position(|r| r.contains("fn f(a: u8)")).unwrap();
    let x = text.lines().nth(y).unwrap().chars().collect::<Vec<_>>().windows(4).position(|w| w.iter().collect::<String>() == "fn f").unwrap();
    let at = |t: &T, dx: usize| t.app.screen().get(x + dx, y).attr;
    let (open, close, inner) = (4, 10, 7);
    assert_eq!(at(&t, open), at(&t, close), "обе скобки пары — одним цветом");
    assert_ne!(at(&t, open), at(&t, inner), "скобки выделяются среди текста");
    assert!(t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor.selection().is_none());
    let paired = at(&t, close);
    // Курсор на второй строке, не у скобки — `)` обычного цвета.
    t.key(kb::key(Key::Down));
    assert_ne!(at(&t, close), paired);
}

#[test]
fn rustfmt_on_save() {
    if std::process::Command::new("rustfmt").arg("--version").output().is_err() {
        return;
    }
    let mut t = T::new("fmt");
    let f = t.dir.join("src").join("messy.rs");
    std::fs::write(&f, "pub fn  add(a:i32,b:i32)->i32{a+b}\n").unwrap();
    let id = t.ide.open_file(&mut t.app, &f, None).unwrap();
    t.pump();
    // Правка и F2: файл сохраняется уже отформатированным.
    t.app.find_mut::<CodeWindow>(id).unwrap().goto(1, 37);
    t.keys(&[KeyEvent::new(Key::Enter, Mods::NONE)]);
    let typed = t.typed("pub fn  sub(a:i32,b:i32)->i32{a-b}");
    t.keys(&typed);
    t.key(kb::F2);
    let want = "pub fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\npub fn sub(a: i32, b: i32) -> i32 {\n    a - b\n}\n";
    assert_eq!(std::fs::read_to_string(&f).unwrap(), want);
    let w = t.app.find::<CodeWindow>(id).unwrap();
    assert!(!w.editor().fe.editor.modified);
    assert_eq!(w.editor().fe.editor.line(3), "pub fn sub(a: i32, b: i32) -> i32 {");
    // Ошибка синтаксиса: сохраняется как есть, rustfmt пишет, где ошибка.
    t.app.find_mut::<CodeWindow>(id).unwrap().goto(1, 1);
    let typed = t.typed("fn broken( {");
    t.keys(&typed);
    t.key(kb::F2);
    assert!(std::fs::read_to_string(&f).unwrap().starts_with("fn broken( {pub fn add"));
    let m = t.app.find::<ride::toolwins::MessagesWindow>(t.ide.messages.unwrap()).unwrap();
    assert!(m.entries.iter().any(|e| e.text.contains("rustfmt: src/messy.rs не отформатирован")), "{:?}", m.entries);
    assert!(m.entries.iter().any(|e| e.loc.as_ref().map(|l| l.0.ends_with("messy.rs")).unwrap_or(false)));
}

#[test]
fn saving_can_skip_a_slow_formatter_from_the_ui() {
    skip_slow_formatter("fmt_skip_save", cm::SAVE);
}

#[test]
fn closing_can_skip_a_slow_formatter_and_save_the_document() {
    skip_slow_formatter("fmt_skip_close", cm::CLOSE);
}

fn skip_slow_formatter(name: &str, command: u16) {
    let answers = std::rc::Rc::new(std::cell::RefCell::new(std::collections::VecDeque::new()));
    let before_read: BeforeRead = Default::default();
    let mut inner = HeadlessBackend::new(120, 40);
    inner.esc_budget = 0;
    let mut t =
        T::with_backend(name, Box::new(Answering { inner, answers: answers.clone(), before_read: Some(before_read.clone()), answer_when: None }));
    let src = t.dir.join("src");
    let file = src.join("draft.rs");
    std::fs::write(&file, "").unwrap();
    let id = t.ide.open_file(&mut t.app, &file, None).unwrap();
    let cmd = if cfg!(windows) {
        std::fs::write(src.join("slow.cmd"), "@powershell -NoProfile -Command Start-Sleep -Seconds 8\r\n").unwrap();
        "cmd /D /C slow.cmd"
    } else {
        std::fs::write(src.join("slow.sh"), "sleep 8\n").unwrap();
        "sh slow.sh"
    };
    let text = "fn  main() {}\n";
    let editor = t.app.find_mut::<CodeWindow>(id).unwrap().editor_mut();
    editor.fe.editor.insert_text(text, false);
    editor.fmt_cmd = Some(cmd.into());
    *before_read.borrow_mut() = Some(Box::new(|frame| {
        assert!(frame.unwrap().to_text().contains("Пропустить форматирование"));
    }));
    answers.borrow_mut().push_back(kb::key(Key::Esc));
    if command == cm::CLOSE {
        answers.borrow_mut().push_back(kb::ENTER);
    }
    let started = std::time::Instant::now();
    t.cmd(command);
    assert!(started.elapsed() < std::time::Duration::from_secs(3));
    assert!(before_read.borrow().is_none());
    assert_eq!(std::fs::read_to_string(file).unwrap().trim_end(), text.trim_end());
    if command == cm::CLOSE {
        assert!(t.app.find::<CodeWindow>(id).is_none());
    } else {
        assert!(!t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor.modified);
    }
}

/// «Новый проект»: каталог с Cargo.toml и main.rs; main.rs открыт слева,
/// дерево проекта — у правого края, сборка и запуск доступны.
#[test]
fn new_project_opens_main_rs() {
    let mut t = T::new("newproj");
    t.app.put_event(Event::command_event(CM_NEW_PROJECT));
    // Имя в фокусе и выделено: набор заменяет его.
    for c in "plain".chars() {
        t.app.put_event(Event::KeyDown(KeyEvent::new(Key::Char(c), Mods::NONE)));
    }
    t.app.put_event(Event::KeyDown(kb::ENTER));
    t.pump();

    let p = t.ide.project.clone().expect("проект создан");
    assert_eq!(p.name, "plain");
    assert_eq!(p.dir, t.dir.parent().unwrap().join("plain"));
    assert!(p.file().is_file());
    let cargo = std::fs::read_to_string(p.dir.join("Cargo.toml")).unwrap();
    assert!(!cargo.contains("tvision"), "{}", cargo);

    let s = t.screen();
    assert!(s.contains("Проект") && s.contains("Сообщения") && s.contains("main.rs"), "{}", s);
    // Дерево проекта — у правого края, редактор main.rs — слева от него.
    let desk = t.app.desktop().group.vs.size;
    let pb = t.app.group.view(t.ide.project_win.unwrap()).unwrap().vs().bounds();
    assert_eq!(pb.b.x, desk.x, "проект справа: {:?}", pb);
    let main = p.dir.join("src").join("main.rs");
    let ed = Ide::windows::<CodeWindow>(&t.app).into_iter().find(|&id| t.app.find::<CodeWindow>(id).unwrap().path() == main).expect("main.rs открыт");
    let eb = t.app.group.view(ed).unwrap().vs().bounds();
    assert_eq!((eb.a.x, eb.b.x), (0, pb.a.x), "редактор — от левого края до дерева проекта");
    assert!(t.app.command_enabled(CM_BUILD) && t.app.command_enabled(CM_RUN));
}
/// `ride КАТАЛОГ`: в каталоге исходники Rust (Cargo.toml), а файла
/// проекта нет — среда создаёт `.ride/project.yaml` и открывает проект;
/// второй запуск открывает уже созданный проект. Каталог без Cargo.toml — сообщение.
#[test]
fn startup_with_cargo_dir_creates_rust_project() {
    let base = std::env::temp_dir().join(format!("ride_ui_adopt_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let dir = base.join("tool");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"tool\"\nversion = \"0.1.0\"\nedition = \"2021\"\n").unwrap();
    std::fs::write(dir.join("src/main.rs"), "fn main() {}\n").unwrap();
    let empty = base.join("empty");
    std::fs::create_dir_all(&empty).unwrap();

    let run = |args: Vec<String>| {
        let mut b = HeadlessBackend::new(120, 40);
        b.esc_budget = 0;
        let mut app = Program::new(Box::new(b), Some(menu_bar()), Some(status_line()));
        let mut ide = Ide::new(Config { language: tvision::locale::Language::Ru, lsp_enabled: false, ..Config::default() }, true);
        ide.startup(&mut app, args);
        app.pump(&mut ide);
        app.pump(&mut ide);
        (app, ide)
    };

    let (mut app, mut ide) = run(vec![dir.display().to_string()]);
    let p = ide.project.clone().expect("проект открыт");
    assert_eq!(p.name, "tool");
    assert!(dir.join(".ride/project.yaml").is_file());
    let s = app.screen_text();
    assert!(s.contains("Открыт проект tool"), "{}", s);
    assert!(Ide::windows::<CodeWindow>(&app).iter().any(|&id| app.find::<CodeWindow>(id).unwrap().path() == dir.join("src/main.rs")));
    ide.shutdown(&mut app);

    // Второй запуск — тот же проект, новый не создаётся.
    let (mut app, mut ide) = run(vec![dir.display().to_string()]);
    assert_eq!(ide.project.as_ref().map(|p| p.file()), Some(dir.join(".ride").join("project.yaml")));
    ide.shutdown(&mut app);

    // Не исходники Rust — только сообщение.
    let (app, ide) = run(vec![empty.display().to_string()]);
    assert!(ide.project.is_none());
    assert!(app.screen_text().contains("Это не исходники Rust"), "{}", app.screen_text());
    assert!(std::fs::read_dir(&empty).unwrap().next().is_none(), "в каталоге ничего не создано");
    let _ = std::fs::remove_dir_all(&base);
}

/// Справка разбирается целиком (строка, начатая с «.», — команда справки;
/// ошибка в ней подменила бы всю справку заглушкой).
#[test]
fn help_file_parses() {
    let h = tvision::HelpFile::parse(ride::ide::HELP_SOURCE).expect("справка разбирается");
    let _ = h;
}

/// Ни у одного окна среды нет тени: инструменты, редактор кода, справка;
/// диалоги и сообщения строятся без тени.
#[test]
fn windows_have_no_shadow() {
    let mut t = T::new("shadow");
    let main = t.dir.join("src").join("main.rs");
    t.ide.open_file(&mut t.app, &main, None).unwrap();
    t.app.put_event(Event::KeyDown(kb::F1));
    t.pump();
    let ids: Vec<ViewId> = t.app.desktop().group.children.iter().map(|c| c.vs().id).collect();
    assert!(ids.len() >= 4, "окна: {}", ids.len());
    for id in ids {
        let v = t.app.group.view(id).unwrap();
        assert_eq!(v.vs().state & sf::SHADOW, 0, "у окна {} тень", v.as_window().map(|w| w.title.clone()).unwrap_or_default());
    }
    let d = ride::dialogs::build_message_box(Rect::new(0, 0, 40, 9), "x", mf::OK_BUTTON);
    assert_eq!(d.win.group.vs.state & sf::SHADOW, 0);
    assert_eq!(ride::dialogs::flat(Dialog::centered(30, 8, "x")).win.group.vs.state & sf::SHADOW, 0);
}

/// `ride КАТАЛОГ` с workspace (без своего пакета): в дереве проекта —
/// участники по `members` (с шаблонами, без `exclude`), у каждого src и
/// Cargo.toml; в редакторе — main.rs первого участника, где он есть.
#[test]
fn workspace_members_in_project_tree() {
    let base = std::env::temp_dir().join(format!("ride_ui_ws_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let ws = base.join("ws");
    for (rel, name, file) in [("crates/app", "ws-app", "main.rs"), ("crates/core", "ws-core", "lib.rs"), ("crates/skip", "ws-skip", "lib.rs")] {
        let d = ws.join(rel);
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::write(d.join("Cargo.toml"), format!("[package]\nname = \"{}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n", name)).unwrap();
        std::fs::write(d.join("src").join(file), "fn main() {}\n").unwrap();
    }
    std::fs::create_dir_all(ws.join("src/nested")).unwrap();
    std::fs::write(ws.join("src/nested/item.rs"), "").unwrap();
    std::fs::write(ws.join("build.rs"), "fn main() {}\n").unwrap();
    std::fs::create_dir_all(ws.join("crates/app/tests")).unwrap();
    std::fs::write(ws.join("crates/app/tests/it.rs"), "#[test]\nfn t() {}\n").unwrap();
    std::fs::write(ws.join("Cargo.toml"), "[workspace]\nresolver = \"2\"\nmembers = [\"crates/*\"]\nexclude = [\"crates/skip\"]\n").unwrap();

    let mut b = HeadlessBackend::new(120, 40);
    b.esc_budget = 0;
    let mut app = Program::new(Box::new(b), Some(menu_bar()), Some(status_line()));
    let mut ide = Ide::new(Config { language: tvision::locale::Language::Ru, lsp_enabled: false, ..Config::default() }, true);
    ide.startup(&mut app, vec![ws.display().to_string()]);
    app.pump(&mut ide);
    app.pump(&mut ide);
    let s = app.screen_text();
    assert!(s.contains("📁 ws-app") && s.contains("📁 ws-core"), "участники в дереве:\n{}", s);
    assert!(!s.contains("ws-skip"), "exclude:\n{}", s);
    for label in ["📁 src", "🦀 build.rs", "📄 Cargo.toml"] {
        assert!(s.contains(label), "нет {label}:\n{s}");
    }
    assert!(s.find("📁 ws-core").unwrap() < s.find("🦀 build.rs").unwrap(), "{}", s);
    assert!(!s.contains("📁 nested") && !s.contains("🦀 item.rs"), "{s}");

    let project_id = Ide::windows::<ProjectWindow>(&app)[0];
    let project_window = app.find_mut::<ProjectWindow>(project_id).unwrap();
    let tree = project_window.win.group.find_mut::<TreeView>(project_window.tree_id).unwrap();
    tree.for_each(|path, node| {
        if node.data.starts_with("dir:") {
            assert!(!node.expanded, "{}", node.text);
        }
        if path == [0] {
            assert!(node.expanded);
        }
    });
    tree.expand(&[0, 0]);
    app.pump(&mut ide);
    let s = app.screen_text();
    assert!(s.contains("📁 nested") && !s.contains("🦀 item.rs"), "{s}");
    let main = ws.join("crates/app/src/main.rs");
    assert!(
        Ide::windows::<CodeWindow>(&app).iter().any(|&id| ride::ide::same_file(&app.find::<CodeWindow>(id).unwrap().path(), &main)),
        "открыт main.rs первого участника"
    );
    ide.shutdown(&mut app);
    let _ = std::fs::remove_dir_all(&base);
}

/// Скобки в редакторе кода: пара при вводе, перешагивание своей
/// закрывающей, Backspace в пустой паре, Enter в {}, обёртка выделения;
/// перед словом, в строке и в комментарии — без пары; выключается настройкой.
#[test]
fn editor_auto_closes_brackets() {
    let mut t = T::new("brackets");
    let f = t.dir.join("src").join("b.rs");
    std::fs::write(&f, "").unwrap();
    let id = t.ide.open_file(&mut t.app, &f, None).unwrap();
    t.app.focus(id);
    t.pump();
    let text = |t: &T| t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor.text();
    let cur = |t: &T| t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor.cursor();
    let typed = |t: &mut T, s: &str| {
        for c in s.chars() {
            let k = if c == '\n' { KeyEvent::new(Key::Enter, Mods::NONE) } else { KeyEvent::new(Key::Char(c), Mods::NONE) };
            t.key(k);
        }
    };

    // Пара, набор внутри, перешагивание закрывающей.
    typed(&mut t, "fn f(");
    assert_eq!(text(&t), "fn f()");
    assert_eq!(cur(&t).col, 5);
    typed(&mut t, "x: [u8; 2]) ");
    assert_eq!(text(&t), "fn f(x: [u8; 2]) ", "] и ) перешагнули вставленные");
    // Enter внутри {} — по строкам с отступом.
    typed(&mut t, "{\n");
    assert_eq!(text(&t), "fn f(x: [u8; 2]) {\n    \n}");
    assert_eq!((cur(&t).line, cur(&t).col), (1, 4));
    // Backspace в пустой паре — обе.
    typed(&mut t, "g(");
    assert_eq!(text(&t), "fn f(x: [u8; 2]) {\n    g()\n}");
    t.key(KeyEvent::new(Key::Backspace, Mods::NONE));
    assert_eq!(text(&t), "fn f(x: [u8; 2]) {\n    g\n}");
    // Перед словом — без пары; в строке и в комментарии — тоже.
    t.key(KeyEvent::new(Key::Home, Mods::NONE));
    t.key(KeyEvent::new(Key::End, Mods::NONE));
    typed(&mut t, " \"a(\" // b(");
    assert_eq!(t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor.line(1), "    g \"a(\" // b(");
    t.key(KeyEvent::new(Key::Home, Mods::NONE));
    t.key(KeyEvent::new(Key::Right, Mods::NONE));
    t.key(KeyEvent::new(Key::Right, Mods::NONE));
    t.key(KeyEvent::new(Key::Right, Mods::NONE));
    t.key(KeyEvent::new(Key::Right, Mods::NONE));
    typed(&mut t, "(");
    assert_eq!(t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor.line(1), "    (g \"a(\" // b(", "перед словом — одна скобка");
    // Закрывающая, которую никто не вставлял, — обычный ввод.
    t.key(KeyEvent::new(Key::End, Mods::NONE));
    typed(&mut t, ")");
    assert!(t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor.line(1).ends_with("b()"));
    // Выделение — в скобки.
    {
        let w = t.app.find_mut::<CodeWindow>(id).unwrap();
        let e = &mut w.editor_mut().fe.editor;
        e.set_select(tvision::Pos::new(0, 3), tvision::Pos::new(0, 4));
    }
    typed(&mut t, "[");
    assert!(text(&t).starts_with("fn [f](x"), "{}", text(&t));
    // Кавычки: пара, перешагивание, Backspace в пустых; после слова — нет
    // (кроме r"…" в Rust); между двумя строками Backspace стирает одну.
    t.key(KeyEvent::new(Key::End, Mods::CTRL));
    typed(&mut t, "\nlet s = \"ab\";");
    let last = |t: &T| {
        let e = &t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor;
        e.line(e.line_count() - 1)
    };
    assert_eq!(last(&t), "let s = \"ab\";", "закрывающая кавычка перешагнула вставленную");
    typed(&mut t, " f(\"");
    assert_eq!(last(&t), "let s = \"ab\"; f(\"\")");
    t.key(KeyEvent::new(Key::Backspace, Mods::NONE));
    assert_eq!(last(&t), "let s = \"ab\"; f()");
    typed(&mut t, "r\"");
    assert_eq!(last(&t), "let s = \"ab\"; f(r\"\")", "r\"…\" — пара");
    t.key(KeyEvent::new(Key::End, Mods::NONE));
    typed(&mut t, " x\"");
    assert_eq!(last(&t), "let s = \"ab\"; f(r\"\") x\"", "после слова — одна кавычка");
    // «"a"|"b"»: Backspace стирает только закрывающую первой строки.
    typed(&mut t, "\n");
    {
        let w = t.app.find_mut::<CodeWindow>(id).unwrap();
        w.editor_mut().fe.editor.insert_text("\"a\"\"b\"", false);
        let l = w.editor().fe.editor.cursor().line;
        w.editor_mut().fe.editor.set_select(tvision::Pos::new(l, 3), tvision::Pos::new(l, 3));
    }
    t.key(KeyEvent::new(Key::Backspace, Mods::NONE));
    assert_eq!(last(&t), "\"a\"b\"");
    // Выключено настройкой — только то, что набрано.
    t.app.find_mut::<CodeWindow>(id).unwrap().editor_mut().auto_close = false;
    t.key(KeyEvent::new(Key::End, Mods::CTRL));
    typed(&mut t, "\n(");
    assert!(text(&t).ends_with("\"a\"b\"\n("), "{:?}", text(&t));
}

/// Без сервера LSP подсказки при наборе — из словаря проекта: имена из
/// файлов .rs и открытого текста, модули (имена файлов), крейты из
/// Cargo.toml.
#[test]
fn completion_from_project_words_without_lsp() {
    let mut t = T::new("words");
    std::fs::write(t.dir.join("src").join("netcode.rs"), "pub fn send_packet_now() {}\n").unwrap();
    let f = t.dir.join("src").join("w.rs");
    std::fs::write(&f, "fn local_counter_value() {}\n").unwrap();
    let id = t.ide.open_file(&mut t.app, &f, None).unwrap();
    t.app.focus(id);
    t.pump();
    let ed = |t: &T| t.app.find::<CodeWindow>(id).unwrap().editor().completion.clone();
    t.key(KeyEvent::new(Key::End, Mods::CTRL));
    for c in "send".chars() {
        t.key(KeyEvent::new(Key::Char(c), Mods::NONE));
    }
    let c = ed(&t).expect("список из файлов проекта");
    let labels: Vec<String> = c.shown.iter().map(|&i| c.items[i].label.clone()).collect();
    assert!(labels.iter().any(|label| label == "send_packet_now"), "{:?}", labels);
    t.key(KeyEvent::new(Key::Esc, Mods::NONE));
    t.key(KeyEvent::new(Key::Char(' '), Mods::NONE));
    for c in "netc".chars() {
        t.key(KeyEvent::new(Key::Char(c), Mods::NONE));
    }
    let c = ed(&t).expect("модуль");
    assert_eq!(c.items[c.shown[0]].label, "netcode");
    assert_eq!(c.items[c.shown[0]].kind, 9);
    t.key(KeyEvent::new(Key::Tab, Mods::NONE));
    assert!(t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor.text().ends_with("send netcode"));
    // Имя из открытого текста.
    t.key(KeyEvent::new(Key::Char(' '), Mods::NONE));
    for c in "local_c".chars() {
        t.key(KeyEvent::new(Key::Char(c), Mods::NONE));
    }
    let c = ed(&t).expect("из открытого текста");
    assert_eq!(c.items[c.shown[0]].label, "local_counter_value");
}

#[test]
fn editor_pairs_keep_cursor_inside_and_paste_is_literal() {
    let mut t = T::new("literal_paste");
    let f = t.dir.join("src/paste.rs");
    std::fs::write(&f, "").unwrap();
    let id = t.ide.open_file(&mut t.app, &f, None).unwrap();
    t.app.focus(id);
    t.pump();
    for (open, close) in [('(', ')'), ('[', ']'), ('{', '}'), ('"', '"')] {
        t.cmd(cm::SELECT_ALL);
        t.cmd(cm::CLEAR);
        t.key(KeyEvent::new(Key::Char(open), Mods::NONE));
        let e = &t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor;
        assert_eq!(e.text(), format!("{open}{close}"));
        assert_eq!(e.cursor(), Pos::new(0, 1));
        t.key(KeyEvent::new(Key::Char('x'), Mods::NONE));
        assert_eq!(t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor.text(), format!("{open}x{close}"));
    }
    let pasted = "foo(\n\t[{'\"";
    for method in 0..3 {
        t.cmd(cm::SELECT_ALL);
        t.app.ctx.clipboard.set(pasted);
        match method {
            0 => t.cmd(cm::PASTE),
            1 => t.key(KeyEvent::new(Key::Char('v'), Mods::CTRL)),
            _ => t.key(KeyEvent::new(Key::Ins, Mods::SHIFT)),
        }
        let e = &t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor;
        assert_eq!(e.text(), pasted);
        assert_eq!(e.cursor(), Pos::new(1, 5));
    }
}

/// Файл изменили на диске вне редактора: без несохранённых правок он
/// перечитывается сам (Ctrl+Z возвращает прежний текст), с правками —
/// среда спрашивает; собственное сохранение тревоги не поднимает.
#[test]
fn external_file_changes_are_noticed() {
    let mut t = T::new("disk");
    let f = t.dir.join("src").join("ext.rs");
    std::fs::write(&f, "fn a() {}\n").unwrap();
    let id = t.ide.open_file(&mut t.app, &f, None).unwrap();
    t.pump();
    let text = |t: &T| t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor.text();
    let modified = |t: &T| t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor.modified;
    let said = |t: &T, what: &str| {
        let m = t.app.find::<ride::toolwins::MessagesWindow>(t.ide.messages.unwrap()).unwrap();
        m.entries.iter().filter(|e| e.text.contains(what)).count()
    };

    // Правок нет — файл перечитывается без вопросов.
    std::fs::write(&f, "fn a() {}\nfn b() {}\n").unwrap();
    t.ide.check_disk(&mut t.app, true);
    assert_eq!(text(&t).trim_end(), "fn a() {}\nfn b() {}");
    assert!(!modified(&t));
    assert_eq!(said(&t, "перечитан с диска"), 1);
    assert!(t.app.toasts().iter().any(|n| n.title == "Файл перечитан с диска" && n.text.contains("ext.rs")));
    t.key(kb::ctrl('Z'));
    assert_eq!(text(&t).trim_end(), "fn a() {}");

    // Своё сохранение (F2) — не внешнее изменение, даже если сразу после него
    // набрать текст (раньше проверки, которая обновила бы отпечаток файла).
    t.key(kb::F2);
    assert!(!modified(&t));
    let typed = t.typed("// после F2\n");
    t.app.find_mut::<CodeWindow>(id).unwrap().goto(1, 1);
    t.keys(&typed);
    // «Да» в очереди перечитало бы файл, если бы среда ошибочно спросила.
    t.app.put_event(Event::command_event(cm::YES));
    t.ide.check_disk(&mut t.app, true);
    t.pump();
    assert!(text(&t).starts_with("// после F2"), "{}", text(&t));
    assert_eq!(said(&t, "перечитан с диска"), 1);
    t.key(kb::F2);

    // Есть правки и ответ «Нет» — правки остаются, повторно не спрашивает.
    let typed = t.typed("// моё\n");
    t.app.find_mut::<CodeWindow>(id).unwrap().goto(1, 1);
    t.keys(&typed);
    std::fs::write(&f, "fn changed_outside() {}\n").unwrap();
    t.app.put_event(Event::command_event(cm::NO));
    t.ide.check_disk(&mut t.app, true);
    assert!(text(&t).starts_with("// моё"), "{}", text(&t));
    assert!(modified(&t));
    t.ide.check_disk(&mut t.app, true);
    assert!(text(&t).starts_with("// моё"));

    // Ещё одно внешнее изменение и ответ «Да» — текст с диска.
    std::fs::write(&f, "fn changed_again_outside() {}\n").unwrap();
    t.app.put_event(Event::command_event(cm::YES));
    t.ide.check_disk(&mut t.app, true);
    assert_eq!(text(&t).trim_end(), "fn changed_again_outside() {}");
    assert!(!modified(&t));

    // Файл удалили — текст остаётся и помечен изменённым, F2 вернёт файл.
    std::fs::remove_file(&f).unwrap();
    t.ide.check_disk(&mut t.app, true);
    assert!(modified(&t));
    assert_eq!(said(&t, "удалён с диска"), 1);
    t.ide.check_disk(&mut t.app, true);
    assert_eq!(said(&t, "удалён с диска"), 1);
    t.key(kb::F2);
    assert_eq!(std::fs::read_to_string(&f).unwrap().trim_end(), "fn changed_again_outside() {}");
}

/// F7 — тест под курсором, Shift+F7 — повтор: настоящий `cargo test` на
/// маленьком проекте. Упавший тест — ошибка с местом паники (F8 ведёт к
/// ней), итог — числа тестов, а не ошибок компилятора.
#[test]
fn test_under_cursor_runs_and_reports_failures() {
    let base = std::env::temp_dir().join(format!("ride_ui_tests_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let p = Project::create(&base, "demo").unwrap();
    let main = p.dir.join("src").join("main.rs");
    let src = "fn main() {}\n\nfn double(x: i32) -> i32 {\n    x * 2\n}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn doubles() {\n        assert_eq!(double(2), 4);\n    }\n\n    #[test]\n    fn fails() {\n        assert_eq!(double(2), 5);\n    }\n}\n";
    std::fs::write(&main, src).unwrap();
    let mut b = HeadlessBackend::new(120, 40);
    b.esc_budget = 0;
    let mut app = Program::new(Box::new(b), Some(menu_bar()), Some(status_line()));
    let mut ide = Ide::new(Config { language: tvision::locale::Language::Ru, lsp_enabled: false, ..Config::default() }, true);
    ide.startup(&mut app, vec![p.file().display().to_string()]);
    app.pump(&mut ide);
    let mut t = T { app, ide, dir: p.dir.clone() };
    let id = t.ide.open_file(&mut t.app, &main, None).unwrap();
    t.pump();
    let msgs = |t: &T| t.app.find::<ride::toolwins::MessagesWindow>(t.ide.messages.unwrap()).unwrap().entries.clone();
    let run = |t: &mut T, key: KeyEvent| {
        t.app.focus(id);
        t.key(key);
        let t0 = std::time::Instant::now();
        while t.ide.job.is_some() || !msgs(t).iter().any(|e| e.text.starts_with("— Тесты:")) {
            assert!(t0.elapsed().as_secs() < 240, "cargo test не завершился");
            std::thread::sleep(std::time::Duration::from_millis(50));
            t.pump();
        }
        t.pump();
    };
    let summary = |t: &T| msgs(t).iter().rev().find(|e| e.text.starts_with("— Тесты:")).map(|e| e.text.clone()).unwrap_or_default();

    // Курсор в упавшем тесте — запускается он один.
    t.app.find_mut::<CodeWindow>(id).unwrap().goto(18, 9);
    run(&mut t, kb::f(7));
    let m = msgs(&t);
    assert!(m.iter().any(|e| e.text == "— Запуск: тест tests::fails"), "{:?}", m);
    // Итог — и всплывающим уведомлением (окно сообщений может быть закрыто).
    let toast = t.app.toasts().last().cloned().expect("уведомление об итоге тестов");
    assert_eq!((toast.level, toast.title.as_str()), (ToastLevel::Error, "Тесты"));
    assert!(toast.text.contains("упало 1"), "{}; {:?}", toast.text, m);
    assert!(summary(&t).contains("с ошибками") && summary(&t).contains("прошло 0, упало 1, пропущено 0"), "{}", summary(&t));
    let panic = m.iter().find(|e| e.text.contains("panicked at")).expect("строка паники");
    assert_eq!(panic.kind, ride::toolwins::MsgKind::Error);
    let (file, line, _) = panic.loc.clone().expect("место паники");
    assert_eq!((file.replace('\\', "/").as_str(), line), ("src/main.rs", 18));
    assert!(m.iter().any(|e| e.text == "test tests::fails ... FAILED" && e.kind == ride::toolwins::MsgKind::Error));
    // F8 — к месту паники.
    t.cmd(CM_NEXT_ERR);
    let cur = Ide::current_window(&t.app).and_then(|w| t.app.find::<CodeWindow>(w)).map(|w| (w.path(), w.editor().fe.editor.cursor().line));
    assert_eq!(cur, Some((main.clone(), 17)));

    // Курсор в модуле вне функций — все тесты модуля.
    t.app.find_mut::<CodeWindow>(id).unwrap().goto(10, 1);
    run(&mut t, kb::f(7));
    assert!(msgs(&t).iter().any(|e| e.text == "— Запуск: тесты модуля tests"), "{:?}", msgs(&t));
    assert!(summary(&t).contains("прошло 1, упало 1"), "{}", summary(&t));

    // Shift+F7 — тот же запуск ещё раз (курсор уже в другом месте).
    t.app.find_mut::<CodeWindow>(id).unwrap().goto(1, 1);
    run(&mut t, kb::shift_f(7));
    assert!(msgs(&t).iter().any(|e| e.text == "— Запуск: тесты модуля tests"), "{:?}", msgs(&t));

    // Исправили тест — все тесты проходят.
    std::fs::write(&main, src.replace("double(2), 5", "double(2), 4")).unwrap();
    t.ide.check_disk(&mut t.app, true);
    t.cmd(CM_TEST);
    let t0 = std::time::Instant::now();
    while t.ide.job.is_some() {
        assert!(t0.elapsed().as_secs() < 240);
        std::thread::sleep(std::time::Duration::from_millis(50));
        t.pump();
    }
    t.pump();
    assert!(summary(&t).contains("успешно") && summary(&t).contains("прошло 2, упало 0"), "{}", summary(&t));
    let _ = t.dir;
    let _ = std::fs::remove_dir_all(&base);
}

/// Ctrl+P — перейти к файлу: набор фильтрует список (имя файла важнее
/// пути), Enter открывает файл.
#[test]
fn goto_file_filters_by_typing() {
    let mut t = T::new("gotofile");
    t.app.put_event(Event::KeyDown(kb::ctrl('P')));
    let cargo = t.dir.join("Cargo.toml");
    let open = |t: &T| Ide::windows::<CodeWindow>(&t.app).iter().any(|&id| t.app.find::<CodeWindow>(id).unwrap().path() == cargo);
    assert!(!open(&t), "Cargo.toml ещё не открыт");
    for c in "carg".chars() {
        t.app.put_event(Event::KeyDown(KeyEvent::new(Key::Char(c), Mods::NONE)));
    }
    t.app.put_event(Event::KeyDown(kb::ENTER));
    t.pump();
    let cur = Ide::current_window(&t.app).and_then(|id| t.app.find::<CodeWindow>(id)).map(|w| w.path());
    assert_eq!(cur, Some(cargo.clone()));
}

/// Ctrl+B — точка останова: «◆» на полосе номеров, запись в файле проекта,
/// сдвиг при вставке строк выше; повторное Ctrl+B и «Убрать точки» — снимают.
#[test]
fn breakpoints_toggle_persist_and_follow_edits() {
    let mut t = T::new("breakpoints");
    let main = t.dir.join("src").join("main.rs");
    let id = t.ide.open_file(&mut t.app, &main, None).unwrap();
    t.pump();
    let bps = |t: &T| t.ide.project.as_ref().unwrap().breakpoints.clone();
    let gutter = |t: &T| {
        let w = t.app.find::<CodeWindow>(id).unwrap();
        w.win.group.find::<ride::codeedit::Gutter>(w.gutter_id).unwrap().breaks.clone()
    };
    let at = |t: &mut T, line: usize| {
        t.app.focus(id);
        t.app.find_mut::<CodeWindow>(id).unwrap().goto(line, 1);
        t.pump();
    };
    at(&mut t, 2);
    t.key(kb::ctrl('B'));
    assert_eq!(bps(&t), vec![("src/main.rs".to_string(), 2)]);
    assert!(std::fs::read_to_string(t.ide.project.as_ref().unwrap().file()).unwrap().contains("src/main.rs:2"));
    assert_eq!(gutter(&t), vec![1]);
    assert!(t.screen().contains('♦'), "{}", t.screen());

    // Две новые строки в начале файла — точка уезжает вниз вместе с кодом.
    at(&mut t, 1);
    t.keys(&[kb::ENTER, kb::ENTER]);
    t.pump();
    assert_eq!(bps(&t), vec![("src/main.rs".to_string(), 4)]);
    assert_eq!(gutter(&t), vec![3]);

    // Повторное Ctrl+B на той же строке — снимает.
    at(&mut t, 4);
    t.key(kb::ctrl('B'));
    assert!(bps(&t).is_empty());
    assert!(gutter(&t).is_empty());
    assert!(!t.screen().contains('♦'));

    // «Убрать точки останова» — все разом.
    for line in [1, 3] {
        at(&mut t, line);
        t.key(kb::ctrl('B'));
    }
    assert_eq!(bps(&t).len(), 2);
    t.cmd(CM_BREAKPOINTS_CLEAR);
    assert!(bps(&t).is_empty());
    assert!(!std::fs::read_to_string(t.ide.project.as_ref().unwrap().file()).unwrap().contains("breakpoints"));
}

/// Код → Найти в файлах и Заменить в файлах: открытый файл меняется в
/// редакторе (с отменой), закрытый — на диске.
#[test]
fn find_and_replace_in_files() {
    let answers = std::rc::Rc::new(std::cell::RefCell::new(std::collections::VecDeque::new()));
    let mut inner = HeadlessBackend::new(120, 40);
    inner.esc_budget = 0;
    let backend = Answering { inner, answers: answers.clone(), before_read: None, answer_when: Some("Заменить вхождений") };
    let mut t = T::with_backend("replace", Box::new(backend));
    let src = t.dir.join("src");
    std::fs::write(src.join("a.rs"), "fn saved() {}\n").unwrap();
    std::fs::write(src.join("b.rs"), "let old_name_x = 1;\nold_name\n").unwrap();
    let a = t.ide.open_file(&mut t.app, &src.join("a.rs"), None).unwrap();
    t.app.find_mut::<CodeWindow>(a).unwrap().editor_mut().replace_text("fn old_name() {}\nfn run() { old_name(); }\n");
    t.pump();
    let chars = |t: &mut T, s: &str| {
        for c in s.chars() {
            t.app.put_event(Event::KeyDown(KeyEvent::new(Key::Char(c), Mods::NONE)));
        }
    };
    t.app.put_event(Event::command_event(CM_FIND_FILES));
    chars(&mut t, "old_name");
    t.app.put_event(Event::KeyDown(kb::ENTER));
    t.wait_for_search_results("— Найдено: 4 в файлах: 2");

    // Текст — из прошлого поиска; Tab — «Заменить на».
    t.app.put_event(Event::command_event(CM_REPLACE_FILES));
    t.app.put_event(Event::KeyDown(KeyEvent::new(Key::Tab, Mods::NONE)));
    chars(&mut t, "new_name");
    t.app.put_event(Event::command_event(cm::OK));
    answers.borrow_mut().extend([kb::key(Key::Tab), kb::key(Key::Char(' '))]);
    t.wait_for_message("— Заменено: 4; файлов в редакторе: 1");
    let ed = t.app.find::<CodeWindow>(a).unwrap().editor();
    assert_eq!(ed.fe.editor.text().trim_end(), "fn new_name() {}\nfn run() { new_name(); }");
    assert!(ed.fe.editor.modified, "открытый файл — правка в редакторе, не на диске");
    assert_eq!(std::fs::read_to_string(src.join("a.rs")).unwrap(), "fn saved() {}\n");
    assert_eq!(std::fs::read_to_string(src.join("b.rs")).unwrap(), "let new_name_x = 1;\nnew_name\n");
}

#[test]
fn replace_in_files_preserves_external_edits_after_preview() {
    let answers = std::rc::Rc::new(std::cell::RefCell::new(std::collections::VecDeque::new()));
    let before_read: BeforeRead = Default::default();
    let mut inner = HeadlessBackend::new(120, 40);
    inner.esc_budget = 0;
    let backend = Answering {
        inner, answers: answers.clone(), before_read: Some(before_read.clone()), answer_when: Some("Заменить вхождений")
    };
    let mut t = T::with_backend("replace_external", Box::new(backend));
    let changed = t.dir.join("src/changed.txt");
    let unchanged = t.dir.join("src/unchanged.txt");
    let opened = t.dir.join("src/opened.txt");
    std::fs::write(&changed, "old_name\n").unwrap();
    std::fs::write(&unchanged, "old_name\n").unwrap();
    std::fs::write(&opened, "old_name\n").unwrap();

    t.app.put_event(Event::command_event(CM_REPLACE_FILES));
    for key in t.typed("old_name").into_iter().chain([KeyEvent::new(Key::Tab, Mods::NONE)]).chain(t.typed("new_name")) {
        t.app.put_event(Event::KeyDown(key));
    }
    t.app.put_event(Event::command_event(cm::OK));
    assert!(t.app.step(&mut t.ide)); // Снимки уже сняты, поиск только запущен.
    let id = t.ide.open_file(&mut t.app, &opened, None).unwrap();
    t.app.find_mut::<CodeWindow>(id).unwrap().editor_mut().replace_text("editor change\n");
    // Ввод через терминал начинается после событий диалога поиска.
    // Перед ответом на подтверждение проверяем, что предпросмотр уже построен.
    let external = changed.clone();
    *before_read.borrow_mut() = Some(Box::new(move |frame| {
        assert!(frame.unwrap().to_text().contains("Заменить вхождений"));
        std::fs::write(external, "external change\n").unwrap();
    }));
    answers.borrow_mut().extend([kb::key(Key::Tab), kb::key(Key::Char(' '))]);
    t.wait_for_message("— Заменено: 1;");

    assert_eq!(std::fs::read_to_string(changed).unwrap(), "external change\n");
    assert_eq!(std::fs::read_to_string(unchanged).unwrap(), "new_name\n");
    assert_eq!(std::fs::read_to_string(opened).unwrap(), "old_name\n");
    assert_eq!(t.app.find::<CodeWindow>(id).unwrap().editor().fe.editor.text().trim_end(), "editor change");
    let output = messages(&t).join("\n");
    assert!(output.contains("файл изменился после предпросмотра"), "{output}");
    assert!(output.contains("файл открыт после запуска поиска"), "{output}");
    assert!(output.contains("Заменено: 1"), "{output}");
}

#[test]
fn cancelled_file_search_cannot_publish_results_or_open_replace_preview() {
    let mut t = T::new("cancel_search");
    let path = t.dir.join("src/cancel.txt");
    std::fs::write(&path, "cancel_needle\n").unwrap();
    t.app.put_event(Event::command_event(CM_REPLACE_FILES));
    for key in t.typed("cancel_needle") {
        t.app.put_event(Event::KeyDown(key));
    }
    t.app.put_event(Event::command_event(cm::OK));
    // Команда уже в очереди до завершения фоновой задачи.
    t.app.put_event(Event::command_event(CM_CANCEL_SEARCH));
    t.wait_for_message("— Поиск остановлен.");

    // Новый поиск завершается и видит тот же файл. Отменённый результат не
    // должен открыть подтверждение замены или затереть новое окно сообщений.
    t.app.put_event(Event::command_event(CM_FIND_FILES));
    t.app.put_event(Event::command_event(cm::OK));
    let id = t.wait_for_search_results("— Найдено: 1 в файлах: 1");
    let window = t.app.find::<ride::toolwins::SearchResultsWindow>(id).unwrap();
    assert!(window.entries[0].text.contains("Поиск «cancel_needle»"));
    assert_eq!(std::fs::read_to_string(path).unwrap(), "cancel_needle\n");
}

#[test]
fn search_results_group_files_and_navigate_by_enter_and_double_click() {
    let mut t = T::new("search_results");
    let a = t.dir.join("src/a.txt");
    let b = t.dir.join("src/b.txt");
    std::fs::write(&a, "saved version\n").unwrap();
    std::fs::write(&b, "prefix needle\n").unwrap();
    let a_id = t.ide.open_file(&mut t.app, &a, None).unwrap();
    t.app.find_mut::<CodeWindow>(a_id).unwrap().editor_mut().replace_text("я needle и needle\n");
    t.pump();
    t.app.put_event(Event::command_event(CM_FIND_FILES));
    for key in t.typed("needle") {
        t.app.put_event(Event::KeyDown(key));
    }
    t.app.put_event(Event::command_event(cm::OK));
    let id = t.wait_for_search_results("— Найдено: 3 в файлах: 2");
    let window = t.app.find::<ride::toolwins::SearchResultsWindow>(id).unwrap();
    let rows: Vec<_> = window.entries[1..6].iter().map(|e| e.text.as_str()).collect();
    let sep = std::path::MAIN_SEPARATOR;
    assert_eq!(
        rows,
        [
            format!("src{sep}a.txt").as_str(),
            "  1:3  я needle и needle",
            "  1:12  я needle и needle",
            format!("src{sep}b.txt").as_str(),
            "  1:8  prefix needle"
        ]
    );

    assert_eq!(Ide::current_window(&t.app), Some(a_id));
    t.cmd(CM_SHOW_SEARCH_RESULTS);
    t.key(kb::ENTER); // Заголовок первого файла.
    assert_eq!(Ide::current_window(&t.app), Some(a_id));
    assert_eq!(t.app.find::<CodeWindow>(a_id).unwrap().editor().fe.editor.cursor(), Pos::new(0, 2));
    t.app.focus(id);
    t.keys(&[kb::key(Key::Down), kb::key(Key::Down), kb::ENTER]);
    assert_eq!(Ide::current_window(&t.app), Some(a_id));
    assert_eq!(t.app.find::<CodeWindow>(a_id).unwrap().editor().fe.editor.cursor(), Pos::new(0, 11));

    t.app.focus(id);
    t.pump();
    let y = t.screen().lines().position(|line| line.contains("1:8  prefix needle")).unwrap() as i32;
    let x = t.app.find::<ride::toolwins::SearchResultsWindow>(id).unwrap().win.group.vs.bounds().a.x + 5;
    t.app.put_event(Event::MouseDown(MouseEvent {
        pos: Point::new(x, y),
        buttons: tvision::event::MB_LEFT,
        double: true,
        mods: Mods::NONE,
        wheel: 0,
    }));
    t.pump();
    let current = Ide::current_window(&t.app).unwrap();
    let editor = t.app.find::<CodeWindow>(current).unwrap();
    assert_eq!(editor.path(), b);
    assert_eq!(editor.editor().fe.editor.cursor(), Pos::new(0, 7));
}

#[test]
fn empty_search_shows_a_result_without_clearing_build_messages() {
    let mut t = T::new("search_empty");
    t.ide.say(&mut t.app, "build output to preserve");
    t.app.put_event(Event::command_event(CM_FIND_FILES));
    for key in t.typed("needle_not_present") {
        t.app.put_event(Event::KeyDown(key));
    }
    t.app.put_event(Event::command_event(cm::OK));
    let id = t.wait_for_search_results("— Найдено: 0 в файлах: 0");
    t.key(kb::ENTER);
    assert_ne!(Ide::current_window(&t.app), Some(id));
    t.cmd(CM_SHOW_SEARCH_RESULTS);
    assert_eq!(Ide::current_window(&t.app), Some(id));
    assert!(Ide::windows::<CodeWindow>(&t.app).is_empty());
    assert!(messages(&t).iter().any(|message| message == "build output to preserve"));
}

#[test]
fn enter_on_async_replace_preview_keeps_files_unchanged() {
    let answers = std::rc::Rc::new(std::cell::RefCell::new(std::collections::VecDeque::from([kb::ENTER])));
    let mut inner = HeadlessBackend::new(120, 40);
    inner.esc_budget = 0;
    let backend = Answering { inner, answers, before_read: None, answer_when: Some("Заменить вхождений") };
    let mut t = T::with_backend("replace_default_no", Box::new(backend));
    let path = t.dir.join("src/preview.txt");
    std::fs::write(&path, "preview_needle\n").unwrap();
    t.app.put_event(Event::command_event(CM_REPLACE_FILES));
    for key in t.typed("preview_needle") {
        t.app.put_event(Event::KeyDown(key));
    }
    t.app.put_event(Event::command_event(cm::OK));
    t.wait_for_message("— Замена отменена.");
    assert_eq!(std::fs::read_to_string(path).unwrap(), "preview_needle\n");
}

/// Дерево проекта: Ins — новый модуль (объявлен в main.rs), Ctrl+R —
/// переименование (объявление и окно следом), Del — удаление.
#[test]
fn tree_creates_renames_and_deletes_modules() {
    let mut t = T::new("treeops");
    let src = t.dir.join("src");
    let main = src.join("main.rs");
    let select = |t: &mut T, data: String| {
        t.pump();
        let pw = t.ide.project_win.unwrap();
        t.app.focus(pw);
        let w = t.app.find_mut::<ProjectWindow>(pw).unwrap();
        let tid = w.tree_id;
        let tree = w.win.group.find_mut::<TreeView>(tid).unwrap();
        let mut all = Vec::new();
        tree.for_each(|p, n| all.push((p.to_vec(), n.data.clone())));
        let (path, _) = all.into_iter().find(|(_, d)| *d == data).unwrap_or_else(|| panic!("нет узла {data}"));
        for k in 1..path.len() {
            tree.expand(&path[..k]);
        }
        tree.select_path(&path);
    };
    let text = |t: &T, p: &std::path::Path| {
        Ide::windows::<CodeWindow>(&t.app)
            .into_iter()
            .find_map(|id| t.app.find::<CodeWindow>(id).filter(|w| w.path() == p).map(|w| w.editor().fe.editor.text()))
            .unwrap_or_else(|| std::fs::read_to_string(p).unwrap())
    };
    let type_name = |t: &mut T, s: &str| {
        for c in s.chars() {
            t.app.put_event(Event::KeyDown(KeyEvent::new(Key::Char(c), Mods::NONE)));
        }
        t.app.put_event(Event::KeyDown(kb::ENTER));
    };

    // Ins, Ctrl+R и Del дерево превращает в эти команды; команда ставится в
    // конец очереди, поэтому тест подаёт её сам, а затем ответы диалогам.
    select(&mut t, format!("dir:{}", src.display()));
    t.app.put_event(Event::command_event(CM_TREE_NEW));
    type_name(&mut t, "parser.rs");
    t.pump();
    assert!(src.join("parser.rs").is_file());
    assert!(text(&t, &main).contains("mod parser;"), "{}", text(&t, &main));

    select(&mut t, format!("file:{}", src.join("parser.rs").display()));
    t.app.put_event(Event::command_event(CM_TREE_RENAME));
    type_name(&mut t, "lexer.rs");
    t.pump();
    assert!(src.join("lexer.rs").is_file() && !src.join("parser.rs").exists());
    let m = text(&t, &main);
    assert!(m.contains("mod lexer;") && !m.contains("mod parser;"), "{m}");
    let open =
        |t: &T, p: &std::path::Path| Ide::windows::<CodeWindow>(&t.app).into_iter().any(|id| t.app.find::<CodeWindow>(id).unwrap().path() == p);
    assert!(open(&t, &src.join("lexer.rs")), "окно следует за переименованием");

    select(&mut t, format!("file:{}", src.join("lexer.rs").display()));
    t.app.put_event(Event::command_event(CM_TREE_DELETE));
    t.app.put_event(Event::command_event(cm::YES));
    t.pump();
    assert!(!src.join("lexer.rs").exists());
    assert!(!text(&t, &main).contains("mod lexer;"));
    assert!(!open(&t, &src.join("lexer.rs")));
}

/// Небольшой проект «программа на Rust» с IDE без LSP (для cargo).
fn plain_project(name: &str, main_rs: &str, build: impl FnOnce(&mut ride::model::BuildOptions)) -> (T, PathBuf) {
    let base = std::env::temp_dir().join(format!("ride_ui_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut p = Project::create(&base, "demo").unwrap();
    std::fs::write(p.dir.join("src").join("main.rs"), main_rs).unwrap();
    build(&mut p.build);
    p.save().unwrap();
    let mut b = HeadlessBackend::new(120, 40);
    b.esc_budget = 0;
    let mut app = Program::new(Box::new(b), Some(menu_bar()), Some(status_line()));
    let mut ide = Ide::new(Config { language: tvision::locale::Language::Ru, lsp_enabled: false, ..Config::default() }, true);
    ide.startup(&mut app, vec![p.file().display().to_string()]);
    app.pump(&mut ide);
    (T { app, ide, dir: p.dir.clone() }, base)
}

fn wait_job(t: &mut T) {
    let t0 = std::time::Instant::now();
    while t.ide.job.is_some() {
        assert!(t0.elapsed().as_secs() < 240, "cargo не завершился");
        std::thread::sleep(std::time::Duration::from_millis(50));
        t.pump();
    }
    t.pump();
}

fn messages(t: &T) -> Vec<String> {
    t.app.find::<ride::toolwins::MessagesWindow>(t.ide.messages.unwrap()).unwrap().entries.iter().map(|e| e.text.clone()).collect()
}

#[test]
fn build_output_yields_to_ui_and_keeps_summary_after_last_line() {
    let mut t = T::new("build_output_slices");
    let lines: Vec<_> = (0..20_000).map(|i| format!("   Compiling output_slice_{i:05}")).collect();
    std::fs::write(t.dir.join("output.txt"), lines.join("\n") + "\n").unwrap();
    let (program, args): (&str, &[&str]) = if cfg!(windows) {
        ("cmd", &["/D", "/C", "type output.txt && echo ready>writer-ready"])
    } else {
        ("sh", &["-c", "cat output.txt && : >writer-ready"])
    };
    t.ide.job = Some(ride::runner::Job::start(&t.dir, program, args, "Проверка вывода", ride::runner::After::Nothing).unwrap());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !t.dir.join("writer-ready").exists() {
        assert!(std::time::Instant::now() < deadline, "процесс не закончил запись");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }

    t.app.put_event(Event::Nothing);
    t.app.put_event(Event::command_event(CM_SHOW_PROJECT));
    assert!(!t.app.step(&mut t.ide));
    let first_slice = messages(&t).iter().filter(|line| line.contains("output_slice_")).count();
    assert!((1..=8192).contains(&first_slice), "{first_slice}");
    assert!(t.ide.job.is_some(), "результат ещё не должен быть показан");
    assert!(t.app.step(&mut t.ide));
    assert_eq!(Ide::current_window(&t.app), t.ide.project_win);

    t.wait_for_message("— Проверка вывода: успешно");
    assert!(t.ide.job.is_none());
    let output = messages(&t);
    assert!(output.last().unwrap().starts_with("— Проверка вывода: успешно"));
    let actual: Vec<_> = output.iter().filter(|line| line.contains("output_slice_")).map(|line| line.trim()).collect();
    assert_eq!(actual.len(), lines.len());
    assert!(actual.iter().zip(&lines).all(|(actual, expected)| *actual == expected.trim()), "вывод потерян или переставлен");
}

/// «Запуск в окне сообщений»: Ctrl+F9 — cargo run в фоне, вывод программы
/// и паника с местом — в сообщениях.
#[test]
fn run_in_messages_shows_program_output() {
    let src = "fn main() {\n    println!(\"привет из программы\");\n    let v: Vec<i32> = Vec::new();\n    println!(\"{}\", v[1]);\n}\n";
    let (mut t, base) = plain_project("runmsg", src, |b| b.run_in_messages = true);
    t.key(kb::ctrl_f(9));
    t.wait_for_message("Запуск: с ошибками");
    let m = messages(&t);
    assert!(m.iter().any(|e| e.contains("привет из программы")), "{m:?}");
    assert!(m.iter().any(|e| e.starts_with("— Запуск: с ошибками")), "{m:?}");
    let msgs = t.app.find::<ride::toolwins::MessagesWindow>(t.ide.messages.unwrap()).unwrap();
    let panic = msgs.entries.iter().find(|e| e.text.contains("panicked at")).expect("паника");
    assert_eq!(panic.loc.as_ref().map(|l| l.1), Some(4));
    let _ = std::fs::remove_dir_all(&base);
}

/// Проект → Зависимости: добавить (cargo add) и удалить (cargo remove).
/// Зависимость — локальная, без сети.
#[test]
fn dependencies_add_and_remove() {
    let (mut t, base) = plain_project("deps", "fn main() {}\n", |_| {});
    let dep = base.join("localdep");
    std::fs::create_dir_all(dep.join("src")).unwrap();
    std::fs::write(dep.join("Cargo.toml"), "[package]\nname = \"localdep\"\nversion = \"0.1.0\"\nedition = \"2021\"\n").unwrap();
    std::fs::write(dep.join("src").join("lib.rs"), "").unwrap();
    let cargo_toml = t.dir.join("Cargo.toml");

    // «Добавить» (командой: Enter ставит её в конец очереди), затем пакет и
    // флаги cargo add.
    t.app.put_event(Event::command_event(CM_DEPENDENCIES));
    t.app.put_event(Event::command_event(cm::YES));
    for c in "--offline --path ../localdep".chars() {
        t.app.put_event(Event::KeyDown(KeyEvent::new(Key::Char(c), Mods::NONE)));
    }
    t.app.put_event(Event::KeyDown(kb::ENTER));
    t.pump();
    wait_job(&mut t);
    let toml = std::fs::read_to_string(&cargo_toml).unwrap();
    assert!(toml.contains("localdep"), "{toml}\n{:?}", messages(&t));

    // «Удалить» (выбрана первая строка — localdep) и подтверждение.
    t.app.put_event(Event::command_event(CM_DEPENDENCIES));
    t.app.put_event(Event::command_event(cm::NO));
    t.app.put_event(Event::command_event(cm::YES));
    t.pump();
    wait_job(&mut t);
    let toml = std::fs::read_to_string(&cargo_toml).unwrap();
    assert!(!toml.contains("localdep"), "{toml}\n{:?}", messages(&t));
    let _ = std::fs::remove_dir_all(&base);
}

/// Ctrl+F10 — палитра команд: набор фильтрует команды меню, Enter выполняет.
#[test]
fn command_palette_runs_a_command() {
    let mut t = T::new("palette");
    t.app.put_event(Event::KeyDown(kb::ctrl_f(10)));
    for c in "дерево".chars() {
        t.app.put_event(Event::KeyDown(KeyEvent::new(Key::Char(c), Mods::NONE)));
    }
    t.app.put_event(Event::KeyDown(kb::ENTER));
    t.pump();
    assert_eq!(Ide::current_window(&t.app), t.ide.project_win, "выполнено «Проект → Дерево проекта»");
    // В палитре — команды среды с клавишами (из меню).
    let all = tvision::CommandPalette::collect(&t.app);
    let goto = all.iter().find(|c| c.command == CM_GOTO_FILE).expect("Перейти к файлу");
    assert_eq!(goto.key, "Ctrl+P");
}

/// «Открыть проект»: Enter на папке без Cargo.toml переходит в неё (окно
/// выбора остаётся, ошибки нет), Enter на вложенной папке с Cargo.toml
/// открывает проект. Раньше окно закрывалось с «нет Cargo.toml».
#[test]
fn open_project_dialog_enters_folders() {
    let base = std::env::temp_dir().join(format!("ride_ui_chooser_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let demo = Project::create(&base, "demo").unwrap();
    let app_dir = base.join("ws").join("app");
    std::fs::create_dir_all(app_dir.join("src")).unwrap();
    std::fs::write(
        app_dir.join("Cargo.toml"),
        "[package]
name = \"app\"
version = \"0.1.0\"
edition = \"2021\"
",
    )
    .unwrap();
    std::fs::write(
        app_dir.join("src/main.rs"),
        "fn main() {}
",
    )
    .unwrap();

    // Окно открывается рядом с последним проектом (base): Tab — к списку,
    // «w» — к папке ws\, Enter — внутрь; там список уже в фокусе: «a» — app\.
    // Если окно не останется открытым, ввод кончится раньше — модальные
    // окна закроет запас Esc, и проверки ниже не пройдут (а не зависнут).
    let mut b = HeadlessBackend::new(120, 40);
    b.esc_budget = 5;
    let mut app = Program::new(Box::new(b), Some(menu_bar()), Some(status_line()));
    let cfg = Config { language: tvision::locale::Language::Ru, lsp_enabled: false, recent: vec![demo.dir.display().to_string()], ..Config::default() };
    let mut ide = Ide::new(cfg, true);
    ide.startup(&mut app, vec![]);
    app.pump(&mut ide);
    app.put_event(Event::command_event(CM_OPEN_PROJECT));
    let key = |c: char| KeyEvent::new(Key::Char(c), Mods::NONE);
    for k in [KeyEvent::new(Key::Tab, Mods::NONE), key('w'), kb::ENTER, key('a'), kb::ENTER] {
        app.put_event(Event::KeyDown(k));
    }
    app.pump(&mut ide);
    app.pump(&mut ide);

    let s = app.screen_text();
    assert!(!s.contains("Нет Cargo.toml"), "{}", s);
    let p = ide.project.clone().unwrap_or_else(|| {
        panic!(
            "проект не открыт:
{}",
            s
        )
    });
    assert_eq!(p.name, "app");
    assert_eq!(p.dir, app_dir);
}

/// Терминал теста, который отвечает модальным окнам: клавиши из `answers`
/// приходят, только когда очередь программы пуста — то есть уже внутри
/// диалога, открытого командой из этой очереди.
type BeforeRead = std::rc::Rc<std::cell::RefCell<Option<Box<dyn FnOnce(Option<&tvision::ScreenBuffer>)>>>>;

struct Answering {
    inner: HeadlessBackend,
    answers: std::rc::Rc<std::cell::RefCell<std::collections::VecDeque<KeyEvent>>>,
    before_read: Option<BeforeRead>,
    answer_when: Option<&'static str>,
}

impl tvision::platform::Backend for Answering {
    fn size(&self) -> Point {
        self.inner.size()
    }
    fn read(&mut self, timeout: std::time::Duration) -> Option<tvision::platform::RawEvent> {
        if self.answer_when.is_some_and(|needle| !self.inner.last_frame().is_some_and(|frame| frame.to_text().contains(needle))) {
            return self.inner.read(timeout);
        }
        if let Some(callback) = self.before_read.as_ref().and_then(|hook| hook.borrow_mut().take()) {
            callback(self.inner.last_frame());
        }
        match self.answers.borrow_mut().pop_front() {
            Some(k) => Some(tvision::platform::RawEvent::Key(k)),
            None => self.inner.read(timeout),
        }
    }
    fn flush(&mut self, screen: &tvision::ScreenBuffer, cursor: Option<Point>, insert: bool) {
        self.inner.flush(screen, cursor, insert)
    }
    fn last_frame(&self) -> Option<&tvision::ScreenBuffer> {
        self.inner.last_frame()
    }
}

/// Правый щелчок в дереве проекта: узел под мышью выделяется, у мыши —
/// меню. Для каталога и пустого места «Переименовать» и «Удалить» серые;
/// пункт меню запускает ту же команду, что клавиша, для выделенного узла.
#[test]
fn project_tree_context_menu() {
    let base = std::env::temp_dir().join(format!("ride_ui_treemenu_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut p = Project::create(&base, "demo").unwrap();
    p.open_files.clear();
    p.save().unwrap();
    let mut inner = HeadlessBackend::new(120, 40);
    inner.esc_budget = 0;
    let answers = std::rc::Rc::new(std::cell::RefCell::new(std::collections::VecDeque::new()));
    let backend = Answering { inner, answers: answers.clone(), before_read: None, answer_when: None };
    let mut app = Program::new(Box::new(backend), Some(menu_bar()), Some(status_line()));
    let mut ide = Ide::new(Config { language: tvision::locale::Language::Ru, lsp_enabled: false, ..Config::default() }, true);
    ide.startup(&mut app, vec![p.file().display().to_string()]);
    app.pump(&mut ide);
    let mut t = T { app, ide, dir: p.dir };
    let src = t.dir.join("src");

    let pw = t.ide.project_win.unwrap();
    {
        let w = t.app.find_mut::<ProjectWindow>(pw).unwrap();
        let tid = w.tree_id;
        w.win.group.find_mut::<TreeView>(tid).unwrap().expand_all();
    }
    t.pump();
    let pb = t.app.group.view(pw).unwrap().vs().bounds();
    // Строка дерева с текстом `what` (в пределах окна «Проект»).
    let row = |t: &T, what: &str| -> Point {
        let screen = t.screen();
        let y = screen.lines().enumerate().skip(pb.a.y as usize + 1).find(|(_, l)| l.contains(what)).map(|(y, _)| y);
        Point::new(
            pb.a.x + 4,
            y.unwrap_or_else(|| {
                panic!(
                    "{what} нет на экране
{screen}"
                )
            }) as i32,
        )
    };
    let right_click = |t: &mut T, p: Point| {
        let m = MouseEvent { pos: p, buttons: tvision::event::MB_RIGHT, double: false, mods: Mods::NONE, wheel: 0 };
        t.app.put_event(Event::MouseDown(m));
        t.app.put_event(Event::MouseUp(m));
        t.pump();
    };
    let selected = |t: &T| t.app.find::<ProjectWindow>(pw).unwrap().current_data().unwrap_or_default();
    let menu_shown = |t: &T| {
        let s = t.screen();
        ["Новый файл", "Переименовать", "Удалить", "Найти в файлах", "Заменить в файлах"].iter().all(|i| s.contains(i))
    };
    // Пункт меню горячей буквой; `reply` — ответ открытому им диалогу.
    let choose = |t: &mut T, hot: char, reply: &[KeyEvent]| {
        answers.borrow_mut().extend(reply.iter().copied());
        t.app.put_event(Event::KeyDown(KeyEvent::new(Key::Char(hot), Mods::NONE)));
        t.pump();
        assert!(answers.borrow().is_empty(), "диалог не открылся: {}", t.screen());
    };
    let typed = |s: &str| s.chars().map(|c| KeyEvent::new(Key::Char(c), Mods::NONE)).collect::<Vec<_>>();

    // Файл: выделяется, все пункты доступны.
    let main = src.join("main.rs");
    let p = row(&t, "main.rs");
    right_click(&mut t, p);
    assert_eq!(selected(&t), format!("file:{}", main.display()));
    assert!(menu_shown(&t), "{}", t.screen());
    assert!(t.app.command_enabled(CM_TREE_NEW) && t.app.command_enabled(CM_TREE_RENAME) && t.app.command_enabled(CM_TREE_DELETE));
    // «~У~далить» — вопрос об удалении main.rs; Esc — файл на месте.
    choose(&mut t, 'у', &[kb::key(Key::Esc)]);
    assert!(!menu_shown(&t));
    assert!(main.is_file());

    // «~П~ереименовать» — окно ввода с именем выделенного файла.
    let p = row(&t, "main.rs");
    right_click(&mut t, p);
    let mut reply = vec![kb::key(Key::End)];
    reply.extend(std::iter::repeat_n(kb::key(Key::Backspace), "main.rs".len()));
    reply.extend(typed("app.rs"));
    reply.push(kb::ENTER);
    choose(&mut t, 'п', &reply);
    assert!(src.join("app.rs").is_file() && !main.exists(), "{:?}", messages(&t));

    // Каталог: переименование и удаление серые, создать можно.
    let p = row(&t, "src");
    right_click(&mut t, p);
    assert_eq!(selected(&t), format!("dir:{}", src.display()));
    assert!(menu_shown(&t));
    assert!(t.app.command_enabled(CM_TREE_NEW));
    assert!(!t.app.command_enabled(CM_TREE_RENAME) && !t.app.command_enabled(CM_TREE_DELETE));
    t.key(kb::key(Key::Esc));
    assert!(!menu_shown(&t));

    // Пустое место под деревом: выбран корень проекта.
    right_click(&mut t, Point::new(pb.a.x + 4, pb.b.y - 3));
    assert_eq!(selected(&t), "project");
    assert!(menu_shown(&t));
    assert!(!t.app.command_enabled(CM_TREE_RENAME) && !t.app.command_enabled(CM_TREE_DELETE));
    // «Найти в ~ф~айлах» — обычный поиск по всему проекту.
    let mut reply = typed("fn main");
    reply.push(kb::ENTER);
    choose(&mut t, 'ф', &reply);
    assert!(!menu_shown(&t));
    t.wait_for_search_results("— Найдено: 1 в файлах: 1");
}

#[test]
fn cargo_metadata_build_test_and_debug_custom_targets() {
    let mut t = T::new("cargo_metadata_targets");
    let manifest = t.dir.join("Cargo.toml");
    let src = t.dir.join("custom");
    std::fs::create_dir_all(&src).unwrap();
    let main = src.join("start.rs");
    let test = src.join("smoke.rs");
    std::fs::write(&main, "fn main() {}\n").unwrap();
    std::fs::write(&test, "#[test]\nfn only_this_test() {}\n\n#[test]\nfn must_not_run() { panic!() }\n").unwrap();
    std::fs::write(&manifest, "[package]\nname = 'demo'\nversion = '0.1.0'\nedition = '2021'\nautobins = false\n[[bin]]\nname = 'console'\npath = 'custom/start.rs'\n[[test]]\nname = 'smoke'\npath = 'custom/smoke.rs'\n").unwrap();
    let output = t.dir.join("custom-output");
    let opts = &mut t.ide.project.as_mut().unwrap().build;
    opts.cargo_target = "bin:console".into();
    opts.extra = format!("--target-dir \"{}\"", output.display());

    t.cmd(CM_BUILD);
    t.wait_for_message("Сборка: успешно");
    assert!(messages(&t).iter().any(|line| line.contains("-p demo --target-dir") && line.contains("--bin console")));
    let binary = output.join("debug").join(format!("console{}", std::env::consts::EXE_SUFFIX));
    assert!(binary.is_file(), "{binary:?}");
    std::fs::remove_file(&binary).unwrap();

    t.cmd(CM_DEBUG);
    t.wait_for_message("Сборка для отладки: успешно");
    assert!(messages(&t).iter().any(|line| line.contains("--message-format=json-diagnostic-short") && line.contains("--bin console")));
    assert!(!messages(&t).iter().any(|line| line.contains("\"reason\":\"compiler-artifact\"")));
    assert!(binary.is_file(), "{binary:?}");

    t.ide.project.as_mut().unwrap().build.cargo_target.clear();
    let id = t.ide.open_file(&mut t.app, &test, None).unwrap();
    t.app.focus(id);
    t.app.find_mut::<CodeWindow>(id).unwrap().goto(2, 1);
    t.cmd(CM_TEST_HERE);
    t.wait_for_message("Тесты: успешно");
    let output = messages(&t);
    assert!(output.iter().any(|line| line.contains("-p demo --test smoke only_this_test") && line.contains("--exact")));
    assert!(output.iter().any(|line| line.contains("прошло 1, упало 0")));
}

#[test]
fn test_results_group_packages_jump_and_retry_only_failures() {
    use ride::toolwins::TestResultsWindow;

    let mut t = T::compact("workspace_results");
    std::fs::write(t.dir.join("Cargo.toml"), "[workspace]\nmembers = ['alpha', 'beta']\nresolver = '2'\n").unwrap();
    let root = t.dir.clone();
    for package in ["alpha", "beta"] {
        let dir = root.join(package);
        std::fs::create_dir_all(dir.join("custom")).unwrap();
        let manifest = format!("[package]\nname = '{package}'\nversion = '0.1.0'\nedition = '2021'\n[features]\ndiag = []\n[[test]]\nname = 'checks'\npath = 'custom/entry.rs'\n");
        std::fs::write(dir.join("Cargo.toml"), manifest).unwrap();
        std::fs::write(dir.join("custom/entry.rs"),
            "#[cfg(feature = \"diag\")]\n#[test]\nfn same_name() { assert!(std::path::Path::new(\"fixed\").is_file()); }\n\n#[test]\nfn same_name_extra() {}\n\n#[test]\n#[ignore = \"for this regression\"]\nfn skipped() {}\n").unwrap();
    }
    let opts = &mut t.ide.project.as_mut().unwrap().build;
    opts.features = "alpha/diag,beta/diag".into();
    opts.profile = "release".into();
    opts.extra = format!("--target-dir \"{}\"", root.join("output").display());
    t.cmd(CM_TEST);
    t.wait_for_message("Тесты: с ошибками");
    let id = t.ide.test_results.expect("окно тестов");
    t.key(panel_key('5'));
    let items = |t: &T| {
        let w = t.app.find::<TestResultsWindow>(id).unwrap();
        w.win.group.find::<ListBox>(w.list_id).unwrap().items.clone()
    };
    assert!(items(&t).iter().any(|row| row.contains("[1/3 упало] alpha")));
    assert!(items(&t).iter().any(|row| row.contains("[1/3 упало] test · checks")));
    t.keys(&[KeyEvent::new(Key::Home, Mods::CTRL), kb::key(Key::Down), kb::key(Key::Char(' '))]);
    assert_eq!(items(&t).iter().filter(|row| row.contains("[прошёл] same_name_extra")).count(), 1);
    t.keys(&[kb::key(Key::Right), kb::key(Key::Down), kb::key(Key::Left)]);
    assert_eq!(items(&t).iter().filter(|row| row.contains("[прошёл] same_name_extra")).count(), 1);
    t.key(kb::key(Key::Right));

    t.keys(&[kb::key(Key::Tab), kb::key(Key::Char(' '))]);
    assert!(t.screen().contains("Только упавшие"));
    assert_eq!(items(&t).iter().filter(|row| row.contains("[упал] same_name")).count(), 2);
    assert!(!items(&t).iter().any(|row| row.contains("same_name_extra") || row.contains("[пропущен]")));
    t.key(KeyEvent::new(Key::Tab, Mods::SHIFT));
    t.keys(&[KeyEvent::new(Key::End, Mods::CTRL), kb::ENTER]);
    let current = Ide::current_window(&t.app).unwrap();
    assert!(t.app.find::<CodeWindow>(current).unwrap().path().ends_with("beta/custom/entry.rs"));
    t.key(panel_key('5'));
    assert_eq!(items(&t).iter().filter(|row| row.contains("[упал] same_name")).count(), 2);
    let list_position = |t: &T| {
        let w = t.app.find::<TestResultsWindow>(id).unwrap();
        let list = w.win.group.find::<ListBox>(w.list_id).unwrap();
        (list.focused, list.top_item)
    };
    let position = list_position(&t);
    t.key(panel_key('0'));
    t.key(panel_key('5'));
    assert_eq!(list_position(&t), position);
    t.keys(&[kb::key(Key::Tab), kb::key(Key::Char(' ')), KeyEvent::new(Key::Tab, Mods::SHIFT)]);
    let window = t.app.find::<TestResultsWindow>(id).unwrap();
    let rows = &window.rows;
    let labels: Vec<_> = rows.iter().map(|(text, _)| text.as_str()).collect();
    assert_eq!(
        &labels[1..],
        &[
            "alpha",
            "  test · checks",
            "    [упал] same_name",
            "    [прошёл] same_name_extra",
            "    [пропущен] skipped",
            "beta",
            "  test · checks",
            "    [упал] same_name",
            "    [прошёл] same_name_extra",
            "    [пропущен] skipped",
        ],
        "{:?}",
        messages(&t)
    );
    let list_id = window.list_id;
    let expected = root.join("beta/custom/entry.rs");
    assert!(rows[8].1.as_ref().is_some_and(|(path, line, _)| ride::ide::same_file(std::path::Path::new(path), &expected) && *line == 3), "{rows:?}");
    t.app.find_mut::<TestResultsWindow>(id).unwrap().win.group.find_mut::<ListBox>(list_id).unwrap().focus_item(8);
    t.app.focus(id);
    t.key(kb::ENTER);
    let editor = Ide::current_window(&t.app).and_then(|id| t.app.find::<CodeWindow>(id)).unwrap();
    assert!(ride::ide::same_file(&editor.path(), &expected));
    assert_eq!(editor.editor().fe.editor.cursor().line, 2);

    for package in ["alpha", "beta"] {
        std::fs::write(root.join(package).join("fixed"), "").unwrap();
    }
    // Повтор использует профиль и features исходного прогона.
    t.ide.project.as_mut().unwrap().build.features.clear();
    t.ide.project.as_mut().unwrap().build.profile.clear();
    t.app.focus(id);
    t.pump();
    let x = t.app.find::<TestResultsWindow>(id).unwrap().win.vs().bounds().a.x + 5;
    let y = t.screen().lines().position(|line| line.contains("Повторить упавшие")).unwrap() as i32;
    assert!(t.app.command_enabled(CM_TEST_FAILED));
    let click = MouseEvent { pos: Point::new(x, y), buttons: tvision::event::MB_LEFT, double: false, mods: Mods::NONE, wheel: 0 };
    t.app.put_event(Event::MouseDown(click));
    t.app.put_event(Event::MouseUp(click));
    t.pump();
    t.wait_for_message("Тесты: успешно");
    let output = messages(&t);
    for package in ["alpha", "beta"] {
        assert!(
            output.iter().any(|line| line.contains(&format!("-p {package} --test checks"))
                && line.contains("--release")
                && line.contains(&format!("--features {package}/diag"))
                && line.ends_with("same_name -- --exact")),
            "{output:?}"
        );
    }
    assert_eq!(output.iter().filter(|line| line.as_str() == "test same_name ... ok").count(), 2);
    assert!(!output.iter().any(|line| line.starts_with("test same_name_extra") || line.starts_with("test skipped")));
    let rows = &t.app.find::<TestResultsWindow>(id).unwrap().rows;
    assert_eq!(rows.iter().filter(|(row, _)| row.trim() == "[прошёл] same_name").count(), 2);
    assert!(!t.app.command_enabled(CM_TEST_FAILED));
}

#[test]
fn test_results_stop_cancels_the_active_test_run() {
    let source = "#[test]\nfn slow() { std::thread::sleep(std::time::Duration::from_secs(30)); }\nfn main() {}\n";
    let (mut t, base) = plain_project("cancel_test_results", source, |_| {});
    t.cmd(CM_TEST);
    t.wait_for_message("Running unittests");
    t.cmd(CM_STOP);
    t.wait_for_message("Тесты: остановлено");
    let results = t.app.find::<ride::toolwins::TestResultsWindow>(t.ide.test_results.unwrap()).unwrap();
    assert_eq!(results.rows[0].0, "Прогон остановлен");
    assert!(t.ide.job.is_none());
    assert!(!t.app.command_enabled(CM_TEST_FAILED));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn test_results_show_doctest_location_without_inexact_retry() {
    let mut t = T::new("doc_results");
    let lib = t.dir.join("src/lib.rs");
    std::fs::write(&lib, "//! Example\n//! ```\n//! assert!(std::path::Path::new(\"fixed_doc\").exists());\n//! ```\n").unwrap();
    t.cmd(CM_TEST);
    t.wait_for_message("Тесты: с ошибками");
    let results = t.app.find::<ride::toolwins::TestResultsWindow>(t.ide.test_results.unwrap()).unwrap();
    assert!(results.rows.iter().any(|(row, _)| row == "  doc · demo"), "{:?}", messages(&t));
    assert!(
        results.rows.iter().any(|(row, loc)| row.trim_start().starts_with("[упал]")
            && loc.as_ref().is_some_and(|(path, _, _)| ride::ide::same_file(std::path::Path::new(path), &lib))),
        "{:?}",
        results.rows
    );

    assert!(!t.app.command_enabled(CM_TEST_FAILED));
    t.cmd(CM_TEST_FAILED);
    assert!(t.ide.job.is_none());
}

/// Проверка с установленным LLVM: cargo test --test ui dap_real -- --ignored.
#[test]
#[ignore = "requires lldb-dap in PATH and permission to debug child processes"]
fn dap_real_breakpoint_step_stack_locals_and_stop() {
    use ride::toolwins::DebugWindow;

    let source = "fn increment(value: u32) -> u32 {\n    let next = value + 1;\n    std::hint::black_box(next)\n}\nfn main() {\n    std::fs::write(\"debuggee.pid\", std::process::id().to_string()).unwrap();\n    let caller = 41_u32;\n    std::hint::black_box(caller);\n    let result = increment(caller);\n    std::hint::black_box(result);\n    std::thread::sleep(std::time::Duration::from_secs(30));\n}\n";
    let mut t = T::compact("dap_real");
    t.ide.cfg.debugger = "lldb-dap".into();
    let main = t.dir.join("src/main.rs");
    std::fs::write(&main, source).unwrap();
    let editor = t.ide.open_file(&mut t.app, &main, None).unwrap();
    t.app.focus(editor);
    t.app.find_mut::<CodeWindow>(editor).unwrap().goto(8, 1);
    t.cmd(CM_BREAKPOINT);
    t.cmd(CM_DEBUG);
    let wait = |t: &mut T, text: &str| {
        let start = std::time::Instant::now();
        loop {
            t.pump();
            let found = t.ide.debug_window.and_then(|id| t.app.find::<DebugWindow>(id)).is_some_and(|window| {
                window.status().contains(text)
                    || [window.list_id, window.locals_id]
                        .iter()
                        .any(|id| window.win.group.find::<ListBox>(*id).is_some_and(|list| list.items.iter().any(|row| row.contains(text))))
            });
            if found {
                break;
            }
            assert!(start.elapsed().as_secs() < 15, "waiting for {text}; {}\n{:?}", t.screen(), messages(t));
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    };
    let marked_line = |t: &T| {
        t.screen().lines().find_map(|line| {
            let (_, rest) = line.split_once('▶')?;
            rest.split_once('│')?.0.trim().parse::<usize>().ok()
        })
    };
    wait(&mut t, "caller");
    assert_eq!(t.app.find::<CodeWindow>(editor).unwrap().editor().fe.editor.cursor().line, 7);
    assert_eq!(marked_line(&t), Some(8), "{}", t.screen());
    let check_debug_bar = |t: &T| {
        let screen = t.screen();
        let bar = screen.lines().last().unwrap();
        for action in ["Alt+F11 Через", "F11 Внутрь", "Shift+F11 Наружу", "Ctrl+F11 Продолжить", "Ctrl+F7 Стоп"] {
            assert!(bar.contains(action), "{action}: {bar}");
        }
    };
    check_debug_bar(&t);
    t.key(panel_key('6'));
    check_debug_bar(&t);
    t.key(panel_key('0'));

    t.key(kb::alt_f(11));
    wait(&mut t, "main.rs:9");
    assert_eq!(marked_line(&t), Some(9));
    assert!(t.screen().contains('♦'), "точка останова должна остаться");
    t.cmd(CM_DEBUG_STEP_IN);
    wait(&mut t, "increment");
    wait(&mut t, "value");
    let executed = marked_line(&t).expect("отметка внутри increment");
    assert!(executed <= 3);

    // Выбор вызывающего кадра меняет исходник и локальные значения,
    // однако отметка остаётся на исполняемой строке верхнего кадра.
    t.key(panel_key('6'));
    assert!(t.screen().contains("[Стек]"));
    assert!(t.screen().contains("main.rs:9"));
    t.keys(&[kb::key(Key::Down), kb::ENTER]);
    wait(&mut t, "caller");
    assert_eq!(t.app.find::<CodeWindow>(editor).unwrap().editor().fe.editor.cursor().line, 8);
    assert_eq!(marked_line(&t), Some(executed));

    t.key(panel_key('6'));
    t.key(kb::key(Key::Tab));
    assert!(t.screen().contains("[Переменные]"));
    assert!(t.screen().lines().any(|line| line.contains("caller") && line.contains(" = 41")), "{}", t.screen());
    assert!(!t.screen().contains("demo::increment"));
    t.key(KeyEvent::new(Key::Tab, Mods::SHIFT));
    assert!(t.screen().contains("[Стек]"));

    t.cmd(CM_DEBUG_STEP_OUT);
    wait(&mut t, "> demo::main");
    t.key(kb::ctrl_f(11));
    wait(&mut t, "Программа выполняется");
    let screen = t.screen();
    let bar = screen.lines().last().unwrap();
    assert!(bar.contains("Ctrl+F7 Стоп"), "{bar}");
    assert!(!bar.contains("Ctrl+F11 Продолжить"), "{bar}");
    assert_eq!(marked_line(&t), None);
    t.key(panel_key('6'));
    assert!(!t.screen().contains("demo::main"));
    t.key(kb::key(Key::Tab));
    assert!(!t.screen().contains("caller"));

    t.cmd(CM_DEBUG_PAUSE);
    wait(&mut t, "Остановлено:");
    t.key(kb::ctrl_f(7));
    wait(&mut t, "Сессия завершена");
    assert!(!t.screen().lines().last().unwrap().contains("Ctrl+F7 Стоп"));
    t.key(panel_key('0'));
    assert_eq!(marked_line(&t), None);
    let pid: usize = std::fs::read_to_string(t.dir.join("debuggee.pid")).unwrap().parse().unwrap();
    let pid = sysinfo::Pid::from(pid);
    let mut system = sysinfo::System::new();
    let start = std::time::Instant::now();
    loop {
        system.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
        if system.process(pid).is_none() {
            break;
        }
        assert!(start.elapsed().as_secs() < 3, "debuggee still running: {pid}");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

fn panel_key(digit: char) -> KeyEvent {
    KeyEvent::new(Key::Char(digit), Mods { ctrl: true, alt: true, shift: false })
}

#[test]
fn compact_panel_shortcuts_open_switch_and_return_to_the_same_editor() {
    let mut t = T::compact("compact_panel_keys");
    let source = format!("{}\n", "abcdefghijklmnopqrstuvwxyz".repeat(7)).repeat(100);
    let primary = t.dir.join("src/main.rs");
    let secondary = t.dir.join("note.txt");
    std::fs::write(&primary, &source).unwrap();
    std::fs::write(&secondary, "другой файл\n").unwrap();
    let primary = t.ide.open_file(&mut t.app, &primary, None).unwrap();
    let secondary = t.ide.open_file(&mut t.app, &secondary, None).unwrap();
    t.key(kb::alt('1'));
    assert_eq!(Ide::current_window(&t.app), Some(primary));
    t.key(kb::alt('2'));
    assert_eq!(Ide::current_window(&t.app), Some(secondary));
    // Последний редактор выбирается по фокусу, а не по порядку открытия.
    t.app.focus(primary);
    let editor = t.app.find_mut::<CodeWindow>(primary).unwrap();
    editor.goto(61, 110);
    let state = |t: &T| {
        let editor = t.app.find::<CodeWindow>(primary).unwrap().editor();
        (editor.fe.editor.cursor(), editor.fe.editor.delta)
    };
    let expected = state(&t);
    assert!(expected.1.x == 0 && expected.1.y > 0, "{expected:?}");
    let panel_id = |t: &T, key| match key {
        '1' => t.ide.project_win,
        '2' => t.ide.messages,
        '3' => t.ide.problems,
        '4' => t.ide.search_results,
        '5' => t.ide.test_results,
        '6' => t.ide.debug_window,
        _ => unreachable!(),
    };

    for key in ['1', '2', '3', '4', '5', '6'] {
        t.key(panel_key(key));
        let panel = panel_id(&t, key).unwrap_or_else(|| panic!("Ctrl+Alt+{key} не открыл окно"));
        assert_eq!(Ide::current_window(&t.app), Some(panel), "Ctrl+Alt+{key}");
        let screen = t.screen();
        let status = screen.lines().last().unwrap();
        assert!(status.contains("Ctrl+Alt+0"), "{status}");
        assert!(!status.contains("F9 Собрать"), "{status}");
        assert_eq!(t.app.group.view(panel).unwrap().vs().bounds(), t.app.desktop().group.vs.extent());
        t.key(panel_key('0'));
        assert_eq!(Ide::current_window(&t.app), Some(primary));
        assert_eq!(state(&t), expected);
        t.key(panel_key(key));
        assert_eq!(Ide::current_window(&t.app), Some(panel));
        t.key(kb::ALT_F3);
        assert!(t.app.group.view(panel).is_none());
        t.key(panel_key(key));
        let reopened = panel_id(&t, key).unwrap();
        assert_ne!(reopened, panel);
        assert_eq!(Ide::current_window(&t.app), Some(reopened));
        t.key(panel_key('0'));
        assert_eq!(Ide::current_window(&t.app), Some(primary));
        assert_eq!(state(&t), expected);
    }
    t.key(kb::ALT_F3);
    t.key(panel_key('2'));
    t.key(panel_key('0'));
    assert_eq!(Ide::current_window(&t.app), Some(secondary));
}

#[test]
fn compact_panel_shortcuts_keep_search_and_test_list_positions() {
    use ride::toolwins::{SearchResultsWindow, TestResultsWindow};

    let mut t = T::compact("compact_result_keys");
    let source = t.dir.join("src/main.rs");
    let mut code = "fn main() {}\n".to_string();
    for index in 0..32 {
        code.push_str(&format!("#[test]\nfn case_{index:02}() {{}}\n"));
    }
    std::fs::write(&source, &code).unwrap();
    let editor = t.ide.open_file(&mut t.app, &source, None).unwrap();

    t.app.put_event(Event::command_event(CM_FIND_FILES));
    for key in t.typed("fn case_") {
        t.app.put_event(Event::KeyDown(key));
    }
    t.app.put_event(Event::command_event(cm::OK));
    let search = t.wait_for_search_results("— Найдено: 32 в файлах: 1");
    assert_eq!(Ide::current_window(&t.app), Some(editor));
    t.key(panel_key('4'));
    let screen = t.screen();
    let bar = screen.lines().last().unwrap();
    assert!(bar.contains("Enter К исходнику") && bar.contains("Ctrl+Alt+0 К редактору"), "{bar}");
    let search_items = |t: &T| {
        let w = t.app.find::<SearchResultsWindow>(search).unwrap();
        w.win.group.find::<ListBox>(w.list_id).unwrap().items.clone()
    };
    assert!(search_items(&t).iter().any(|row| row.contains("▼ [32]") && row.contains("main.rs")));
    t.key(kb::key(Key::Char(' ')));
    assert!(search_items(&t).iter().any(|row| row.contains("▶ [32]")));
    assert!(!search_items(&t).iter().any(|row| row.contains("fn case_31")));
    t.key(kb::key(Key::Right));
    assert!(search_items(&t).iter().any(|row| row.contains("fn case_31")));
    t.keys(&[KeyEvent::new(Key::End, Mods::CTRL), kb::key(Key::Up)]);
    let search_position = |t: &T| {
        let w = t.app.find::<SearchResultsWindow>(search).unwrap();
        let l = w.win.group.find::<ListBox>(w.list_id).unwrap();
        (l.focused, l.top_item)
    };
    let expected = search_position(&t);
    assert!(expected.0 > 20 && expected.1 > 0, "{expected:?}");
    t.key(panel_key('0'));
    assert_eq!(Ide::current_window(&t.app), Some(editor));
    t.key(panel_key('4'));
    assert_eq!(search_position(&t), expected);
    t.key(kb::ENTER);
    assert_eq!(Ide::current_window(&t.app), Some(editor));
    assert_eq!(t.app.find::<CodeWindow>(editor).unwrap().editor().fe.editor.cursor().line, 64);
    t.key(panel_key('4'));
    assert_eq!(search_position(&t), expected);
    t.key(kb::ALT_F3);
    t.key(panel_key('4'));
    let reopened = t.ide.search_results.unwrap();
    assert_ne!(reopened, search);
    assert!(t.app.find::<SearchResultsWindow>(reopened).unwrap().entries.iter().any(|e| e.text == "— Найдено: 32 в файлах: 1"));

    t.key(panel_key('0'));
    t.cmd(CM_TEST);
    t.wait_for_message("Тесты: успешно");
    let tests = t.ide.test_results.unwrap();
    assert_eq!(Ide::current_window(&t.app), Some(editor));
    t.key(panel_key('5'));
    t.keys(&[KeyEvent::new(Key::End, Mods::CTRL), kb::key(Key::Up)]);
    let test_position = |t: &T| {
        let w = t.app.find::<TestResultsWindow>(tests).unwrap();
        let l = w.win.group.find::<ListBox>(w.list_id).unwrap();
        (l.focused, l.top_item)
    };
    let expected = test_position(&t);
    assert!(expected.0 > 20 && expected.1 > 0, "{expected:?}");
    t.key(panel_key('0'));
    assert_eq!(Ide::current_window(&t.app), Some(editor));
    t.key(panel_key('5'));
    assert_eq!(Ide::current_window(&t.app), Some(tests));
    assert_eq!(test_position(&t), expected);
}

#[test]
fn compact_diagnostics_shortcut_jumps_to_the_build_error() {
    let mut t = T::compact("compact_diagnostics_keys");
    let path = t.dir.join("src/main.rs");
    std::fs::write(&path, "fn main() {\n    let _: u32 = \"ошибка\";\n}\n").unwrap();
    let editor = t.ide.open_file(&mut t.app, &path, None).unwrap();
    t.cmd(CM_CHECK);
    t.wait_for_message("Проверка: остановлено из-за ошибки");
    t.key(panel_key('3'));
    assert_eq!(Ide::current_window(&t.app), t.ide.problems);
    assert!(t.ide.problems.is_some());
    t.key(kb::ENTER);
    assert_eq!(Ide::current_window(&t.app), Some(editor));
    assert_eq!(t.app.find::<CodeWindow>(editor).unwrap().editor().fe.editor.cursor().line, 1);
}

#[test]
fn compact_quick_search_opens_a_file_from_the_command_entry_point() {
    let mut t = T::compact("quick_search_paths");
    let left = t.dir.join("src/left");
    let right = t.dir.join("src/right");
    for dir in [&left, &right] {
        std::fs::create_dir(dir).unwrap();
        std::fs::write(dir.join("sample.rs"), "fn sample() {}\n").unwrap();
    }
    // Из режима команд Ctrl+F10 переход в следующий режим ведёт к файлам.
    t.app.put_event(Event::KeyDown(kb::ctrl_f(10)));
    t.app.put_event(Event::KeyDown(kb::key(Key::Tab)));
    for key in t.typed("right/sample.rs") {
        t.app.put_event(Event::KeyDown(key));
    }
    t.app.put_event(Event::KeyDown(kb::ENTER));
    t.pump();
    let id = Ide::current_window(&t.app).unwrap();
    assert_eq!(t.app.find::<CodeWindow>(id).unwrap().path(), right.join("sample.rs"));

    // Из Ctrl+P обратно в команды, команда выполняется после закрытия окна.
    t.app.put_event(Event::KeyDown(kb::ctrl('P')));
    t.app.put_event(Event::KeyDown(KeyEvent::new(Key::Tab, Mods::SHIFT)));
    for key in t.typed("дерево проекта") {
        t.app.put_event(Event::KeyDown(key));
    }
    t.app.put_event(Event::KeyDown(kb::ENTER));
    t.pump();
    assert_eq!(Ide::current_window(&t.app), t.ide.project_win);
}

#[test]
fn compact_audit_test_status_stays_visible_and_empty_states_explain_the_outcome() {
    let mut t = T::compact("audit_test_feedback");
    let file = t.dir.join("src/main.rs");
    let suffix = "long_test_name_".repeat(7);
    let source = format!(
        "fn main() {{}}\n#[test]\nfn fail_{suffix}() {{ panic!(\"fixture\"); }}\n#[test]\nfn pass_{suffix}() {{}}\n#[test]\n#[ignore]\nfn skip_{suffix}() {{}}\n"
    );
    std::fs::write(&file, source).unwrap();
    let editor = t.ide.open_file(&mut t.app, &file, None).unwrap();
    t.cmd(CM_TEST);
    t.wait_for_message("Тесты: с ошибками");
    assert_eq!(Ide::current_window(&t.app), Some(editor));
    t.key(panel_key('5'));
    let screen = t.screen();
    let bar = screen.lines().last().unwrap();
    assert!(bar.contains("Enter К исходнику") && bar.contains("Ctrl+Alt+0 К редактору"), "{bar}");
    for status in ["[упал]", "[прошёл]", "[пропущен]"] {
        assert!(screen.lines().any(|line| line.contains(status) && line.contains('…')), "{status}: {screen}");
    }
    t.key(kb::ENTER);
    assert_eq!(Ide::current_window(&t.app), Some(editor));
    assert_eq!(t.app.find::<CodeWindow>(editor).unwrap().editor().fe.editor.cursor().line, 2);

    for (source, summary, caption) in [
        ("fn main() {}\n", "Тесты: успешно", "Тесты не найдены"),
        ("fn main() { let _: u32 = \"ошибка\"; }\n", "Тесты: с ошибками", "Сбой запуска тестов · Ctrl+Alt+2"),
    ] {
        std::fs::write(&file, source).unwrap();
        t.ide.check_disk(&mut t.app, true);
        t.cmd(CM_TEST);
        t.wait_for_message(summary);
        assert_eq!(Ide::current_window(&t.app), Some(editor));
        t.key(panel_key('5'));
        assert!(t.screen().contains(caption), "{}", t.screen());
        let screen = t.screen();
        let bar = screen.lines().last().unwrap();
        assert!(!bar.contains("Enter К исходнику") && bar.contains("Ctrl+Alt+0 К редактору"), "{bar}");
        t.key(panel_key('0'));
    }
}

fn wait_for_notes(t: &mut T, text: &str) -> ViewId {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        t.pump();
        if let Some(id) = Ide::windows::<ride::toolwins::NotesWindow>(&t.app).first().copied() {
            if t.screen().contains(text) {
                return id;
            }
        }
        assert!(std::time::Instant::now() < deadline, "{}", t.screen());
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

#[test]
fn compact_project_notes_lists_all_matches_in_closed_and_unsaved_files() {
    let mut t = T::compact("project_notes");
    let disk = t.dir.join("src/a_notes.RS");
    let draft = t.dir.join("src/b_notes.rs");
    std::fs::write(&disk, b"\xEF\xBB\xBF// to do on disk; FIX ME; Todo \xFF\r\n").unwrap();
    let saved = "// FIX removed from the buffer\n";
    std::fs::write(&draft, saved).unwrap();
    let draft_id = t.ide.open_file(&mut t.app, &draft, None).unwrap();
    let draft_text = concat!(
        r#"const S: &str = "// TODO ignored";"#,
        "\n/* start\n\n  FIXME in memory\n*/\n",
    );
    let ed = &mut t.app.find_mut::<CodeWindow>(draft_id).unwrap().editor_mut().fe.editor;
    ed.set_select(Pos::new(0, 0), Pos::new(1, 0));
    ed.insert_text(draft_text, false);
    assert!(ed.modified);

    t.keys(&[kb::alt('к'), kb::key(Key::Char('t'))]);
    let notes = wait_for_notes(&mut t, "FIXME in memory");
    let screen = t.screen();
    for location in ["a_notes.RS:1:4", "a_notes.RS:1:19", "a_notes.RS:1:27", "b_notes.rs:4:3"] {
        assert!(screen.contains(location), "{location}: {screen}");
    }
    assert_eq!(screen.matches("a_notes.RS:").count(), 3, "{screen}");
    assert!(!screen.contains("removed from the buffer"), "{screen}");
    assert!(t.app.modal_top().is_none());

    t.keys(&[kb::key(Key::Down), kb::key(Key::Down), kb::key(Key::Down), kb::ENTER]);
    assert_eq!(Ide::current_window(&t.app), Some(draft_id), "{}", t.screen());
    let ed = &t.app.find::<CodeWindow>(draft_id).unwrap().editor().fe.editor;
    assert_eq!(ed.cursor(), Pos::new(3, 2), "{}", t.screen());
    assert_eq!(ed.text(), draft_text);
    assert_eq!(std::fs::read_to_string(&draft).unwrap(), saved);

    for (row, column) in [3, 18, 26].into_iter().enumerate() {
        t.app.focus(notes);
        t.key(KeyEvent::new(Key::Home, Mods::CTRL));
        for _ in 0..row {
            t.key(kb::key(Key::Down));
        }
        t.key(kb::ENTER);
        let id = Ide::current_window(&t.app).unwrap();
        let window = t.app.find::<CodeWindow>(id).unwrap();
        assert_eq!(window.path().file_name(), disk.file_name());
        assert_eq!(window.editor().fe.editor.cursor(), Pos::new(0, column));
    }
}

#[test]
fn compact_notes_window_survives_navigation_and_is_reused_on_refresh() {
    use ride::toolwins::NotesWindow;

    let mut inner = HeadlessBackend::new(80, 24);
    inner.esc_budget = 0;
    let answers = std::rc::Rc::new(std::cell::RefCell::new(std::collections::VecDeque::new()));
    let backend = Answering { inner, answers: answers.clone(), before_read: None, answer_when: Some("Открытые окна") };
    let mut t = T::with_backend("notes_window_return", Box::new(backend));
    let path = t.dir.join("src/many.rs");
    let source: String = (0..45).map(|i| format!("// TODO note_{i:02}\n")).collect();
    std::fs::write(&path, &source).unwrap();

    t.keys(&[kb::alt('к'), kb::key(Key::Char('t'))]);
    let notes = wait_for_notes(&mut t, "note_00");
    assert_eq!(Ide::current_window(&t.app), Some(notes));
    assert!(t.app.modal_top().is_none());
    let position = |t: &T| {
        let w = t.app.find::<NotesWindow>(notes).unwrap();
        let l = w.win.group.find::<ListBox>(w.list_id).unwrap();
        (l.focused, l.top_item)
    };
    t.keys(&[kb::key(Key::PgDn), kb::key(Key::Down)]);
    let expected = position(&t);
    assert!(expected.1 > 0);
    t.key(kb::ENTER);
    let editor = Ide::current_window(&t.app).unwrap();
    assert_eq!(t.app.find::<CodeWindow>(editor).unwrap().editor().fe.editor.cursor(), Pos::new(expected.0, 3));

    answers.borrow_mut().push_back(kb::ENTER);
    t.key(kb::alt('w'));
    assert!(answers.borrow().is_empty());
    assert_eq!(Ide::current_window(&t.app), Some(notes));
    assert_eq!(position(&t), expected);

    let e = &mut t.app.find_mut::<CodeWindow>(editor).unwrap().editor_mut().fe.editor;
    e.set_select(Pos::new(expected.0, 0), Pos::new(expected.0 + 1, 0));
    e.insert_text("// TODO refreshed from buffer\n", false);
    t.keys(&[kb::alt('к'), kb::key(Key::Char('t'))]);
    assert_eq!(wait_for_notes(&mut t, "refreshed from buffer"), notes);
    assert_eq!(Ide::windows::<NotesWindow>(&t.app), [notes]);
    assert_eq!(position(&t), expected);

    let window = t.app.find::<NotesWindow>(notes).unwrap();
    let list = window.win.group.find::<ListBox>(window.list_id).unwrap();
    let scroll = window.win.group.find::<ScrollBar>(list.v_scroll.unwrap()).unwrap();
    assert_eq!(scroll.value, expected.0 as i32);
    let mouse = MouseEvent {
        pos: t.app.desktop().group.vs.origin + window.vs().origin + list.vs.origin + Point::new(2, (expected.0 - expected.1) as i32),
        buttons: tvision::event::MB_LEFT,
        double: true,
        mods: Mods::NONE,
        wheel: 0,
    };
    t.app.put_event(Event::MouseDown(mouse));
    t.app.put_event(Event::MouseUp(mouse));
    t.pump();
    assert_eq!(Ide::current_window(&t.app), Some(editor));
    assert_eq!(position(&t), expected);
}

#[test]
fn compact_comment_notes_color_only_the_marker_cells() {
    use tvision::color::{attr, attr256, palettes};

    let mut t = T::compact("comment_note_colors");
    let path = t.dir.join("src/colors.rs");
    let source = concat!(
        "// mixed to do GreenTail TODO and fIx mE RedTail
",
        "/* BlockStart

  FIXME BlockMiddle
   BlockEnd */
",
        "/* FIX ShortFix */
",
        "// TODO_item FIXED NormalTail
",
        r#"const S: &str = "// FIXME StringTail";"#, "
",
        "// PlainComment
",
        r#"const P: &str = "PlainString";"#, "
",
    );
    std::fs::write(&path, source).unwrap();
    let id = t.ide.open_file(&mut t.app, &path, None).unwrap();
    t.app.focus(id);
    let editor = t.app.find_mut::<CodeWindow>(id).unwrap().editor_mut();
    editor.hl_line = false;
    editor.hl_col = false;
    t.pump();

    for (palette, todo, fix) in [
        (palettes::APP_COLOR, attr(15, 10), attr(15, 4)),
        (palettes::GRUVBOX, attr256(231, 77), attr256(231, 160)),
    ] {
        t.app.palette = palette.to_vec();
        t.app.redraw();
        let screen = t.screen();
        let colors_at = |row_label: &str, needle: &str| {
            let (y, row) = screen.lines().enumerate().find(|(_, line)| line.contains(row_label)).unwrap_or_else(|| panic!("{row_label}: {screen}"));
            let x = tvision::text::str_width(&row[..row.find(needle).unwrap()]);
            (x..x + needle.len()).map(|x| t.app.screen().get(x, y).attr).collect::<Vec<_>>()
        };
        for (row, marker, expected) in [
            ("GreenTail", "to do", todo),
            ("GreenTail", "TODO", todo),
            ("RedTail", "fIx mE", fix),
            ("BlockMiddle", "FIXME", fix),
            ("ShortFix", "FIX", fix),
        ] {
            assert_eq!(colors_at(row, marker), vec![expected; marker.len()], "{marker}");
        }
        let plain_comment = colors_at("PlainComment", "PlainComment")[0];
        for text in ["GreenTail", "RedTail", "BlockStart", "BlockMiddle", "BlockEnd", "ShortFix", "TODO_item", "FIXED"] {
            assert_eq!(colors_at(text, text), vec![plain_comment; text.len()], "{text}");
        }
        let plain_string = colors_at("PlainString", "PlainString")[0];
        assert_eq!(colors_at("StringTail", "FIXME"), vec![plain_string; 5]);
    }
}

#[test]
fn compact_project_notes_explains_empty_results_in_the_window() {
    let mut t = T::compact("no_project_notes");
    t.keys(&[kb::alt('к'), kb::key(Key::Char('t'))]);
    let id = wait_for_notes(&mut t, "Пометки TODO и FIX не найдены");
    assert!(t.app.modal_top().is_none());
    t.key(kb::ENTER);
    assert_eq!(Ide::current_window(&t.app), Some(id));
}
