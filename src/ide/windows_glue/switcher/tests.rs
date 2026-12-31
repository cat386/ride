use super::*;
use crate::cmds::CM_GOTO_OPEN_WINDOW;
use crate::dialogs::Config;
use crate::ide::{menu_bar, status_line};
use crate::model::Project;
use tvision::platform::HeadlessBackend;
use tvision::{kb, Event, Info, Key};

fn app() -> Program {
    Program::new(Box::new(HeadlessBackend::new(100, 30)), Some(menu_bar()), Some(status_line()))
}

/// Выполнить «Открытые окна», заранее положив в очередь клавиши для диалога.
/// Возвращает последний кадр, нарисованный при открытом диалоге.
fn switch(ide: &mut Ide, app: &mut Program, keys: &[Key]) -> String {
    for &k in keys {
        app.put_event(Event::KeyDown(kb::key(k)));
    }
    assert!(ide.command(app, CM_GOTO_OPEN_WINDOW, &Info::None));
    app.screen_text()
}

fn names(ide: &Ide, app: &Program) -> Vec<String> {
    ide.open_files(app).into_iter().map(|f| f.name).collect()
}

#[test]
fn switcher_lists_search_results_until_closed() {
    let mut app = app();
    let mut ide = Ide::new(Config { language: tvision::locale::Language::Ru, lsp_enabled: false, ..Config::default() }, true);
    ide.startup(&mut app, vec![]);
    let editor = ide.open_file(&mut app, Path::new(""), None).unwrap();
    let results = dialogs::insert(&mut app, SearchResultsWindow::new(tvision::Rect::new(0, 10, 70, 24)));
    ide.search_results = Some(results);
    app.focus(editor);

    let screen = switch(&mut ide, &mut app, &[Key::Esc]);
    assert!(screen.contains("║   Результаты поиска "), "{screen}");
    switch(&mut ide, &mut app, &[Key::Enter]);
    assert_eq!(Ide::current_window(&app), Some(results));
    switch(&mut ide, &mut app, &[Key::Enter]);
    assert_eq!(Ide::current_window(&app), Some(editor));
    switch(&mut ide, &mut app, &[Key::Enter]);
    assert_eq!(Ide::current_window(&app), Some(results));

    app.put_event(Event::command_event(tvision::cm::CLOSE));
    app.pump(&mut ide);
    assert!(app.find::<SearchResultsWindow>(results).is_none());
    let screen = switch(&mut ide, &mut app, &[Key::Esc]);
    assert!(screen.contains("Открытые окна"), "{screen}");
    assert!(!screen.contains("Результаты поиска"), "{screen}");
}

#[test]
fn switcher_lists_files_and_moves_focus() {
    let root = std::env::temp_dir().join(format!("ride-switcher-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("proj")).unwrap();
    let project = Project::create(&root.join("proj"), "demo").unwrap();
    let main = project.dir.join("src/main.rs");
    let util = project.dir.join("src/util.rs");
    // Такой абсолютный путь длиннее строки списка даже при коротком TEMP.
    let outside = root.join("external".repeat(12)).join("outside.rs");
    std::fs::create_dir_all(outside.parent().unwrap()).unwrap();
    std::fs::write(&util, "pub fn util() {}\n").unwrap();
    std::fs::write(&outside, "fn outside() {}\n").unwrap();

    let mut app = app();
    let mut ide = Ide::new(Config { language: tvision::locale::Language::Ru, lsp_enabled: false, ..Config::default() }, true);
    ide.startup(&mut app, vec![project.file().display().to_string()]);
    let main_id = ide.open_file(&mut app, &main, None).unwrap();
    let util_id = ide.open_file(&mut app, &util, None).unwrap();
    let outside_id = ide.open_file(&mut app, &outside, None).unwrap();
    assert_eq!(Ide::current_window(&app), Some(outside_id));

    // Порядок: текущее окно, затем как лежат на столе; пути — от корня
    // проекта, у файла вне проекта — полный.
    let files = ide.open_files(&app);
    assert_eq!(files.iter().map(|f| f.id).collect::<Vec<_>>(), [outside_id, util_id, main_id]);
    let sep = std::path::MAIN_SEPARATOR;
    assert_eq!(files[1].path, format!("src{sep}util.rs"));
    assert_eq!(files[2].path, format!("src{sep}main.rs"));
    assert!(std::path::Path::new(&files[0].path).is_absolute(), "{}", files[0].path);
    assert!(files.iter().all(|f| !f.modified));

    // Esc: список показан, текущее окно прежнее.
    let screen = switch(&mut ide, &mut app, &[Key::Esc]);
    assert!(screen.contains("Открытые окна"), "{screen}");
    let rows: Vec<&str> = screen.lines().filter(|l| l.contains('║')).collect();
    let row_of = |name: &str| rows.iter().position(|l| l.contains(&format!("║   {name} "))).unwrap_or_else(|| panic!("{name}\n{screen}"));
    assert!(row_of("outside.rs") < row_of("util.rs") && row_of("util.rs") < row_of("main.rs"), "{screen}");
    assert_eq!(Ide::current_window(&app), Some(outside_id));

    // Enter сразу: выбрано предыдущее окно (вторая строка).
    switch(&mut ide, &mut app, &[Key::Enter]);
    assert_eq!(Ide::current_window(&app), Some(util_id));
    assert_eq!(names(&ide, &app), ["util.rs", "outside.rs", "main.rs"]);

    // ↓ и Enter: третья строка — main.rs, она наверху и с фокусом.
    switch(&mut ide, &mut app, &[Key::Down, Key::Enter]);
    assert_eq!(Ide::current_window(&app), Some(main_id));
    let top = app.desktop().group.children.iter().rev().find(|c| c.as_any().is::<CodeWindow>()).map(|c| c.vs().id);
    assert_eq!(top, Some(main_id));
    assert_eq!(names(&ide, &app), ["main.rs", "util.rs", "outside.rs"]);

    // Отметка видна даже рядом со строкой с длинным абсолютным путём.
    app.find_mut::<CodeWindow>(util_id).unwrap().editor_mut().fe.editor.insert_text("// правка\n", false);
    let files = ide.open_files(&app);
    assert_eq!(files.iter().map(|f| f.modified).collect::<Vec<_>>(), [false, true, false]);
    let rows = open_file_rows(&files);
    assert!(rows[1].starts_with("* util.rs") && rows[0].starts_with("  main.rs"), "{rows:?}");
    let screen = switch(&mut ide, &mut app, &[Key::Esc]);
    assert!(screen.contains("║ * util.rs"), "{screen}");
    assert!(screen.contains("║   main.rs"), "{screen}");
    assert_eq!(Ide::current_window(&app), Some(main_id));

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn switcher_shows_untitled_and_message_without_files() {
    let mut app = app();
    let mut ide = Ide::new(Config { language: tvision::locale::Language::Ru, lsp_enabled: false, ..Config::default() }, true);
    ide.startup(&mut app, vec![]);
    assert!(ide.open_files(&app).is_empty());
    let screen = switch(&mut ide, &mut app, &[Key::Enter]);
    assert!(screen.contains("Открытых файлов нет"), "{screen}");
    assert!(!screen.contains("Открытые окна"), "{screen}");

    // Новый файл «без имени» тоже в списке; единственная строка выбрана.
    let id = ide.open_file(&mut app, std::path::Path::new(""), None).unwrap();
    let files = ide.open_files(&app);
    assert_eq!(files.len(), 1);
    assert_eq!((files[0].id, files[0].name.as_str(), files[0].path.as_str()), (id, "Без имени", ""));
    switch(&mut ide, &mut app, &[Key::Enter]);
    assert_eq!(Ide::current_window(&app), Some(id));
}
