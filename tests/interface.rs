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
    let cfg =
        Config { theme: 2, cargo: "custom-cargo".into(), lsp_command: "custom-ra".into(), auto_close: false, autosave: false, ..Config::default() };
    for (width, height) in [(80, 25), (100, 30), (120, 40)] {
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
    let mut app = app(80, 25);
    let mut ide = Ide::new(Config { lsp_enabled: false, ..Config::default() }, true);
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
    let d = dialogs::new_project_dialog(&Config::default(), "audit");
    assert_eq!(dialogs::read_new_project(&d.get_data()).unwrap().name, "audit");
    let screen = render(d, 80, 25);
    assert!(screen.contains("Новый проект") && screen.contains("Создать") && screen.contains("Отмена"), "{screen}");
    assert!(!screen.contains("tvision-rs"), "{screen}");
}

#[test]
fn start_page_and_entire_menu_fit_in_80_columns() {
    let mut app = app(80, 25);
    let mut ide = Ide::new(Config { lsp_enabled: false, ..Config::default() }, true);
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
                assert!(used.insert(letter, item.name()).is_none(), "повтор горячей буквы: {}", item.name());
            }
            if let MenuItem::SubMenu { menu, .. } = item {
                check(menu);
            }
        }
    }
    check(&menu_bar());
}

#[test]
fn settings_page_buttons_and_dialog_help_fit_in_80_columns() {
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
