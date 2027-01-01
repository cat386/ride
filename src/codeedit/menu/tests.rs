use super::*;
use crate::codeedit::CodeWindow;
use crate::dialogs::Config;
use crate::ide::{menu_bar, status_line, Ide};
use tvision::event::MB_RIGHT;
use tvision::platform::clipboard::Clipboard;
use tvision::platform::HeadlessBackend;
use tvision::widgets::editor::Pos;
use tvision::widgets::menu::MenuItem;

const TITLES: [&str; 10] = [
    "Вырезать", "Копировать", "Вставить", "К определению", "Найти ссылки", "Перейти к строке",
    "Быстрые исправления", "Переименовать", "Свернуть все", "Развернуть все",
];

struct Fixture {
    app: Program,
    ide: Ide,
    win: ViewId,
    dir: std::path::PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ride-ctxmenu-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("main.rs");
        std::fs::write(&file, "fn main() {\n    let alpha = beta;\n}\n").unwrap();
        // Без «страховочных» Esc: они закрыли бы открытое меню во время `pump`.
        let mut backend = HeadlessBackend::new(100, 30);
        backend.esc_budget = 0;
        let mut app = Program::new(Box::new(backend), Some(menu_bar()), Some(status_line()));
        app.ctx.clipboard = Clipboard::internal();
        let mut ide = Ide::new(Config { language: tvision::locale::Language::Ru, lsp_enabled: false, ..Config::default() }, true);
        ide.startup(&mut app, vec![]);
        let win = ide.open_file(&mut app, &file, None).unwrap();
        app.pump(&mut ide);
        Fixture { app, ide, win, dir }
    }

    fn editor(&self) -> &tvision::widgets::editor::Editor {
        &self.app.find::<CodeWindow>(self.win).unwrap().editor().fe.editor
    }

    fn editor_mut(&mut self) -> &mut tvision::widgets::editor::Editor {
        &mut self.app.find_mut::<CodeWindow>(self.win).unwrap().editor_mut().fe.editor
    }

    /// Экранная точка `n`-го символа слова `word`.
    fn at(&self, word: &str, n: usize) -> Point {
        let screen = self.app.screen_text();
        for (y, line) in screen.lines().enumerate() {
            if let Some(i) = line.find(word) {
                let x = line[..i].chars().count() + n;
                return Point::new(x as i32, y as i32);
            }
        }
        panic!("{word} нет на экране\n{screen}");
    }

    fn right_click(&mut self, p: Point) {
        let m = MouseEvent { pos: p, buttons: MB_RIGHT, double: false, mods: Mods::NONE, wheel: 0 };
        self.app.put_event(Event::MouseDown(m));
        // Отпускание кнопки над углом меню не должно его закрыть.
        self.app.put_event(Event::MouseUp(m));
        self.app.pump(&mut self.ide);
    }

    fn key(&mut self, k: KeyEvent) {
        self.app.put_event(Event::KeyDown(k));
        self.app.pump(&mut self.ide);
    }

    fn menu_shown(&self) -> bool {
        let screen = self.app.screen_text();
        TITLES.iter().all(|t| screen.contains(t))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn menu_items_and_unique_hotkeys() {
        tvision::locale::set_language(tvision::locale::Language::Ru);
    let menu = context_menu();
    let names: Vec<&str> = menu
        .items
        .iter()
        .filter_map(|it| match it {
            MenuItem::Command { name, .. } => Some(name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(names.iter().map(|n| n.replace('~', "").trim_end_matches("...").to_string()).collect::<Vec<_>>(), TITLES);
    let mut hot: Vec<String> = names.iter().map(|n| n.split('~').nth(1).unwrap().to_lowercase()).collect();
    hot.sort();
    hot.dedup();
    assert_eq!(hot.len(), names.len(), "{names:?}");
}

#[test]
fn right_click_moves_cursor_and_opens_menu() {
    let mut f = Fixture::new("click");
    assert!(!f.menu_shown());
    let p = f.at("beta", 2);
    f.right_click(p);
    assert_eq!(f.editor().cursor(), Pos::new(1, 18));
    assert!(f.editor().selection().is_none());
    assert!(f.menu_shown(), "{}", f.app.screen_text());
    // Без сервера LSP переходы запрещены (в меню серые), к строке — можно.
    assert!(!f.app.command_enabled(CM_GOTO_DEF));
    assert!(!f.app.command_enabled(CM_RENAME));
    assert!(f.app.command_enabled(CM_GOTO));

    // Esc закрывает меню, ничего не меняя.
    let text = f.editor().text();
    f.key(kb::key(Key::Esc));
    assert!(!f.menu_shown());
    assert_eq!(f.editor().text(), text);
    assert_eq!(f.editor().cursor(), Pos::new(1, 18));
    assert_eq!(Ide::current_window(&f.app), Some(f.win));
}

#[test]
fn right_click_inside_selection_keeps_it_for_copy() {
    let mut f = Fixture::new("copy");
    f.editor_mut().set_select(Pos::new(1, 8), Pos::new(1, 13));
    f.app.pump(&mut f.ide);
    let p = f.at("alpha", 2);
    f.right_click(p);
    assert_eq!(f.editor().selected_text(), "alpha");
    assert!(f.menu_shown());
    // «~К~опировать» — горячей буквой.
    f.key(KeyEvent::new(Key::Char('к'), Mods::NONE));
    assert!(!f.menu_shown());
    assert_eq!(f.app.ctx.clipboard.get(), "alpha");
    assert_eq!(f.editor().selected_text(), "alpha");

    // Щелчок вне выделения снимает его.
    let p = f.at("beta", 0);
    f.right_click(p);
    assert!(f.editor().selection().is_none());
    f.key(kb::key(Key::Esc));
}

#[test]
fn shift_f10_opens_menu_at_cursor() {
    let mut f = Fixture::new("keys");
    f.editor_mut().set_select(Pos::new(1, 4), Pos::new(1, 4));
    f.app.pump(&mut f.ide);
    f.key(KeyEvent::new(Key::F(10), Mods::SHIFT));
    assert!(f.menu_shown(), "{}", f.app.screen_text());
    // Меню строкой ниже курсора: сама строка с курсором не закрыта.
    let screen = f.app.screen_text();
    assert!(screen.contains("let alpha = beta;"), "{screen}");
    // Левый верхний угол меню — у курсора (столбец 4 второй строки).
    let lines: Vec<&str> = screen.lines().collect();
    let code_x = lines[3].find("let").map(|i| lines[3][..i].chars().count()).unwrap();
    let corner = lines[4].chars().position(|c| c == '┌').unwrap();
    assert_eq!(corner, code_x + 1, "{screen}");
    f.key(kb::key(Key::Esc));
    assert!(!f.menu_shown());
    assert_eq!(f.editor().cursor(), Pos::new(1, 4));
}
