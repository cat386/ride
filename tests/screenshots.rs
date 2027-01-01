//! Снимки экрана для руководства пользователя (`docs/guide.md`).
//!
//! Среда работает на «невидимом» терминале, как в остальных тестах, а
//! экран (`Program::screen()`: символы и цвета каждой клетки) пишется в
//! `docs/screens/*.svg` через `ScreenBuffer::to_svg` — в цвете, с
//! векторными рамками.
//!
//! Запуск (долгий: собирает и тестирует маленький проект cargo):
//!
//! ```text
//! cargo test --test screenshots -- --ignored
//! ```

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::time::{Duration, Instant};

use ride::cmds::*;
use ride::codeedit::CodeWindow;
use ride::dialogs::Config;
use ride::ide::{menu_bar, status_line, Ide};
use ride::model::Project;
use tvision::drawbuf::ScreenBuffer;
use tvision::platform::{Backend, RawEvent};
use tvision::*;

const W: i32 = 100;
const H: i32 = 30;

/// Терминал, который запоминает кадры. Когда ввод кончился, а снимок
/// модального окна заказан (`budget`), он снимает экран и «нажимает» Esc —
/// диалог закрывается, сценарий идёт дальше.
struct Camera {
    frame: Option<ScreenBuffer>,
    idle: usize,
    budget: Rc<Cell<usize>>,
    shots: Rc<RefCell<Vec<ScreenBuffer>>>,
}

impl Backend for Camera {
    fn size(&self) -> Point {
        Point::new(W, H)
    }
    fn read(&mut self, _t: Duration) -> Option<RawEvent> {
        self.idle += 1;
        if self.idle > 3 && self.budget.get() > 0 {
            self.idle = 0;
            self.budget.set(self.budget.get() - 1);
            if let Some(f) = &self.frame {
                self.shots.borrow_mut().push(f.clone());
            }
            return Some(RawEvent::Key(KeyEvent::new(Key::Esc, Mods::NONE)));
        }
        None
    }
    fn flush(&mut self, screen: &ScreenBuffer, _c: Option<Point>, _i: bool) {
        self.frame = Some(screen.clone());
    }
    fn last_frame(&self) -> Option<&ScreenBuffer> {
        self.frame.as_ref()
    }
}

struct Studio {
    app: Program,
    ide: Ide,
    budget: Rc<Cell<usize>>,
    shots: Rc<RefCell<Vec<ScreenBuffer>>>,
}

impl Studio {
    fn new(args: Vec<String>, cfg: Config) -> Studio {
        let budget = Rc::new(Cell::new(0));
        let shots = Rc::new(RefCell::new(Vec::new()));
        let cam = Camera { frame: None, idle: 0, budget: budget.clone(), shots: shots.clone() };
        let mut app = Program::new(Box::new(cam), Some(menu_bar()), Some(status_line()));
        let mut ide = Ide::new(cfg, true);
        ide.startup(&mut app, args);
        let mut s = Studio { app, ide, budget, shots };
        s.pump();
        s
    }

    fn pump(&mut self) {
        for _ in 0..3 {
            self.app.pump(&mut self.ide);
        }
    }

    fn keys(&mut self, text: &str) {
        for c in text.chars() {
            self.app.put_event(Event::KeyDown(KeyEvent::new(Key::Char(c), Mods::NONE)));
        }
    }

    fn key(&mut self, k: KeyEvent) {
        self.app.put_event(Event::KeyDown(k));
    }

    fn cmd(&mut self, c: u16) {
        self.app.put_event(Event::command_event(c));
    }

    /// Снимок обычного экрана (без модального окна).
    fn shot(&mut self, name: &str) {
        self.pump();
        self.app.redraw();
        save(name, self.app.screen());
    }

    /// Снимок модального окна: события уже в очереди; когда они кончатся,
    /// камера снимет экран и закроет окно.
    fn modal(&mut self, name: &str) {
        self.shots.borrow_mut().clear();
        self.budget.set(1);
        self.pump();
        self.budget.set(0);
        let shot = self.shots.borrow().first().cloned().unwrap_or_else(|| panic!("{name}: модальное окно не открылось"));
        save(name, &shot);
    }

    /// Снимок модального окна, которое откроется не сразу (ответ сервера,
    /// фоновая задача): камера закрывает и лишние окна, берётся снимок,
    /// где есть `marker`.
    fn modal_until(&mut self, name: &str, marker: &str) {
        self.shots.borrow_mut().clear();
        self.budget.set(6);
        let has = |b: &ScreenBuffer| b.to_text().contains(marker);
        let t0 = Instant::now();
        while !self.shots.borrow().iter().any(has) && t0.elapsed() < Duration::from_secs(20) {
            self.app.pump(&mut self.ide);
            std::thread::sleep(Duration::from_millis(20));
        }
        self.budget.set(0);
        let all = self.shots.borrow().clone();
        let shot = all.iter().find(|b| has(b)).cloned().unwrap_or_else(|| panic!("{name}: нет окна с «{marker}»"));
        save(name, &shot);
    }

    /// Крутить цикл, пока идёт фоновая задача cargo или Git.
    fn wait_jobs(&mut self) {
        let t0 = Instant::now();
        loop {
            self.pump();
            let busy = self.ide.job.is_some() || self.app.screen_text().contains("…");
            if !busy || t0.elapsed() > Duration::from_secs(240) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        self.pump();
    }

    fn wait(&mut self, what: impl Fn(&Studio) -> bool) {
        let t0 = Instant::now();
        while !what(self) && t0.elapsed() < Duration::from_secs(20) {
            self.pump();
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(what(self), "не дождались состояния:\n{}", self.app.screen_text());
    }
}

fn out_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("docs").join("screens")
}

/// Экран — в `docs/screens/имя.svg`.
fn save(name: &str, s: &ScreenBuffer) {
    std::fs::create_dir_all(out_dir()).unwrap();
    std::fs::write(out_dir().join(format!("{name}.svg")), s.to_svg()).unwrap();
}

fn temp(name: &str) -> PathBuf {
    // Каталог внутри target, а не системный временный: путь попадает на
    // снимки и не должен выдавать имя пользователя.
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("screens").join(name);
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    base
}

fn config() -> Config {
    Config { language: tvision::locale::Language::Ru, lsp_enabled: false, ..Config::default() }
}

/// Настройки среды — во временный файл: съёмка не должна трогать
/// настоящий `ride.json` пользователя (недавние проекты и т. п.).
fn isolate_config() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("screens");
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("RIDE_CONFIG", dir.join("ride.json"));
}

fn git(dir: &Path, args: &[&str]) {
    assert!(Command::new("git").current_dir(dir).args(args).status().unwrap().success(), "git {args:?}");
}

#[test]
#[ignore]
fn guide_screenshots() {
    isolate_config();
    locale::set_language(locale::Language::Ru);

    // --- Стартовая страница -------------------------------------------
    let mut s = Studio::new(vec![], config());
    s.shot("start");

    // --- Проект: редактор кода и дерево ---------------------------------
    let base = temp("editor");
    let p = Project::create(&base, "hello").unwrap();
    let main = p.dir.join("src").join("main.rs");
    let mut s = Studio::new(vec![p.file().display().to_string()], config());
    s.ide.open_file(&mut s.app, &main, None).unwrap();
    s.shot("editor");

    // --- Палитра команд, переход к файлу, замена в файлах ---------------
    s.key(kb::ctrl_f(10));
    s.keys("сохр");
    s.modal("palette");
    s.key(kb::ctrl('P'));
    s.keys("ma");
    s.modal("goto_file");
    s.cmd(CM_REPLACE_FILES);
    s.keys("Hello");
    s.key(KeyEvent::new(Key::Tab, Mods::NONE));
    s.keys("Привет");
    s.modal("replace_in_files");
    s.cmd(CM_BUILD_OPTS);
    s.modal("build_options");
    s.cmd(CM_OPTIONS);
    s.modal("options");
    s.cmd(CM_GIT_CLONE);
    s.modal("git_clone");

    // --- Тест под курсором, точка останова, уведомление -----------------
    let base = temp("tests");
    let mut p = Project::create(&base, "demo").unwrap();
    let main = p.dir.join("src").join("main.rs");
    std::fs::write(
        &main,
        "fn main() {\n    println!(\"{}\", double(21));\n}\n\nfn double(x: i32) -> i32 {\n    x * 2\n}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn doubles() {\n        assert_eq!(double(2), 4);\n    }\n\n    #[test]\n    fn fails() {\n        assert_eq!(double(2), 5);\n    }\n}\n",
    )
    .unwrap();
    std::fs::write(p.dir.join("Cargo.toml"), "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n").unwrap();
    p.breakpoints = vec![("src/main.rs".into(), 15)];
    p.save().unwrap();
    let mut s = Studio::new(vec![p.file().display().to_string()], config());
    let win = s.ide.open_file(&mut s.app, &main, None).unwrap();
    s.app.find_mut::<CodeWindow>(win).unwrap().goto(19, 9);
    s.app.focus(win);
    s.key(kb::f(7));
    s.wait_jobs();
    s.shot("tests");

    // --- Найти в файлах: отдельное окно результатов --------------------
    s.app.clear_toasts();
    s.cmd(CM_FIND_FILES);
    s.keys("double");
    s.cmd(cm::OK);
    s.wait(|s| {
        s.ide.search_results
            .and_then(|id| s.app.find::<ride::toolwins::SearchResultsWindow>(id))
            .is_some_and(|window| window.entries.iter().any(|entry| entry.loc.is_some() && entry.text.contains("fn double")))
    });
    s.cmd(CM_SHOW_SEARCH_RESULTS);
    s.wait(|s| {
        let screen = s.app.screen_text();
        screen.contains("Результаты поиска") && screen.contains("fn double")
    });
    s.app.clear_toasts();
    s.shot("find_files");

    // --- Зависимости --------------------------------------------------
    std::fs::write(
        p.dir.join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\nanyhow = \"1.0\"\nserde = { version = \"1\", features = [\"derive\"] }\n\n[dev-dependencies]\ntempfile = \"3\"\n",
    )
    .unwrap();
    s.app.clear_toasts();
    s.cmd(CM_DEPENDENCIES);
    s.modal("dependencies");

    // --- Git: панель изменений и сравнение версий -----------------------
    git(&p.dir, &["init", "-q", "-b", "main"]);
    git(&p.dir, &["config", "--local", "user.name", "RIDE"]);
    git(&p.dir, &["config", "--local", "user.email", "ride@example.invalid"]);
    git(&p.dir, &["config", "--local", "commit.gpgsign", "false"]);
    git(&p.dir, &["add", "."]);
    git(&p.dir, &["commit", "-q", "-m", "Начало"]);
    let changed =
        std::fs::read_to_string(&main).unwrap().replace("double(21)", "double(20) + 2").replace("    x * 2\n", "    // Удвоение.\n    x * 2\n");
    std::fs::write(&main, changed).unwrap();
    s.cmd(CM_GIT_SHOW);
    s.wait(|s| s.app.screen_text().contains("Изменён  src/main.rs"));
    s.app.clear_toasts();
    s.shot("git_panel");
    s.cmd(CM_GIT_DIFF);
    s.modal_until("git_compare", "индекс ↔ рабочая копия");

    // --- Ошибка компиляции: окно «Ошибки и предупреждения» --------------
    let base = temp("problems");
    let p = Project::create(&base, "demo").unwrap();
    let file = p.dir.join("src").join("main.rs");
    std::fs::write(
        &file,
        "fn main() {
    let total = 2 + 3;
    println!(\"{}\", totl);
}
",
    )
    .unwrap();
    let mut s = Studio::new(vec![p.file().display().to_string()], config());
    s.ide.open_file(&mut s.app, &file, None).unwrap();
    s.cmd(CM_CHECK);
    s.wait_jobs();
    s.cmd(CM_SHOW_PROBLEMS);
    s.pump();
    s.wait(|s| s.app.screen_text().contains("totl"));
    s.app.clear_toasts();
    s.shot("problems");
    drop(s);

    // --- LSP: символы файла и подсказка сигнатуры (учебный сервер) -------
    let base = temp("lsp");
    let p = Project::create(&base, "demo").unwrap();
    let file = p.dir.join("src").join("main.rs");
    std::fs::write(
        &file,
        "fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n\nfn helper() -> i32 {\n    1\n}\n\nfn main() {\n    let x = helper();\n    \n}\n",
    )
    .unwrap();
    let cfg = Config {
        lsp_enabled: true,
        lsp_command: env!("CARGO_BIN_EXE_ride-fake-lsp").into(),
        toml_lsp_command: String::new(),
        ..config()
    };
    let mut s = Studio::new(vec![p.file().display().to_string()], cfg);
    let win = s.ide.open_file(&mut s.app, &file, None).unwrap();
    s.wait(|s| s.ide.lsp.as_ref().is_some_and(|c| c.ready));
    s.app.find_mut::<CodeWindow>(win).unwrap().goto(11, 5);
    s.app.focus(win);
    s.keys("add(1, ");
    s.wait(|s| s.ide.lsp_state.hint.borrow().contains("‹b: i32›"));
    // Список дополнения, открытый набором, закрываем — подсказка остаётся.
    s.key(KeyEvent::new(Key::Esc, Mods::NONE));
    s.pump();
    s.wait(|s| s.ide.lsp_state.hint.borrow().contains("‹b: i32›"));
    s.shot("signature");
    s.key(kb::ctrl_f(12));
    s.modal_until("symbols", "Символы файла");
    s.ide.shutdown(&mut s.app);
}
