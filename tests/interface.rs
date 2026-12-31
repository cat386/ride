//! Регрессии доступности диалогов, клавиш и первого экрана.
use ride::cmds::*;
use ride::dialogs::{self, Config};
use ride::ide::{menu_bar, status_line, Ide};
use ride::ui_commands;
use tvision::platform::HeadlessBackend;
use tvision::*;

fn app(width: i32, height: i32) -> Program {
    let mut backend = HeadlessBackend::new(width, height);
    backend.esc_budget = 0;
    Program::new(Box::new(backend), Some(menu_bar()), Some(status_line()))
}

fn render<V: View>(view: V, width: i32, height: i32) -> String {
    let mut app = app(width, height);
    dialogs::insert(&mut app, view);
    app.redraw();
    app.screen_text()
}

#[test]
fn settings_sections_fit_and_preserve_hidden_values() {
    locale::set_language(locale::Language::Ru);
    let cfg =
        Config { theme: 2, cargo: "custom-cargo".into(), lsp_command: "custom-ra".into(), auto_close: false, autosave: false, ..Config::default() };
    for (width, height) in [(80, 24), (80, 25), (100, 30), (120, 40)] {
        for page in 0..4 {
            let mut d = dialogs::options_dialog(&cfg);
            d.show(page);
            let mut back = Config::default();
            dialogs::read_options(&mut back, &d.get_data());
            assert_eq!(back, cfg);
            let screen = render(d, width, height);
            assert!(screen.contains("Параметры среды"), "{screen}");
            assert!(screen.contains("Сохранить") && screen.contains("Отмена"), "page {page}: {screen}");
        }
    }
}

#[test]
fn pages_switch_by_keyboard_without_losing_edits_and_cancel_is_safe() {
    let mut app = app(80, 24);
    let mut ide = Ide::new(Config { language: tvision::locale::Language::Ru, lsp_enabled: false, ..Config::default() }, true);
    let mut d = dialogs::options_dialog(&Config::default());
    let mut values = match d.get_data() {
        Value::List(values) => values,
        _ => panic!("список параметров"),
    };
    values[2] = Value::Str("my-cargo".into());
    d.set_data(&Value::List(values.clone()));
    let id = dialogs::insert(&mut app, d);
    for key in [KeyEvent::new(Key::PgDn, Mods::CTRL), KeyEvent::new(Key::PgUp, Mods::CTRL)] {
        app.put_event(Event::KeyDown(key));
        app.pump(&mut ide);
    }
    let d = app.find::<dialogs::PagedDialog>(id).unwrap();
    assert_eq!(d.page(), 0);
    assert_eq!(d.get_data(), Value::List(values));

    // Отмена в другом разделе возвращает управление, не применяя настройки.
    app.put_event(Event::KeyDown(KeyEvent::new(Key::PgDn, Mods::CTRL)));
    app.put_event(Event::KeyDown(kb::key(Key::Esc)));
    let cfg = Config::default();
    let (result, _) = dialogs::exec(&mut app, dialogs::options_dialog(&cfg));
    assert_eq!(result, cm::CANCEL);
    assert_eq!(cfg, Config::default());
}

#[test]
fn new_project_dialog_fits_in_80_columns() {
    locale::set_language(locale::Language::Ru);
    let d = dialogs::new_project_dialog(&Config::default(), "audit");
    assert_eq!(dialogs::read_new_project(&d.get_data()).unwrap().name, "audit");
    let screen = render(d, 80, 25);
    assert!(screen.contains("Новый проект") && screen.contains("Создать") && screen.contains("Отмена"), "{screen}");
    assert!(!screen.contains("tvision-rs"), "{screen}");
}

#[test]
fn start_page_and_entire_menu_fit_in_80_columns() {
    let mut app = app(80, 25);
    let mut ide = Ide::new(Config { language: tvision::locale::Language::Ru, lsp_enabled: false, ..Config::default() }, true);
    ide.startup(&mut app, vec![]);
    app.redraw();
    let screen = app.screen_text();
    let menu = screen.lines().next().unwrap();
    for title in ["Файл", "Правка", "Код", "Проект", "Сборка", "Окно", "Справка"] {
        assert!(menu.contains(title), "{menu}");
    }
    for title in ["Новый проект", "Открыть проект", "Клонировать", "Недавние проекты"] {
        assert!(screen.contains(title), "{screen}");
    }
    assert!(!menu.contains("Форма"), "{menu}");
    assert!(ide.messages.is_none());
    assert!(!app.command_enabled(CM_BUILD));
    // Открытие нового файла убирает первый экран и возвращает инструменты.
    app.put_event(Event::command_event(cm::NEW));
    app.pump(&mut ide);
    assert_eq!(Ide::windows::<ride::codeedit::CodeWindow>(&app).len(), 1);
    assert!(!app.screen_text().contains("Недавние проекты"));
}

#[test]
fn global_shortcuts_are_unambiguous_and_help_uses_the_same_registry() {
    let specs = ui_commands::commands();
    for (i, a) in specs.iter().enumerate() {
        for b in &specs[i + 1..] {
            if a.key == b.key {
                assert!(!a.context.is_empty() && !b.context.is_empty() && a.context != b.context, "{} / {}", a.title, b.title);
            }
        }
    }
    assert_eq!(ui_commands::spec(cm::REPLACE).key, kb::ctrl('H'));
    assert_eq!(ui_commands::spec(cm::CLOSE).key, kb::ALT_F3);
    assert_eq!(ui_commands::spec(CM_GOTO_DEF).key, kb::f(12));
    let help = ui_commands::help_keys();
    assert!(help.contains("Ctrl+H") && help.contains("F12"));
    assert!(!help.contains('~'));
    HelpFile::parse(&ride::ide::HELP_SOURCE.replace("{{COMMAND_KEYS}}", &help)).unwrap();
}

#[test]
fn menu_mnemonics_do_not_hide_other_items() {
    fn check(menu: &Menu) {
        let mut used = std::collections::HashMap::new();
        for item in &menu.items {
            if let Some(letter) = tvision::text::hotkey(item.name()) {
                let letter = letter.to_lowercase().collect::<String>();
                if let Some(previous) = used.insert(letter, item.name()) {
                    panic!("duplicate menu mnemonic: {previous} / {}", item.name());
                }
            }
            if let MenuItem::SubMenu { menu, .. } = item {
                check(menu);
            }
        }
    }
    for language in [locale::Language::Ru, locale::Language::En] {
        locale::set_language(language);
        check(&menu_bar());
    }
}

#[test]
fn settings_page_buttons_and_dialog_help_fit_in_80_columns() {
    locale::set_language(locale::Language::Ru);
    for page in 0..4 {
        let mut dialog = dialogs::options_dialog(&Config::default());
        dialog.show(page);
        let screen = render(dialog, 80, 25);
        for text in ["Общие", "Инструменты", "Серверы", "Редактор", "Сохранить", "Отмена"] {
            assert!(screen.contains(text), "{text}: {screen}");
        }
        assert!(!screen.contains("F9 Собрать"), "{screen}");
    }
}

#[test]
fn compact_layout_keeps_settings_dialogs_inside_the_desktop() {
    locale::set_language(locale::Language::Ru);
    fn check<V: View>(view: V, buttons: &[&str]) {
        let mut a = app(80, 24);
        let id = dialogs::insert(&mut a, view);
        a.redraw();
        let bounds = a.find::<V>(id).unwrap().vs().bounds();
        let desktop = &a.desktop().group.vs;
        assert!(bounds.a.x >= 0 && bounds.a.y >= 0 && bounds.b.x <= desktop.size.x && bounds.b.y <= desktop.size.y, "{bounds:?}");
        let screen = a.screen_text();
        for button in buttons {
            assert!(screen.contains(button), "{button}: {screen}");
        }
        let bottom = (desktop.origin.y + bounds.b.y - 1) as usize;
        assert!(screen.lines().nth(bottom).unwrap().contains('╚'), "{screen}");
    }

    check(
        dialogs::build_options_dialog(&ride::model::BuildOptions::default(), &["demo".into()], &["bin:demo".into()]),
        &["Параметры сборки", "Цель Cargo", "Сохранить и собрать", "Отмена"],
    );
    check(dialogs::options_dialog(&Config::default()), &["Параметры среды", "Сохранить", "Отмена"]);
}

#[test]
fn compact_layout_shows_editor_and_messages_at_full_width() {
    use ride::codeedit::CodeWindow;
    use ride::toolwins::{MessagesWindow, ProjectWindow};

    let mut a = app(80, 24);
    let mut ide = Ide::new(Config { language: tvision::locale::Language::Ru, lsp_enabled: false, ..Config::default() }, true);
    ide.startup(&mut a, vec![]);
    let editor = ide.open_file(&mut a, std::path::Path::new(""), None).unwrap();
    let desktop = a.desktop().group.vs.extent();
    assert_eq!(a.find::<CodeWindow>(editor).unwrap().vs().bounds(), desktop);
    for line in 1..=8 {
        ide.say(&mut a, &format!("Запись журнала {line}"));
    }
    a.redraw();
    assert_eq!(Ide::current_window(&a), Some(editor));
    assert!(!a.screen_text().contains("Запись журнала"));
    a.put_event(Event::command_event(CM_SHOW_MESSAGES));
    a.pump(&mut ide);
    a.redraw();
    let messages = ide.messages.unwrap();
    assert_eq!(Ide::current_window(&a), Some(messages));
    let pane = a.find::<MessagesWindow>(messages).unwrap();
    assert_eq!(pane.vs().bounds(), desktop);
    assert!(a.screen_text().lines().filter(|l| l.contains("Запись журнала")).count() >= 5);

    a.put_event(Event::command_event(CM_SHOW_PROJECT));
    a.pump(&mut ide);
    a.redraw();
    let tree = ide.project_win.unwrap();
    assert_eq!(Ide::current_window(&a), Some(tree));
    assert_eq!(a.find::<ProjectWindow>(tree).unwrap().vs().bounds(), desktop);
    assert!(!a.screen_text().contains("Запись журнала"));
    // Переключение с клавиатуры не закрывает панели и не теряет журнал.
    for _ in 0..3 {
        if Ide::current_window(&a) == Some(editor) {
            break;
        }
        a.put_event(Event::KeyDown(kb::F6));
        a.pump(&mut ide);
    }
    assert_eq!(Ide::current_window(&a), Some(editor));
    assert_eq!(a.find::<MessagesWindow>(messages).unwrap().entries.len(), 8);
}

#[test]
fn compact_layout_restores_wide_bounds_and_editor_position_after_resize() {
    use ride::codeedit::CodeWindow;
    use tvision::platform::RawEvent;

    let wide_size = Point::new(120, 40);
    let mut backend = HeadlessBackend::new(wide_size.x, wide_size.y);
    backend.esc_budget = 0;
    backend.input.push_back(RawEvent::Resize(Point::new(80, 24)));
    backend.input.push_back(RawEvent::Resize(wide_size));
    let mut a = Program::new(Box::new(backend), Some(menu_bar()), Some(status_line()));
    let mut ide = Ide::new(Config { language: tvision::locale::Language::Ru, lsp_enabled: false, ..Config::default() }, true);
    ide.startup(&mut a, vec![]);
    let id = ide.open_file(&mut a, std::path::Path::new(""), None).unwrap();
    let wide = Rect::new(3, 2, 89, 29);
    let editor = a.find_mut::<CodeWindow>(id).unwrap();
    editor.change_bounds(wide);
    let source = "let value = 42;\n".repeat(90);
    editor.editor_mut().fe.editor.insert_text(&source, false);
    editor.goto(55, 4);
    editor.editor_mut().fe.editor.scroll_to(0, 40);
    let cursor = editor.editor().fe.editor.cursor();
    let scroll = editor.editor().fe.editor.delta;
    let messages = ide.messages.unwrap();
    let wide_messages = a.group.view(messages).unwrap().vs().bounds();
    AppHandler::idle(&mut ide, &mut a);

    let step_to = |a: &mut Program, ide: &mut Ide, size: Point| {
        for _ in 0..20 {
            a.step(ide);
            if a.desktop().group.vs.size == size {
                return;
            }
        }
        panic!("Размер рабочего стола не изменился до {size:?}");
    };
    step_to(&mut a, &mut ide, Point::new(80, 22));
    assert_eq!(a.find::<CodeWindow>(id).unwrap().vs().bounds(), a.desktop().group.vs.extent());
    assert_eq!(a.group.view(messages).unwrap().vs().bounds(), a.desktop().group.vs.extent());
    assert_eq!(Ide::current_window(&a), Some(id));
    step_to(&mut a, &mut ide, Point::new(120, 38));
    let editor = a.find::<CodeWindow>(id).unwrap();
    assert_eq!(editor.vs().bounds(), wide);
    assert_eq!(a.group.view(messages).unwrap().vs().bounds(), wide_messages);
    assert_eq!(Ide::current_window(&a), Some(id));
    assert_eq!(editor.editor().fe.editor.cursor(), cursor);
    assert_eq!(editor.editor().fe.editor.delta, scroll);
    assert!(editor.editor().fe.editor.modified);
    assert_eq!(editor.editor().fe.editor.text(), source);
}

#[test]
fn editor_soft_wrap_realigns_arguments_without_changing_selection_or_file() {
    use ride::codeedit::CodeWindow;
    use tvision::platform::RawEvent;

    let wide_size = Point::new(120, 40);
    let mut backend = HeadlessBackend::new(wide_size.x, wide_size.y);
    backend.esc_budget = 0;
    backend.input.push_back(RawEvent::Resize(Point::new(80, 24)));
    backend.input.push_back(RawEvent::Resize(wide_size));
    let mut app = Program::new(Box::new(backend), Some(menu_bar()), Some(status_line()));
    let mut ide = Ide::new(Config { language: tvision::locale::Language::Ru, lsp_enabled: false, ..Config::default() }, true);
    ide.startup(&mut app, vec![]);
    let dir = std::env::temp_dir().join(format!("ride_soft_wrap_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("wrap.txt");
    let prefix = format!("{}\t", "word ".repeat(17));
    let call = format!("\t{}(界, {}continued)\n", "n".repeat(59), "argument_".repeat(5));
    let source = format!("{prefix}界e\u{301}👩‍💻 tail\n{call}");
    std::fs::write(&path, &source).unwrap();
    let id = ide.open_file(&mut app, &path, None).unwrap();
    let window = app.find_mut::<CodeWindow>(id).unwrap();
    window.change_bounds(Rect::new(1, 1, 114, 35));
    let ed = &mut window.editor_mut().fe.editor;
    ed.set_select(Pos::new(0, prefix.len()), Pos::new(0, prefix.len() + 6));
    let expected = (ed.cursor(), ed.selection(), ed.revision());
    AppHandler::idle(&mut ide, &mut app);

    let step_to = |app: &mut Program, ide: &mut Ide, size: Point| {
        for _ in 0..20 {
            app.step(ide);
            if app.desktop().group.vs.size == size {
                return;
            }
        }
        panic!("Размер рабочего стола не изменился до {size:?}");
    };
    let check = |app: &Program| {
        let ed = &app.find::<CodeWindow>(id).unwrap().editor().fe.editor;
        assert_eq!((ed.cursor(), ed.selection(), ed.revision()), expected);
        assert_eq!(ed.text(), source);
        assert!(!ed.modified);
        assert_eq!(ed.delta.x, 0);
        let screen = app.screen_text();
        let tail = screen.lines().position(|row| row.contains("tail")).unwrap_or_else(|| panic!("{screen}"));
        let start = screen.lines().position(|row| row.contains("word word")).unwrap();
        let arguments = screen.lines().find(|row| row.contains("argument_")).unwrap();
        let argument_x = arguments.find("argument_").unwrap();
        let indent = tvision::text::str_width(&arguments[..argument_x]) as i32
            - app.find::<CodeWindow>(id).unwrap().vs().origin.x
            - app.desktop().group.vs.origin.x
            - ed.vs.origin.x;
        (tail - start, indent)
    };

    step_to(&mut app, &mut ide, Point::new(80, 22));
    app.redraw();
    assert_eq!(check(&app), (1, 8));
    step_to(&mut app, &mut ide, Point::new(120, 38));
    app.redraw();
    assert_eq!(check(&app), (0, 64));
    app.put_event(Event::command_event(cm::SAVE));
    app.pump(&mut ide);
    assert_eq!(std::fs::read(&path).unwrap(), source.as_bytes());
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn horizontal_scroll_follows_cursor_and_updates_range_on_resize() {
    use ride::codeedit::CodeWindow;
    use tvision::platform::RawEvent;

    let mut backend = HeadlessBackend::new(80, 24);
    backend.esc_budget = 0;
    backend.input.push_back(RawEvent::Resize(Point::new(120, 40)));
    let mut app = Program::new(Box::new(backend), Some(menu_bar()), Some(status_line()));
    let mut ide = Ide::new(Config { language: tvision::locale::Language::Ru, lsp_enabled: false, wrap_lines: false, ..Config::default() }, true);
    ide.startup(&mut app, vec![]);
    let id = ide.open_file(&mut app, std::path::Path::new(""), None).unwrap();
    let source = format!("\t{}界TAIL\nnext_line\n", "x".repeat(145));
    let editor = &mut app.find_mut::<CodeWindow>(id).unwrap().editor_mut().fe.editor;
    editor.set_text(&source);
    let at = Pos::new(0, editor.line(0).chars().count());
    editor.set_select(Pos::new(0, at.col - 4), at);
    editor.track_cursor(false);
    let expected = (editor.cursor(), editor.selection(), editor.revision());
    let offset = editor.delta.x;
    assert!(offset > 0);
    app.redraw();
    assert!(app.screen_text().contains("界TAIL"));

    for _ in 0..20 {
        app.step(&mut ide);
        if app.desktop().group.vs.size == Point::new(120, 38) {
            break;
        }
    }
    app.pump(&mut ide);
    assert_eq!(app.desktop().group.vs.size, Point::new(120, 38));
    let ed = &app.find::<CodeWindow>(id).unwrap().editor().fe.editor;
    assert_eq!((ed.cursor(), ed.selection(), ed.revision()), expected);
    assert_eq!(ed.text(), source);
    assert!(ed.delta.x < offset);
    assert!((0..ed.vs.size.x).contains(&ed.vs.cursor.x));
    let bar = app.find::<ScrollBar>(ed.h_scroll.unwrap()).unwrap();
    assert_eq!(bar.max, ed.col_to_x(at.line, at.col) as i32 + 1 - ed.vs.size.x);
    assert_eq!(bar.value, ed.delta.x);
    assert!(app.screen_text().contains("界TAIL"));
}

#[test]
fn compact_settings_switch_english_and_russian_without_replacing_windows() {
    use ride::codeedit::CodeWindow;
    use ride::toolwins::{MessagesWindow, NotesWindow};
    use tvision::locale::Language;

    let mut app = app(80, 24);
    let mut ide = Ide::new(Config { lsp_enabled: false, ..Config::default() }, true);
    let base = std::env::temp_dir().join(format!("ride_ui_language_{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let mut project = ride::model::Project::create(&base, "locale_test").unwrap();
    project.open_files.clear();
    project.save().unwrap();
    ide.startup(&mut app, vec![project.file().display().to_string()]);
    app.put_event(Event::command_event(CM_PROJECT_NOTES));
    app.pump(&mut ide);
    let notes = Ide::windows::<NotesWindow>(&app)[0];
    let editor = ide.open_file(&mut app, std::path::Path::new(""), None).unwrap();
    let buffer = "// Русский комментарий\n".repeat(26);
    let e = &mut app.find_mut::<CodeWindow>(editor).unwrap().editor_mut().fe.editor;
    e.set_text(&buffer);
    e.set_select(Pos::new(23, 4), Pos::new(24, 6));
    e.track_cursor(false);
    let before = (e.cursor(), e.selection(), e.delta, e.revision());

    app.put_event(Event::command_event(CM_KEYS));
    app.pump(&mut ide);
    let help = Ide::windows::<HelpWindow>(&app)[0];
    let help_text = |app: &Program| app.find::<HelpWindow>(help).unwrap().viewer().text_lines().join("\n");
    assert!(help_text(&app).contains("Keyboard shortcuts"));
    let messages = ide.messages.unwrap();
    ide.say(&mut app, "Cargo: Сторонний вывод");
    app.focus(editor);
    app.redraw();
    let screen = app.screen_text();
    assert!(screen.lines().next().unwrap().contains("File"));
    assert!(screen.contains("Untitled") && screen.contains("Save"), "{screen}");
    assert_eq!(app.find::<NotesWindow>(notes).unwrap().win.title, "TODO and FIX");

    let switch = |app: &mut Program, ide: &mut Ide, direction| {
        app.put_event(Event::command_event(CM_OPTIONS));
        for key in [Key::Tab, Key::Tab, direction, Key::Enter] {
            app.put_event(Event::KeyDown(kb::key(key)));
        }
        app.pump(ide);
        app.pump(ide);
    };
    switch(&mut app, &mut ide, Key::Up);
    assert_eq!(ide.cfg.language, Language::Ru, "{}", app.screen_text());
    assert_eq!(app.find::<NotesWindow>(notes).unwrap().win.title, "TODO и FIX");
    assert!(help_text(&app).contains("Клавиши"));
    let message_panel = app.find::<MessagesWindow>(messages).unwrap();
    assert_eq!(message_panel.win.title, "Сообщения");
    assert!(message_panel.entries.iter().any(|entry| entry.text.starts_with("Открыт проект")));
    let screen = app.screen_text();
    assert!(screen.lines().next().unwrap().contains("Файл"));
    assert!(screen.contains("Без имени") && screen.contains("Сохранить"), "{screen}");
    assert_eq!(Ide::current_window(&app), Some(editor));

    switch(&mut app, &mut ide, Key::Down);
    assert_eq!(ide.cfg.language, Language::En, "{}", app.screen_text());
    assert_eq!(app.find::<NotesWindow>(notes).unwrap().win.title, "TODO and FIX");
    let e = &app.find::<CodeWindow>(editor).unwrap().editor().fe.editor;
    assert_eq!((e.cursor(), e.selection(), e.delta, e.revision()), before);
    assert_eq!(e.text(), buffer);
    assert_eq!(Ide::current_window(&app), Some(editor));
    assert!(help_text(&app).contains("Keyboard shortcuts"));
    let entries = &app.find::<MessagesWindow>(messages).unwrap().entries;
    assert!(entries.iter().any(|entry| entry.text == "Cargo: Сторонний вывод"));
    assert!(entries.iter().any(|entry| entry.text.starts_with("Opened project")));
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn language_control_and_settings_tabs_fit_in_both_languages_at_80x24() {
    for (language, words) in [
        (locale::Language::En, ["Settings", "Interface language", "General", "Tools", "Servers", "Editor", "Save", "Cancel"]),
        (locale::Language::Ru, ["Параметры среды", "Язык интерфейса", "Общие", "Инструменты", "Серверы", "Редактор", "Сохранить", "Отмена"]),
    ] {
        locale::set_language(language);
        let cfg = Config { language, ..Config::default() };
        let screen = render(dialogs::options_dialog(&cfg), 80, 24);
        for word in words.into_iter().chain(["Русский", "English"]) {
            assert!(screen.contains(word), "{word}: {screen}");
        }
    }
}
