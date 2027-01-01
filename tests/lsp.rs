//! Сервер LSP в редакторе кода: клиент разговаривает с учебным сервером
//! `ride-fake-lsp` (тот же протокол, что у rust-analyzer), среда работает
//! на «невидимом» терминале. Проверяются диагностика в реальном времени,
//! дополнение (по Ctrl+Space и само после «.»), переход к определению и
//! назад, поиск ссылок, список диагностик, перезапуск сервера.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use ride::cmds::*;
use ride::codeedit::{CodeEditor, CodeWindow, Gutter};
use ride::dialogs::Config;
use ride::ide::{menu_bar, status_line, Ide};
use ride::model::Project;
use ride::toolwins::{MessagesWindow, MsgKind};
use std::{cell::RefCell, collections::VecDeque, rc::Rc};
use tvision::platform::{Backend, HeadlessBackend, RawEvent};
use tvision::*;

const SRC: &str = "fn helper() -> i32 {
    1
}

fn main() {
    let mut s = String::new();
    s
    let x = helper() + helper();
    let y = ОШИБКА;
    warn_me();
}
";

/// Запустить сервер, который тест только что скопировал. На Linux запуск
/// свежезаписанного файла может вернуть ETXTBSY («Text file busy», код 26):
/// параллельные тесты в это время запускают свои процессы, и дочерний процесс
/// между `fork` и `exec` ещё держит унаследованный дескриптор записи копии.
/// Дескриптор закрывается при его `exec`, поэтому запуск повторяется.
fn start_copied_server(command: &str, dir: &std::path::Path) -> ride::lsp::LspClient {
    let started = Instant::now();
    loop {
        match ride::lsp::LspClient::start(command, dir, "rust") {
            Ok(client) => return client,
            Err(e) if e.contains("os error 26") && started.elapsed() < Duration::from_secs(5) => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => panic!("{e}"),
        }
    }
}

#[test]
fn server_path_with_spaces_starts() {
    let dir = std::env::temp_dir().join(format!("tvs server path {}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let source = PathBuf::from(env!("CARGO_BIN_EXE_ride-fake-lsp"));
    let path = dir.join(source.file_name().unwrap());
    std::fs::copy(source, &path).unwrap();
    for command in [path.display().to_string(), format!("\"{}\"", path.display())] {
        let mut client = start_copied_server(&command, &dir);
        let start = Instant::now();
        while !client.ready && start.elapsed() < Duration::from_secs(5) {
            client.poll();
            std::thread::sleep(Duration::from_millis(10));
        }
        let ready = client.ready;
        client.stop();
        assert!(ready, "сервер по пути с пробелами отвечает на initialize");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn stalled_server_does_not_block_and_queue_overflow_is_reported() {
    tvision::locale::set_language(tvision::locale::Language::Ru);
    use ride::lsp::{LspClient, LspEvent};
    let root = std::env::current_dir().unwrap();
    let command = format!("\"{}\" --stall-stdin", env!("CARGO_BIN_EXE_ride-fake-lsp"));
    let mut client = LspClient::start(&command, &root, "rust").unwrap();
    client.ready = true;
    let file = root.join("stalled.rs");
    let large = "x".repeat(2 * 1024 * 1024);
    let start = Instant::now();
    client.did_open(&file, &large);
    for _ in 0..300 {
        client.did_change(&file, "x");
    }
    let elapsed = start.elapsed();
    let events = client.poll();
    client.stop();
    assert!(elapsed < Duration::from_secs(2), "отправка заблокировала интерфейс: {elapsed:?}");
    assert!(events.iter().any(|e| matches!(e, LspEvent::Message(s) if s.contains("очередь"))), "{events:?}");
    assert!(events.contains(&LspEvent::Exited));
}

type FrameInput = Rc<RefCell<Option<Box<dyn FnMut(&str) -> Option<KeyEvent>>>>>;

// Очередь реальных сырых событий проходит через тот же HoverBackend, что и приложение.
struct InputBackend {
    inner: HeadlessBackend,
    input: Rc<RefCell<VecDeque<RawEvent>>>,
    frame_input: FrameInput,
}
impl Backend for InputBackend {
    fn size(&self) -> Point {
        self.inner.size()
    }
    fn read(&mut self, timeout: Duration) -> Option<RawEvent> {
        if let Some(event) = self.input.borrow_mut().pop_front() {
            return Some(event);
        }
        if let Some(callback) = self.frame_input.borrow_mut().as_mut() {
            if let Some(frame) = self.inner.last_frame() {
                if let Some(key) = callback(&frame.to_text()) {
                    return Some(RawEvent::Key(key));
                }
            }
        }
        self.inner.read(timeout)
    }
    fn flush(&mut self, screen: &ScreenBuffer, cursor: Option<Point>, insert: bool) {
        self.inner.flush(screen, cursor, insert);
    }
    fn last_frame(&self) -> Option<&ScreenBuffer> {
        self.inner.last_frame()
    }
}

struct T {
    app: Program,
    ide: Ide,
    win: ViewId,
    file: PathBuf,
    input: Rc<RefCell<VecDeque<RawEvent>>>,
    frame_input: FrameInput,
}

impl T {
    fn new(name: &str) -> T {
        Self::with_size(name, 120, 40)
    }

    fn with_size(name: &str, width: i32, height: i32) -> T {
        let base = std::env::temp_dir().join(format!("ride_lsp_{}_{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let mut p = Project::create(&base, "demo").unwrap();
        // Открыт только проверяемый файл (новый проект открыл бы и main.rs).
        p.open_files.clear();
        p.save().unwrap();
        let file = p.dir.join("src").join("demo.rs");
        std::fs::write(&file, if name.starts_with("diagnostic_hover") { format!("{SRC}\n// diagnostic-hover-fixture\n") } else { SRC.into() })
            .unwrap();
        let mut b = HeadlessBackend::new(width, height);
        b.esc_budget = 0;
        let input = Rc::new(RefCell::new(VecDeque::new()));
        let cfg = Config { language: tvision::locale::Language::Ru, lsp_command: env!("CARGO_BIN_EXE_ride-fake-lsp").into(), toml_lsp_command: String::new(), ..Config::default() };
        let mut ide = Ide::new(cfg, true);
        let frame_input: FrameInput = Rc::default();
        let backend = ride::hover::HoverBackend::new(
            Box::new(InputBackend { inner: b, input: input.clone(), frame_input: frame_input.clone() }),
            ide.lsp_state.pointer.clone(),
        );
        let mut app = Program::new(Box::new(backend), Some(menu_bar()), Some(status_line()));
        ide.startup(&mut app, vec![p.file().display().to_string()]);
        app.pump(&mut ide);
        let win = ide.open_file(&mut app, &file, None).unwrap();
        let mut t = T { app, ide, win, file, input, frame_input };
        assert!(t.wait(|t| t.ide.lsp.as_ref().map(|c| c.ready).unwrap_or(false)), "сервер не ответил на initialize");
        t
    }

    fn quick_search_steps(&mut self, keys: Vec<KeyEvent>, steps: &[(&'static str, KeyEvent)]) {
        let pending = Rc::new(RefCell::new(VecDeque::from(steps.to_vec())));
        let active = pending.clone();
        let deadline = Instant::now() + Duration::from_secs(5);
        let last_frame = Rc::new(RefCell::new(String::new()));
        let captured = last_frame.clone();
        *self.frame_input.borrow_mut() = Some(Box::new(move |frame| {
            if !frame.contains("Быстрый поиск") {
                return None;
            }
            *captured.borrow_mut() = frame.into();
            let mut active = active.borrow_mut();
            if active.front().is_some_and(|(marker, _)| {
                if marker.is_empty() { !frame.contains("─ Предпросмотр ─") } else { frame.contains(marker) }
            }) {
                return active.pop_front().map(|(_, key)| key);
            }
            (Instant::now() >= deadline).then_some(kb::key(Key::Esc))
        }));
        for key in keys {
            self.app.put_event(Event::KeyDown(key));
        }
        self.pump();
        self.frame_input.borrow_mut().take();
        assert!(pending.borrow().is_empty(), "{:?}:\n{}", pending.borrow(), last_frame.borrow());
    }

    fn mouse(&mut self, pos: Point, wheel: i8) {
        self.input.borrow_mut().push_back(RawEvent::Mouse { pos, buttons: 0, mods: Mods::NONE, wheel });
        self.pump();
    }

    fn pump(&mut self) {
        self.app.pump(&mut self.ide);
        self.app.pump(&mut self.ide);
    }

    /// Крутить цикл, пока не выполнится условие (до 5 с).
    fn wait(&mut self, cond: impl Fn(&T) -> bool) -> bool {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(5) {
            self.pump();
            if cond(self) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    fn key(&mut self, k: KeyEvent) {
        self.app.put_event(Event::KeyDown(k));
        self.pump();
    }

    fn typed(&mut self, s: &str) {
        for c in s.chars() {
            self.app.put_event(Event::KeyDown(KeyEvent::new(Key::Char(c), Mods::NONE)));
        }
        self.pump();
    }

    fn cmd(&mut self, c: u16) {
        self.app.put_event(Event::command_event(c));
        self.pump();
    }

    fn w(&self) -> &CodeWindow {
        self.app.find::<CodeWindow>(self.win).unwrap()
    }

    fn ed(&self) -> &CodeEditor {
        self.w().editor()
    }

    fn goto(&mut self, line: usize, col: usize) {
        self.app.focus(self.win);
        self.app.find_mut::<CodeWindow>(self.win).unwrap().goto(line, col);
        self.pump();
    }

    fn msgs(&self) -> &MessagesWindow {
        self.app.find::<MessagesWindow>(self.ide.messages.unwrap()).unwrap()
    }

    fn located(&self) -> Vec<(String, usize, usize)> {
        self.msgs().entries.iter().filter_map(|e| e.loc.clone()).collect()
    }
}

impl Drop for T {
    fn drop(&mut self) {
        self.ide.shutdown(&mut self.app);
    }
}

#[test]
fn diagnostics_follow_typing() {
    let mut t = T::new("diag");
    // Сразу после открытия: ошибка в строке 9, предупреждение в строке 10.
    assert!(t.wait(|t| t.ed().diags.len() == 2), "нет диагностики: {:?}", t.ed().diags);
    let d = t.ed().diags.clone();
    assert_eq!((d[0].line, d[0].c0, d[0].c1, d[0].error), (8, 12, 18, true));
    assert_eq!((d[1].line, d[1].error), (9, false));
    let gid = t.w().gutter_id;
    let marks = t.app.find::<CodeWindow>(t.win).unwrap().win.group.find::<Gutter>(gid).unwrap().marks.clone();
    assert!(marks.contains(&(8, MsgKind::Error)) && marks.contains(&(9, MsgKind::Warning)), "{:?}", marks);
    // Сообщение строки под курсором — в строке состояния.
    t.goto(9, 1);
    assert_eq!(*t.ide.lsp_state.hint.borrow(), "■ найдена ОШИБКА");
    assert!(t.app.screen_text().contains("найдена ОШИБКА"));
    // Дописали ещё одну ошибку — через паузу сервер видит новый текст.
    // (Автопоказ дополнения отправил бы текст сразу — здесь он выключен.)
    t.app.find_mut::<CodeWindow>(t.win).unwrap().editor_mut().auto_complete = false;
    t.goto(2, 6);
    t.typed(" + ОШИБКА");
    assert_eq!(t.ed().diags.len(), 2, "текст уходит не сразу, а после паузы");
    assert!(t.wait(|t| t.ed().diags.len() == 3));
    assert!(t.ed().diags.iter().any(|d| d.line == 1 && d.error));
    // Список всех диагностик — в окне сообщений, Enter ведёт к месту.
    t.cmd(CM_DIAGNOSTICS);
    let locs = t.located();
    assert_eq!(locs.len(), 3, "{:?}", t.msgs().entries);
    assert_eq!((locs[0].1, locs[0].2), (2, 9));
    // Окно «Ошибки и предупреждения»: те же замечания от сервера, ошибки — первыми.
    t.cmd(CM_SHOW_PROBLEMS);
    let pw = t.app.find::<ride::toolwins::ProblemsWindow>(t.ide.problems.unwrap()).unwrap();
    assert_eq!(pw.counts(), (2, 1), "{:?}", pw.lines());
    let lines = pw.lines();
    assert!(lines[0].starts_with("■ src/demo.rs:2:9") && lines[0].ends_with("[LSP]"), "{:?}", lines);
    assert!(lines[2].starts_with("▲ src/demo.rs:10:"), "{:?}", lines);
}

#[test]
fn diagnostics_follow_buffer_replacement_with_modified_flag_unchanged() {
    let mut t = T::new("revision_replace");
    assert!(t.wait(|t| t.ed().diags.len() == 2));
    assert!(!t.ed().fe.editor.modified);

    let ed = &mut t.app.find_mut::<CodeWindow>(t.win).unwrap().editor_mut().fe.editor;
    ed.set_text("fn main() {}\n");
    assert!(!ed.modified);
    t.ide.sync_docs(&mut t.app, true);
    assert!(t.wait(|t| t.ed().diags.is_empty()));
}

#[test]
fn completion_popup() {
    let mut t = T::new("compl");
    // Само после «.»: строка 7 «    s» → «    s.».
    t.goto(7, 6);
    t.typed(".");
    assert!(t.wait(|t| t.ed().completion.is_some()), "список не открылся");
    let c = t.ed().completion.clone().unwrap();
    assert_eq!(c.shown.len(), 3);
    assert_eq!(c.start, Pos::new(6, 6));
    // Список рисуется под курсором.
    assert!(t.app.screen_text().contains("push_str(…)"), "{}", t.app.screen_text());
    // Набор фильтрует: «ca» — только capacity.
    t.typed("ca");
    let c = t.ed().completion.clone().unwrap();
    assert_eq!(c.shown.len(), 1);
    assert_eq!(c.items[c.shown[0]].label, "capacity");
    // Esc — закрыть, набранное остаётся.
    t.key(KeyEvent::new(Key::Esc, Mods::NONE));
    assert!(t.ed().completion.is_none());
    assert_eq!(t.ed().fe.editor.line(6), "    s.ca");
    // Ctrl+Space: набранное «ca» сразу фильтрует; Tab заменяет его выбранным.
    t.key(KeyEvent::new(Key::Char(' '), Mods::CTRL));
    assert!(t.wait(|t| t.ed().completion.is_some()));
    assert_eq!(t.ed().completion.as_ref().unwrap().start, Pos::new(6, 6));
    assert_eq!(t.ed().completion.as_ref().unwrap().shown.len(), 1);
    t.key(KeyEvent::new(Key::Tab, Mods::NONE));
    assert_eq!(t.ed().fe.editor.line(6), "    s.capacity");
    // Стереть слово и снова: весь список, выбор стрелками, сниппет разворачивается.
    for _ in 0..8 {
        t.key(KeyEvent::new(Key::Backspace, Mods::NONE));
    }
    assert_eq!(t.ed().fe.editor.line(6), "    s.");
    t.key(KeyEvent::new(Key::Char(' '), Mods::CTRL));
    assert!(t.wait(|t| t.ed().completion.is_some()));
    t.key(KeyEvent::new(Key::Up, Mods::NONE)); // по кругу — на последний
    assert_eq!(t.ed().selected_completion().unwrap().label, "capacity");
    t.key(KeyEvent::new(Key::Down, Mods::NONE)); // снова первый
    t.key(KeyEvent::new(Key::Enter, Mods::NONE));
    assert!(t.ed().completion.is_none());
    assert_eq!(t.ed().fe.editor.line(6), "    s.push_str(s)");
    // Не идентификатор (скобка) закрывает список; скобка — парой.
    t.typed(".");
    assert!(t.wait(|t| t.ed().completion.is_some()));
    t.typed("(");
    assert!(t.ed().completion.is_none());
    assert_eq!(t.ed().fe.editor.line(6), "    s.push_str(s).()");
}

#[test]
fn definition_and_references() {
    let mut t = T::new("nav");
    // Строка 8: «    let x = helper() + helper();» — курсор на втором helper.
    t.goto(8, 26);
    t.key(KeyEvent::new(Key::F(12), Mods::NONE));
    assert!(t.wait(|t| t.ed().fe.editor.cursor() == Pos::new(0, 3)), "курсор: {:?}", t.ed().fe.editor.cursor());
    // Alt+← — назад.
    t.key(KeyEvent::new(Key::Left, Mods::ALT));
    assert_eq!(t.ed().fe.editor.cursor(), Pos::new(7, 25));
    // Shift+F12 — ссылки: определение и два вызова.
    t.key(KeyEvent::new(Key::F(12), Mods::SHIFT));
    assert!(t.wait(|t| t.located().len() == 3), "{:?}", t.msgs().entries);
    let locs = t.located();
    assert_eq!(locs.iter().map(|l| (l.1, l.2)).collect::<Vec<_>>(), vec![(1, 4), (8, 13), (8, 24)]);
    assert!(t.msgs().entries[0].text.contains("«helper»: 3"));
    assert_eq!(std::path::Path::new(&locs[0].0), t.file);
    // Enter в сообщениях — к месту.
    assert_eq!(t.app.desktop().group.current_view().map(|v| v.vs().id), t.ide.messages);
    t.app.put_event(Event::Command(Message::with(CM_MSG_GOTO, Info::Int(2))));
    t.pump();
    assert_eq!(t.ed().fe.editor.cursor(), Pos::new(7, 12));
    // Определения нет — сообщение, курсор на месте.
    t.goto(6, 9);
    t.key(KeyEvent::new(Key::F(12), Mods::NONE));
    assert!(t.wait(|t| t.msgs().entries.iter().any(|e| e.text.contains("Определение не найдено"))));
}

#[test]
fn restart_and_close() {
    let mut t = T::new("restart");
    assert!(t.wait(|t| !t.ed().diags.is_empty()));
    t.cmd(CM_LSP_RESTART);
    assert!(t.ide.lsp.is_some());
    assert!(t.wait(|t| t.ide.lsp.as_ref().unwrap().ready && t.ed().diags.len() == 2), "после перезапуска документ открыт заново");
    // Закрыли окно — документ закрыт на сервере.
    t.app.put_event(Event::Command(Message::with(cm::CLOSE, Info::Id(t.win))));
    t.pump();
    assert!(t.wait(|t| t.ide.lsp.as_ref().unwrap().open_docs().is_empty()));
    // Закрыли проект — сервер остановлен.
    t.cmd(CM_CLOSE_PROJECT);
    assert!(t.ide.lsp.is_none());
}

#[test]
fn missing_server_is_reported() {
    let base = std::env::temp_dir().join(format!("ride_lsp_missing_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let p = Project::create(&base, "demo").unwrap();
    let mut b = HeadlessBackend::new(120, 40);
    b.esc_budget = 0;
    let mut app = Program::new(Box::new(b), Some(menu_bar()), Some(status_line()));
    let cfg = Config { language: tvision::locale::Language::Ru,
        lsp_command: "rust-analyzer-нет-такого".into(), toml_lsp_command: "crates-lsp-нет-такого".into(), ..Config::default()
    };
    let mut ide = Ide::new(cfg, true);
    ide.startup(&mut app, vec![p.file().display().to_string()]);
    app.pump(&mut ide);
    assert!(ide.lsp.is_none());
    let m = app.find::<MessagesWindow>(ide.messages.unwrap()).unwrap();
    assert!(m.entries.iter().any(|e| e.text.contains("Сервер LSP недоступен")), "{:?}", m.entries);
    assert!(m.entries.iter().any(|e| e.text.contains("rustup component add rust-analyzer")));
    assert!(ide.lsp_toml.is_none());
    assert!(m.entries.iter().any(|e| e.text.contains("Сервер Cargo.toml недоступен")), "{:?}", m.entries);
    assert!(m.entries.iter().any(|e| e.text.contains("cargo install --locked crates-lsp")));
}

/// Cargo.toml идёт своему серверу (crates-lsp), файлы .rs — rust-analyzer;
/// у каждого свои документы, диагностика и запросы.
#[test]
fn toml_server_for_cargo_toml() {
    let base = std::env::temp_dir().join(format!("ride_lsp_toml_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let p = Project::create(&base, "demo").unwrap();
    let cargo = p.dir.join("Cargo.toml");
    let mut text = std::fs::read_to_string(&cargo).unwrap();
    text.push_str("\n[package.metadata]\nx = \"ОШИБКА\"\n");
    std::fs::write(&cargo, &text).unwrap();
    let err_line = text.lines().position(|l| l.contains("ОШИБКА")).unwrap();
    let rs = p.dir.join("src").join("demo.rs");
    std::fs::write(&rs, SRC).unwrap();

    let mut b = HeadlessBackend::new(120, 40);
    b.esc_budget = 0;
    let app = Program::new(Box::new(b), Some(menu_bar()), Some(status_line()));
    let fake = env!("CARGO_BIN_EXE_ride-fake-lsp");
    let cfg = Config { language: tvision::locale::Language::Ru, lsp_command: fake.into(), toml_lsp_command: fake.into(), ..Config::default() };
    let mut ide = Ide::new(cfg, true);
    let mut app = app;
    ide.startup(&mut app, vec![p.file().display().to_string()]);
    app.pump(&mut ide);
    let rs_win = ide.open_file(&mut app, &rs, None).unwrap();
    let win = ide.open_file(&mut app, &cargo, None).unwrap();
    let mut t = T { app, ide, win, file: cargo.clone(), input: Rc::default(), frame_input: Rc::default() };
    assert!(t.wait(|t| t.ide.lsp.as_ref().map(|c| c.ready).unwrap_or(false) && t.ide.lsp_toml.as_ref().map(|c| c.ready).unwrap_or(false)));

    // Каждый файл — своему серверу, с правильным languageId.
    assert!(t.wait(|t| t.ed().diags.len() == 1), "нет диагностики в Cargo.toml: {:?}", t.ed().diags);
    assert_eq!((t.ed().diags[0].line, t.ed().diags[0].error), (err_line, true));
    assert!(t.ide.lsp_toml.as_ref().unwrap().is_open(&cargo));
    assert!(!t.ide.lsp_toml.as_ref().unwrap().is_open(&rs));
    assert!(t.ide.lsp.as_ref().unwrap().is_open(&rs));
    assert!(!t.ide.lsp.as_ref().unwrap().is_open(&cargo));
    t.goto(err_line + 1, 1);
    assert_eq!(*t.ide.lsp_state.hint.borrow(), "■ [toml] найдена ОШИБКА");
    let rs_diags = |t: &T| t.app.find::<CodeWindow>(rs_win).unwrap().editor().diags.len();
    assert!(t.wait(|t| rs_diags(t) == 2), "диагностика .rs пропала");
    // Заголовок окна сообщений — оба сервера.
    assert!(t.msgs().win.title.contains(" · "), "{}", t.msgs().win.title);

    // Правка Cargo.toml уходит серверу TOML.
    t.goto(err_line + 1, 1);
    t.key(KeyEvent::new(Key::End, Mods::NONE));
    t.typed("\ny = \"ОШИБКА\"");
    assert!(t.wait(|t| t.ed().diags.len() == 2), "{:?}", t.ed().diags);

    // Дополнение в Cargo.toml: Ctrl+Space и само после «.».
    t.key(KeyEvent::new(Key::Enter, Mods::NONE));
    t.key(KeyEvent::new(Key::Char(' '), Mods::CTRL));
    assert!(t.wait(|t| t.ed().completion.is_some()), "список не открылся");
    t.key(KeyEvent::new(Key::Esc, Mods::NONE));
    t.typed("package.");
    assert!(t.wait(|t| t.ed().completion.is_some()), "после «.» список не открылся");
    t.key(KeyEvent::new(Key::Esc, Mods::NONE));
    // Кавычка значения после «=» — версии пакета (crates-lsp): тоже сам.
    t.key(KeyEvent::new(Key::Enter, Mods::NONE));
    t.typed("serde = \"");
    assert!(t.wait(|t| t.ed().completion.is_some()), "после «= \"» список не открылся");
    t.key(KeyEvent::new(Key::Esc, Mods::NONE));
    // Закрывающая кавычка — нет.
    t.typed("1\"");
    for _ in 0..20 {
        t.app.pump(&mut t.ide);
    }
    assert!(t.ed().completion.is_none(), "закрывающая кавычка открыла список");

    // Список диагностик — из обоих серверов.
    t.cmd(CM_DIAGNOSTICS);
    assert_eq!(t.located().len(), 4, "{:?}", t.msgs().entries);

    // Перезапуск — оба сервера снова в строю.
    t.cmd(CM_LSP_RESTART);
    assert!(t.wait(|t| t.ide.lsp_toml.as_ref().map(|c| c.ready).unwrap_or(false) && t.ide.lsp.is_some()));
    assert!(t.wait(|t| t.ed().diags.len() == 2));

    // Закрыли проект (сохранив правки — иначе среда спросит) — остановлены оба.
    assert!(t.ide.save_all(&mut t.app).is_empty());
    t.cmd(CM_CLOSE_PROJECT);
    assert!(t.ide.lsp.is_none() && t.ide.lsp_toml.is_none());
}

/// Cargo.toml: подсказки сервера (crates-lsp) — серым в конце строки
/// зависимости, обновляются после правки и по просьбе сервера (после
/// сохранения); быстрые исправления (Alt+Enter) — список, правка в тексте.
#[test]
fn cargo_toml_hints_and_quick_fixes() {
    let base = std::env::temp_dir().join(format!("ride_lsp_hints_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let p = Project::create(&base, "demo").unwrap();
    let cargo = p.dir.join("Cargo.toml");
    std::fs::write(&cargo, "[package]\nname = \"demo\"\n\n[dependencies]\nserde = \"1\"\nlegacy = \"0.1\" # old\nbad = \"ОШИБКА\"\n").unwrap();

    let mut b = HeadlessBackend::new(120, 40);
    b.esc_budget = 0;
    let app = Program::new(Box::new(b), Some(menu_bar()), Some(status_line()));
    let fake = env!("CARGO_BIN_EXE_ride-fake-lsp");
    let cfg = Config { language: tvision::locale::Language::Ru, lsp_command: fake.into(), toml_lsp_command: fake.into(), ..Config::default() };
    let mut ide = Ide::new(cfg, true);
    let mut app = app;
    ide.startup(&mut app, vec![p.file().display().to_string()]);
    app.pump(&mut ide);
    let win = ide.open_file(&mut app, &cargo, None).unwrap();
    let mut t = T { app, ide, win, file: cargo.clone(), input: Rc::default(), frame_input: Rc::default() };
    let hint = |t: &T, line: usize| t.ed().hints.iter().find(|(l, _)| *l == line).map(|(_, h)| h.clone());

    // Подсказки: строки с «= "» (name, serde, legacy, bad); у legacy — из частей.
    assert!(t.wait(|t| hint(t, 4).is_some()), "нет подсказок: {:?}", t.ed().hints);
    assert!(hint(&t, 4).unwrap().starts_with("✓ fake"));
    assert_eq!(hint(&t, 5).as_deref(), Some("❌ 9.9.9"));
    assert!(hint(&t, 3).is_none(), "[dependencies] без подсказки");
    // На экране — после текста строки, через два пробела.
    let s = t.app.screen_text();
    assert!(s.lines().any(|l| l.contains("serde = \"1\"  ✓ fake")), "{}", s);
    assert!(s.lines().any(|l| l.contains("legacy = \"0.1\" # old  ❌ 9.9.9")), "{}", s);

    // Правка — подсказки запрашиваются заново (номер запроса растёт).
    let n0 = hint(&t, 4).unwrap();
    t.goto(3, 1);
    t.typed("# x");
    assert!(t.wait(|t| hint(t, 4).map(|h| h != n0).unwrap_or(false)), "после правки подсказки не обновились");
    // Сохранение — сервер просит обновить подсказки (workspace/inlayHint/refresh).
    let n1 = hint(&t, 4).unwrap();
    t.cmd(cm::SAVE);
    assert!(t.wait(|t| hint(t, 4).map(|h| h != n1).unwrap_or(false)), "после refresh подсказки не обновились");

    // Быстрые исправления на строке с ОШИБКА: первое — предпочтительное
    // («Заменить ОШИБКА на ок»), команда без правок отброшена.
    assert!(t.wait(|t| t.ed().diags.iter().any(|d| d.line == 6)));
    t.goto(7, 8);
    // Запрос — напрямую, без цикла событий: список откроется, когда придёт
    // ответ, и Enter для него должен уже ждать в очереди (в цикле событий
    // быстрый ответ открыл бы список раньше, чем тест положит Enter).
    t.ide.lsp_code_actions(&mut t.app);
    t.app.put_event(Event::KeyDown(kb::ENTER));
    let t0 = Instant::now();
    while t.ed().fe.editor.line(6).contains("ОШИБКА") && t0.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
        t.ide.lsp_idle(&mut t.app);
    }
    assert_eq!(t.ed().fe.editor.line(6), "bad = \"ок\"");
    assert!(t.msgs().entries.iter().any(|e| e.text.contains("Исправление: Заменить ОШИБКА на ок")));

    // Второе действие (documentChanges): удалить строку.
    t.pump();
    t.goto(7, 1);
    // Вставка мимо набора: кавычка после «=» сама открыла бы дополнение.
    t.app.find_mut::<CodeWindow>(t.win).unwrap().editor_mut().fe.editor.insert_text("x = \"ОШИБКА\"\n", false);
    assert!(t.wait(|t| t.ed().diags.iter().any(|d| d.line == 6)));
    let lines = t.ed().fe.editor.line_count();
    t.goto(7, 8);
    t.ide.lsp_code_actions(&mut t.app);
    t.app.put_event(Event::KeyDown(KeyEvent::new(Key::Down, Mods::NONE)));
    t.app.put_event(Event::KeyDown(kb::ENTER));
    let t0 = Instant::now();
    while t.ed().fe.editor.line_count() == lines && t0.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
        t.ide.lsp_idle(&mut t.app);
    }
    assert_eq!(t.ed().fe.editor.line_count(), lines - 1);
    assert_eq!(t.ed().fe.editor.line(6), "bad = \"ок\"", "удалена строка с ОШИБКА");

    // Нет исправлений — сообщение; Alt+Enter в редакторе — та же команда.
    t.pump();
    t.goto(1, 1);
    let lines = t.ed().fe.editor.line_count();
    t.key(KeyEvent::new(Key::Enter, Mods::ALT));
    assert!(t.wait(|t| t.msgs().entries.iter().any(|e| e.text.contains("Быстрых исправлений здесь нет"))));
    assert_eq!(t.ed().fe.editor.line_count(), lines, "Alt+Enter не вставляет строку");
    t.ide.shutdown(&mut t.app);
    let _ = std::fs::remove_dir_all(&base);
}

/// Подсказки при наборе: от двух букв имени список открывается сам (тихо —
/// без «вариантов нет»); неполный список запрашивается заново с каждой
/// буквой; выбор элемента из другого модуля догружает и дописывает `use`,
/// курсор остаётся у слова; в комментарии и в строке — не открывается.
#[test]
fn completion_while_typing() {
    let mut t = T::new("typing");
    // Новая строка после «    s» (строка 7).
    t.goto(7, 6);
    t.key(KeyEvent::new(Key::Enter, Mods::NONE));
    t.typed("H");
    t.pump();
    assert!(t.ed().completion.is_none(), "одна буква — рано");
    t.typed("a");
    assert!(t.wait(|t| t.ed().completion.is_some()), "список не открылся сам");
    let detail = |t: &T| t.ed().selected_completion().map(|c| (c.label.clone(), c.detail.clone()));
    assert_eq!(detail(&t).unwrap().0, "HashMap");
    let n0 = detail(&t).unwrap().1;
    // Неполный список — новый запрос с каждой буквой (номер в подробностях растёт).
    t.typed("s");
    assert!(t.wait(|t| detail(t).map(|d| d.1 != n0).unwrap_or(false)), "неполный список не запрошен заново: {:?}", detail(&t));
    // Выбор (Tab): слово вставлено, `use` догружен и дописан в начало, курсор — у слова.
    t.key(KeyEvent::new(Key::Tab, Mods::NONE));
    assert!(t.wait(|t| t.ed().fe.editor.line(0) == "use std::collections::HashMap;"), "нет use: {:?}", t.ed().fe.editor.line(0));
    assert_eq!(t.ed().fe.editor.line(8), "    HashMap");
    let cur = t.ed().fe.editor.cursor();
    assert_eq!((cur.line, cur.col), (8, 11), "курсор — после вставленного слова");
    // Сам открывшийся список: Enter без выбора стрелками — перевод строки.
    t.typed(" he");
    assert!(t.wait(|t| t.ed().completion.is_some()));
    t.key(KeyEvent::new(Key::Enter, Mods::NONE));
    assert!(t.ed().completion.is_none());
    assert_eq!(t.ed().fe.editor.line(8), "    HashMap he", "«he» не заменено вариантом");
    assert_eq!(t.ed().fe.editor.cursor().line, 9, "Enter перевёл строку");
    // …а после выбора стрелкой Enter выбирает.
    t.typed("he");
    assert!(t.wait(|t| t.ed().completion.is_some()));
    t.key(KeyEvent::new(Key::Down, Mods::NONE));
    t.key(KeyEvent::new(Key::Up, Mods::NONE));
    t.key(KeyEvent::new(Key::Enter, Mods::NONE));
    assert!(t.ed().fe.editor.line(9).ends_with("helper"), "{:?}", t.ed().fe.editor.line(9));
    // Нет подходящих — тихо, без сообщения.
    t.typed(" zq");
    for _ in 0..30 {
        t.app.pump(&mut t.ide);
    }
    assert!(!t.msgs().entries.iter().any(|e| e.text.contains("подходящих вариантов нет")), "{:?}", t.msgs().entries);
    // Комментарий и строка — без списка.
    t.key(KeyEvent::new(Key::Esc, Mods::NONE));
    t.typed(" // abc");
    for _ in 0..30 {
        t.app.pump(&mut t.ide);
    }
    assert!(t.ed().completion.is_none(), "в комментарии");
}

#[test]
fn hover_delay_hide_and_stale_reply() {
    let mut t = T::new("hover");
    t.goto(1, 1);
    let eid = t.ed().vs().id;
    let origin = t.app.group.owner_origin_of(eid).unwrap() + t.ed().vs().origin;
    let cursor = t.ed().fe.editor.cursor();
    let point = origin + Point::new(4, 0);
    let set_pointer = |t: &mut T, pos, aged| {
        let mut p = t.ide.lsp_state.pointer.borrow_mut();
        p.pos = Some(pos);
        p.generation += 1;
        p.since = if aged { Instant::now() - Duration::from_millis(500) } else { Instant::now() };
    };
    set_pointer(&mut t, point, false);
    t.pump();
    assert!(t.ed().hover.is_none(), "no popup before debounce");
    set_pointer(&mut t, point, true);
    assert!(t.wait(|t| t.ed().hover.is_some()), "server hover must appear");
    assert!(t.ed().hover.as_ref().unwrap().text.contains("fn helper() -> i32"));
    assert_eq!(t.ed().fe.editor.cursor(), cursor, "hover must not move caret");
    assert!(t.ed().vs().is_focused(), "hover must not steal focus");
    set_pointer(&mut t, origin + Point::new(2, 0), true); // space
    t.pump();
    assert!(t.ed().hover.is_none());
    // Send a request, then leave before the delayed server replies.
    set_pointer(&mut t, point, true);
    t.pump();
    set_pointer(&mut t, Point::new(0, 0), true);
    t.pump();
    std::thread::sleep(Duration::from_millis(250));
    t.pump();
    assert!(t.ed().hover.is_none(), "stale response must not reopen popup");
    set_pointer(&mut t, origin, true); // 'fn': server returns null
    t.pump();
    std::thread::sleep(Duration::from_millis(250));
    t.pump();
    assert!(t.ed().hover.is_none(), "null hover must stay hidden");
    let pointer = t.ide.lsp_state.pointer.clone();
    t.ide.lsp_restart(&mut t.app);
    assert!(std::rc::Rc::ptr_eq(&pointer, &t.ide.lsp_state.pointer), "restart must preserve the backend observer");
    assert!(t.wait(|t| t.ide.lsp.as_ref().map(|c| c.ready).unwrap_or(false)));
    set_pointer(&mut t, point, true);
    assert!(t.wait(|t| t.ed().hover.is_some()), "hover must work after restart");
}

/// Полный путь: сырой ввод → HoverBackend → LSP → Markdown → отрисовка.
#[test]
fn hover_markdown_scroll_transition_refresh_and_escape() {
    let mut t = T::new("hover_markdown");
    let eid = t.ed().vs().id;
    let origin = t.app.group.owner_origin_of(eid).unwrap() + t.ed().vs().origin;
    let main = origin + Point::new(4, 4);
    let helper = origin + Point::new(4, 0);
    let cursor = t.ed().fe.editor.cursor();
    let scroll = t.ed().fe.editor.delta;
    t.mouse(main, 0);
    t.ide.lsp_state.pointer.borrow_mut().since = Instant::now() - Duration::from_millis(450);
    assert!(t.wait(|t| t.ed().hover.is_some()));
    assert!(t.ed().hover.as_ref().unwrap().markdown);
    let rows = t.ed().hover.as_ref().unwrap().rows(t.ed().vs().size);
    assert!(rows.iter().any(|r| r.2.contains("Main")));
    assert!(!rows.iter().any(|r| r.2.contains("**") || r.2.contains("```")));
    assert!(rows.iter().any(|r| r.2.ends_with('█')));
    let inside = origin + Point::new(rows[1].1 + 1, rows[1].0);
    t.mouse(inside, 1);
    assert_eq!(t.ide.lsp_state.pointer.borrow().active.as_ref().unwrap().offset, 3);
    assert_eq!(t.ed().fe.editor.cursor(), cursor);
    assert_eq!(t.ed().fe.editor.delta, scroll);
    assert!(t.ed().vs().is_focused());
    // Возврат на имя сохраняет даже длинную подсказку и текущую прокрутку.
    t.mouse(main, 0);
    assert!(t.ed().hover.is_some());
    assert!(t.ide.lsp_state.pointer.borrow().active.as_ref().unwrap().leaving.is_none());
    let gap = origin + Point::new(100, 0);
    t.mouse(gap, 0);
    assert!(t.ed().hover.is_some());
    t.mouse(inside, 0);
    assert!(t.ide.lsp_state.pointer.borrow().active.as_ref().unwrap().leaving.is_none());
    // Другое имя ждёт обычные 400 мс от движения, без дополнительных 300 мс.
    t.mouse(helper, 0);
    assert!(t.ed().hover.as_ref().unwrap().markdown);
    {
        let mut p = t.ide.lsp_state.pointer.borrow_mut();
        p.active.as_mut().unwrap().leaving = Some(Instant::now() - Duration::from_millis(310));
        p.since = Instant::now() - Duration::from_millis(350);
    }
    t.pump();
    assert!(t.ed().hover.is_none());
    t.ide.lsp_state.pointer.borrow_mut().since = Instant::now() - Duration::from_millis(450);
    assert!(t.wait(|t| t.ed().hover.is_some()));
    assert!(!t.ed().hover.as_ref().unwrap().markdown);
    assert_eq!(t.ide.lsp_state.pointer.borrow().active.as_ref().unwrap().offset, 0);
    t.input.borrow_mut().push_back(RawEvent::Key(KeyEvent::new(Key::Esc, Mods::NONE)));
    t.pump();
    assert!(t.ed().hover.is_none());
    assert!(t.ide.lsp_state.pointer.borrow().active.is_none());
    // Закрытие файла убирает область, которая могла бы поглощать колесо.
    t.mouse(main, 0);
    t.ide.lsp_state.pointer.borrow_mut().since = Instant::now() - Duration::from_millis(450);
    assert!(t.wait(|t| t.ed().hover.is_some()));
    t.app.put_event(Event::Command(Message::with(cm::CLOSE, Info::Id(t.win))));
    t.pump();
    assert!(t.app.find::<CodeWindow>(t.win).is_none());
    assert!(t.ide.lsp_state.pointer.borrow().active.is_none());
}

#[test]
fn hover_document_change_cancels_pending_and_visible() {
    let mut t = T::new("hover_change");
    let eid = t.ed().vs().id;
    let origin = t.app.group.owner_origin_of(eid).unwrap() + t.ed().vs().origin;
    let main = origin + Point::new(4, 4);
    t.mouse(main, 0);
    t.ide.lsp_state.pointer.borrow_mut().since = Instant::now() - Duration::from_millis(450);
    t.pump(); // запрос уже отправлен, учебный сервер ещё ждёт 150 мс
    t.app.find_mut::<CodeWindow>(t.win).unwrap().editor_mut().fe.editor.insert_text(" ", false);
    t.pump();
    std::thread::sleep(Duration::from_millis(220));
    t.pump();
    assert!(t.ed().hover.is_none(), "старый ответ после изменения документа отброшен");
    assert!(t.ide.lsp_state.pointer.borrow().pos.is_none());
    t.mouse(main, 0);
    t.ide.lsp_state.pointer.borrow_mut().since = Instant::now() - Duration::from_millis(450);
    assert!(t.wait(|t| t.ed().hover.is_some()));
    t.app.find_mut::<CodeWindow>(t.win).unwrap().editor_mut().fe.editor.insert_text(" ", false);
    t.pump();
    assert!(t.ed().hover.is_none(), "изменение закрывает уже показанную подсказку");
    assert!(t.ide.lsp_state.pointer.borrow().active.is_none());
}

#[test]
fn hover_typing_closes_without_moving_keyboard_focus() {
    let mut t = T::new("hover_typing");
    let eid = t.ed().vs().id;
    let origin = t.app.group.owner_origin_of(eid).unwrap() + t.ed().vs().origin;
    t.mouse(origin + Point::new(4, 0), 0);
    t.ide.lsp_state.pointer.borrow_mut().since = Instant::now() - Duration::from_millis(450);
    assert!(t.wait(|t| t.ed().hover.is_some()));
    t.input.borrow_mut().push_back(RawEvent::Key(KeyEvent::new(Key::Char('z'), Mods::NONE)));
    t.pump();
    assert!(t.ed().hover.is_none());
    assert!(t.ide.lsp_state.pointer.borrow().active.is_none());
    assert!(t.ed().vs().is_focused());
    assert!(t.ed().fe.editor.text().contains('z'));
}

/// Диагностика публикуется независимо от Hover: первое окно появляется до
/// ответа сервера, затем дополняется Markdown, с общей прокруткой и прежним фокусом.
#[test]
fn diagnostic_hover_combined_updates_and_scrolls() {
    let mut t = T::new("diagnostic_hover_combined");
    assert!(t.wait(|t| t.ed().hover_diags.len() == 5));
    let eid = t.ed().vs().id;
    let origin = t.app.group.owner_origin_of(eid).unwrap() + t.ed().vs().origin;
    let main = origin + Point::new(4, 4);
    let cursor = t.ed().fe.editor.cursor();
    let scroll = t.ed().fe.editor.delta;
    t.mouse(main, 0);
    assert!(t.ed().hover.is_none());
    t.ide.lsp_state.pointer.borrow_mut().since = Instant::now() - Duration::from_millis(450);
    t.pump();
    let popup = t.ed().hover.as_ref().expect("диагностика не должна ждать Hover");
    assert!(popup.diagnostics.starts_with("Ошибка (fixture · E0001)\n`error` overlaps"));
    assert!(popup.diagnostics.contains("Предупреждение (fixture · 42)"));
    assert!(popup.text.is_empty(), "учебный сервер ещё ждёт 150 мс");
    let rows = popup.rows(t.ed().vs().size);
    let inside = origin + Point::new(rows[1].1 + 1, rows[1].0);
    // Уже во время ожидания Hover мышь может перейти внутрь: начало рамки не смещается.
    t.mouse(inside, 0);
    assert!(t.wait(|t| t.ed().hover.as_ref().is_some_and(|p| p.markdown && !p.text.is_empty())));
    assert_eq!(t.ide.lsp_state.pointer.borrow().active.as_ref().unwrap().origin, origin);
    t.mouse(inside, 1);
    assert_eq!(t.ide.lsp_state.pointer.borrow().active.as_ref().unwrap().offset, 3);
    assert_eq!(t.ed().fe.editor.cursor(), cursor);
    assert_eq!(t.ed().fe.editor.delta, scroll);
    assert!(t.ed().vs().is_focused());
    // Оставаться можно над всем диагностируемым участком, а не только исходной буквой.
    t.mouse(origin + Point::new(6, 4), 0);
    assert!(t.ide.lsp_state.pointer.borrow().active.as_ref().unwrap().leaving.is_none());
    t.mouse(inside, 0);
    t.ide.lsp.as_mut().unwrap().did_save(&t.file);
    assert!(t.wait(|t| t.ed().hover.as_ref().is_some_and(|p| p.diagnostics.contains("revision 1"))));
    assert_eq!(t.ide.lsp_state.pointer.borrow().active.as_ref().unwrap().offset, 0);
    assert!(t.ed().hover.as_ref().unwrap().text.contains("Main"));
    t.ide.lsp.as_mut().unwrap().did_save(&t.file);
    assert!(t.wait(|t| t.ed().hover.as_ref().is_some_and(|p| p.diagnostics.is_empty())));
    assert!(t.ed().hover.as_ref().unwrap().text.contains("Main"), "Hover остаётся после снятия диагностики");
}

/// На пробеле, в конце строки и на пустой строке сервер возвращает null Hover,
/// однако буквальная диагностика остаётся видимой до удаления сообщения.
#[test]
fn diagnostic_hover_markers_without_hover_reply() {
    let mut t = T::new("diagnostic_hover_markers");
    assert!(t.wait(|t| t.ed().hover_diags.len() == 5));
    let eid = t.ed().vs().id;
    let origin = t.app.group.owner_origin_of(eid).unwrap() + t.ed().vs().origin;
    for (local, expected) in [(Point::new(1, 5), "space warning"), (Point::new(20, 0), "end of line"), (Point::new(0, 3), "empty line")] {
        t.input.borrow_mut().push_back(RawEvent::Key(KeyEvent::new(Key::Esc, Mods::NONE)));
        t.pump();
        t.ide.lsp.as_mut().unwrap().has_hover = expected != "space warning";
        t.mouse(origin + local, 0);
        t.ide.lsp_state.pointer.borrow_mut().since = Instant::now() - Duration::from_millis(450);
        assert!(t.wait(|t| t.ed().hover.as_ref().is_some_and(|p| p.diagnostics.contains(expected))));
        std::thread::sleep(Duration::from_millis(180));
        t.pump();
        assert!(t.ed().hover.as_ref().unwrap().diagnostics.contains(expected));
        assert!(t.ed().hover.as_ref().unwrap().text.is_empty());
    }
    t.ide.lsp.as_mut().unwrap().did_save(&t.file);
    assert!(t.wait(|t| t.ed().hover_diags.iter().any(|d| d.text.contains("revision 1"))));
    t.ide.lsp.as_mut().unwrap().did_save(&t.file);
    assert!(t.wait(|t| t.ed().hover.is_none()));
    assert!(t.ide.lsp_state.pointer.borrow().active.is_none());
}

/// Ctrl+F12 — символы файла, Ctrl+N — символы проекта: список с фильтром
/// по набору, Enter — к месту, Alt+← — назад.
#[test]
fn symbols_of_file_and_project() {
    let mut t = T::with_size("symbols", 80, 24);
    t.goto(8, 26);
    t.app.put_event(Event::KeyDown(kb::ctrl_f(12)));
    for c in "mai".chars() {
        t.app.put_event(Event::KeyDown(KeyEvent::new(Key::Char(c), Mods::NONE)));
    }
    t.app.put_event(Event::KeyDown(kb::ENTER));
    t.pump();
    assert_eq!(t.ed().fe.editor.cursor(), Pos::new(4, 3), "переход к fn main");
    t.key(KeyEvent::new(Key::Left, Mods::ALT));
    assert_eq!(t.ed().fe.editor.cursor(), Pos::new(7, 25), "Alt+← — назад");

    // Ctrl+N использует слово под курсором; Enter выбирает символ в этом же окне.
    t.app.put_event(Event::KeyDown(kb::ctrl('N')));
    t.app.put_event(Event::KeyDown(kb::ENTER));
    t.pump();
    assert_eq!(t.ed().fe.editor.cursor(), Pos::new(0, 3), "переход к fn helper");
}

#[test]
fn quick_search_switches_sources_in_one_dialog_at_80x24() {
    let mut t = T::with_size("unified_search", 80, 24);
    t.goto(6, 6);
    let mut events = vec![kb::ctrl('P')];
    for (query, next) in [
        ("demo.rs", kb::key(Key::Tab)),
        ("mai", kb::key(Key::Tab)),
        ("helper", kb::key(Key::Tab)),
        ("несуществующая команда", KeyEvent::new(Key::Tab, Mods::SHIFT)),
    ] {
        events.extend(query.chars().map(|c| KeyEvent::new(Key::Char(c), Mods::NONE)));
        events.push(next);
    }
    events.push(kb::ENTER);
    for key in events {
        t.app.put_event(Event::KeyDown(key));
    }
    t.pump();
    assert!(t.app.modal_top().is_none());
    assert_eq!(t.ed().fe.editor.cursor(), Pos::new(0, 3));
    t.key(KeyEvent::new(Key::Left, Mods::ALT));
    assert_eq!(t.ed().fe.editor.cursor(), Pos::new(5, 5));
}

#[test]
fn quick_search_file_preview_uses_unsaved_text_and_escape_preserves_editor_at_80x24() {
    let mut t = T::with_size("quick_preview_files", 80, 24);
    let file = t.file.with_file_name("demo-next.rs");
    std::fs::write(&file, "// disk-preview-token\n").unwrap();
    let editor = &mut t.app.find_mut::<CodeWindow>(t.win).unwrap().editor_mut().fe.editor;
    editor.set_text(&format!("// unsaved-preview-token\n{SRC}{}", "// filler\n".repeat(45)));
    editor.modified = true;
    t.goto(39, 3);
    t.key(KeyEvent::new(Key::Right, Mods::SHIFT));
    let state = (t.ed().fe.editor.cursor(), t.ed().fe.editor.delta, t.ed().fe.editor.selection());
    assert!(state.1.y > 0);
    assert!(state.2.is_some());

    let mut keys = vec![kb::ctrl('P')];
    keys.extend("demo".chars().map(|c| kb::key(Key::Char(c))));
    t.quick_search_steps(keys, &[
        ("src/demo.rs", kb::f(4)),
        ("unsaved-preview-token", kb::key(Key::Down)),
        ("disk-preview-token", kb::f(4)),
        // Escape only after the toggle has removed the preview from the frame.
        ("", kb::key(Key::Esc)),
    ]);
    assert_eq!(Ide::current_window(&t.app), Some(t.win));
    assert_eq!((t.ed().fe.editor.cursor(), t.ed().fe.editor.delta, t.ed().fe.editor.selection()), state);
    assert_eq!(std::fs::read_to_string(&t.file).unwrap(), SRC);
    assert!(t.ed().fe.editor.modified);
    assert_eq!(Ide::windows::<CodeWindow>(&t.app), [t.win]);
}

#[test]
fn quick_search_previews_both_symbol_modes_and_jumps_on_enter_at_80x24() {
    let mut t = T::with_size("quick_preview_symbols", 80, 24);
    let editor = &mut t.app.find_mut::<CodeWindow>(t.win).unwrap().editor_mut().fe.editor;
    editor.set_text(&SRC.replace("fn helper() -> i32 {", "fn helper() -> i32 { // unsaved-symbol-body"));
    editor.modified = true;
    t.goto(8, 26);
    t.quick_search_steps(vec![kb::ctrl_f(12), kb::key(Key::Char('h')), kb::f(4)], &[
        ("›    1  fn helper() -> i32 { // unsaved-symbol-body", kb::ctrl('N')),
        ("[Символы проекта]", kb::key(Key::Char('h'))),
        ("›    1  fn helper() -> i32 { // unsaved-symbol-body", kb::ENTER),
    ]);
    assert_eq!(Ide::current_window(&t.app), Some(t.win));
    assert_eq!(t.ed().fe.editor.cursor(), Pos::new(0, 3));
    assert!(t.ed().fe.editor.modified);
}

#[test]
fn code_folding_uses_server_ranges_and_reveals_the_destination_at_80x24() {
    let mut t = T::with_size("server_folding", 80, 24);
    let text = "// LSP fold start\nconst LSP_HIDDEN_FIRST: i32 = 1;\nconst LSP_HIDDEN_SECOND: i32 = 2;\n// LSP fold end\nconst LSP_VISIBLE: i32 = 3;\n";
    t.app.find_mut::<CodeWindow>(t.win).unwrap().editor_mut().replace_text(text);
    t.goto(1, 1);
    assert!(t.wait(|t| t.app.screen_text().contains("➖│// LSP fold start")), "{}", t.app.screen_text());
    t.key(kb::ctrl_f(3));
    let screen = t.app.screen_text();
    assert!(screen.contains("➕│// LSP fold start") && screen.contains("LSP_VISIBLE"), "{screen}");
    assert!(!screen.contains("LSP_HIDDEN_FIRST"), "{screen}");

    t.ide.open_file(&mut t.app, &t.file, Some((3, 7)));
    t.pump();
    assert_eq!(t.ed().fe.editor.cursor(), Pos::new(2, 6));
    assert!(t.app.screen_text().contains("LSP_HIDDEN_SECOND"));
    assert_eq!(t.ed().fe.editor.text(), text);
}

#[test]
fn quick_search_file_outline_follows_cursor_collapses_and_filters_at_80x24() {
    let mut t = T::with_size("file_outline", 80, 24);
    let source = "fn earlier() {}\nmod outer {\n    fn sibling() {}\n    fn nested() {\n        let sample = 42;\n    }\n}\nfn later() {}\n";
    t.app.find_mut::<CodeWindow>(t.win).unwrap().editor_mut().replace_text(source);
    t.goto(5, 18);
    t.quick_search_steps(vec![kb::ctrl_f(12)], &[
        ("fn      nested", kb::ENTER),
    ]);
    assert_eq!(t.ed().fe.editor.cursor(), Pos::new(3, 7), "Enter должен выбрать функцию под курсором, а не первую строку");

    t.quick_search_steps(vec![kb::ctrl_f(12)], &[
        ("▾ mod     outer", kb::key(Key::Left)),
        ("▾ mod     outer", kb::key(Key::Left)),
        ("▸ mod     outer", kb::key(Key::Right)),
        ("▾ mod     outer", kb::key(Key::Left)),
        ("▸ mod     outer", kb::key(Key::Char('n'))),
        ("▾ mod     outer", kb::ENTER),
    ]);
    assert_eq!(t.ed().fe.editor.cursor(), Pos::new(3, 7), "фильтр должен выбрать совпадение внутри свёрнутой ветви");
}

/// Ctrl+F6 — переименование: все вхождения во всех открытых файлах.
#[test]
fn rename_symbol_everywhere() {
    let mut t = T::new("rename");
    t.goto(8, 26);
    for c in "assist".chars() {
        t.app.put_event(Event::KeyDown(KeyEvent::new(Key::Char(c), Mods::NONE)));
    }
    t.app.put_event(Event::KeyDown(kb::ENTER));
    t.ide.lsp_rename(&mut t.app);
    assert!(t.wait(|t| t.msgs().entries.iter().any(|e| e.text.starts_with("Переименовано «helper»"))), "{:?}", t.msgs().entries);
    let msg = t.msgs().entries.iter().find(|e| e.text.starts_with("Переименовано")).unwrap().text.clone();
    let new = msg.split("→ «").nth(1).and_then(|s| s.split('»').next()).unwrap().to_string();
    assert_ne!(new, "helper");
    assert!(msg.contains("мест 3, файлов 1"), "{msg}");
    let text = t.ed().fe.editor.text();
    assert_eq!(text.matches(&format!("{new}()")).count(), 3, "{text}");
    assert!(t.ed().fe.editor.modified, "правки не сохранены сами");
}

/// Подсказка сигнатуры: после «(» и «,» — подпись с текущим параметром в
/// строке состояния; закрыли скобку — подсказка ушла.
#[test]
fn signature_help_while_typing_arguments() {
    let mut t = T::new("signature");
    // Функция с параметрами — в конец файла.
    t.goto(12, 1);
    t.app.find_mut::<CodeWindow>(t.win).unwrap().editor_mut().fe.editor.insert_text("fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n", false);
    t.goto(10, 15);
    t.key(kb::ENTER);
    let hint = |t: &T| t.ide.lsp_state.hint.borrow().clone();
    t.typed("add(");
    assert!(t.wait(|t| hint(t).contains("fn add(‹a: i32›, b: i32)")), "{:?}", hint(&t));
    t.typed("1,");
    assert!(t.wait(|t| hint(t).contains("fn add(a: i32, ‹b: i32›)")), "{:?}", hint(&t));
    t.typed(" 2)");
    assert!(t.wait(|t| !hint(t).contains("fn add")), "{:?}", hint(&t));
}
