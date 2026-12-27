//! Стенд производительности RIDE: один сценарий на процесс.
//! `ride-bench <сценарий>` печатает строку JSON с результатами.
//! `ride-bench --print N` — дочерний процесс, печатающий N строк вывода cargo.

use std::alloc::{GlobalAlloc, Layout, System};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use ride::dialogs::Config;
use ride::ide::{menu_bar, status_line, Ide};
use ride::model::Project;
use ride::toolwins::{MessagesWindow, ProjectWindow};
use tvision::platform::HeadlessBackend;
use tvision::widgets::treeview::TreeView;
use tvision::*;

// ---------------------------------------------------------------- аллокации

struct Counting;
static ALLOCS: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);
static LIVE: AtomicU64 = AtomicU64::new(0);
static PEAK: AtomicU64 = AtomicU64::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() {
            note_alloc(l.size() as u64);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) };
        LIVE.fetch_sub(l.size() as u64, Relaxed);
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, l, new) };
        if !q.is_null() {
            LIVE.fetch_sub(l.size() as u64, Relaxed);
            note_alloc(new as u64);
        }
        q
    }
}

fn note_alloc(n: u64) {
    ALLOCS.fetch_add(1, Relaxed);
    BYTES.fetch_add(n, Relaxed);
    let live = LIVE.fetch_add(n, Relaxed) + n;
    PEAK.fetch_max(live, Relaxed);
}

// Изменяемая счётчиком статистика не синхронизирует аллокатор: для benchmark
// достаточно приблизительного пикового значения, а точность не должна добавлять блокировки.
#[global_allocator]
static GLOBAL: Counting = Counting;

// ---------------------------------------------------------------- CPU и RSS

#[cfg(windows)]
mod os {
    #[repr(C)]
    #[derive(Default)]
    struct FileTime(u32, u32);
    #[repr(C)]
    #[derive(Default)]
    struct Mem {
        cb: u32,
        faults: u32,
        peak_ws: usize,
        ws: usize,
        a: usize,
        b: usize,
        c: usize,
        d: usize,
        pagefile: usize,
        peak_pagefile: usize,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn GetProcessTimes(h: isize, c: *mut FileTime, e: *mut FileTime, k: *mut FileTime, u: *mut FileTime) -> i32;
        fn K32GetProcessMemoryInfo(h: isize, m: *mut Mem, cb: u32) -> i32;
    }
    /// Время CPU процесса (user+kernel), секунды.
    pub fn cpu() -> f64 {
        let (mut c, mut e, mut k, mut u) = Default::default();
        unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) };
        let t = |f: &FileTime| ((f.1 as u64) << 32 | f.0 as u64) as f64 / 1e7;
        t(&k) + t(&u)
    }
    /// Пиковый рабочий набор, МБ.
    pub fn peak_rss_mb() -> f64 {
        let mut m = Mem { cb: std::mem::size_of::<Mem>() as u32, ..Default::default() };
        unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m, m.cb) };
        m.peak_ws as f64 / 1048576.0
    }
}

#[cfg(unix)]
mod os {
    #[repr(C)]
    struct TimeVal(i64, i64);
    #[repr(C)]
    struct Rusage {
        utime: TimeVal,
        stime: TimeVal,
        maxrss: i64,
        rest: [i64; 13],
    }
    extern "C" {
        fn getrusage(who: i32, r: *mut Rusage) -> i32;
    }
    fn usage() -> Rusage {
        let mut r: Rusage = unsafe { std::mem::zeroed() };
        unsafe { getrusage(0, &mut r) };
        r
    }
    pub fn cpu() -> f64 {
        let r = usage();
        r.utime.0 as f64 + r.utime.1 as f64 / 1e6 + r.stime.0 as f64 + r.stime.1 as f64 / 1e6
    }
    pub fn peak_rss_mb() -> f64 {
        usage().maxrss as f64 / 1024.0
    }
}

// ---------------------------------------------------------------- измерение

struct Sample {
    times: Vec<f64>,
    cpu: f64,
    wall: f64,
    allocs: u64,
    bytes: u64,
    peak_live: u64,
}

/// Выполнить `op` `n` раз; время каждого вызова — в микросекундах.
fn measure(n: usize, mut op: impl FnMut(usize)) -> Sample {
    let (a0, b0) = (ALLOCS.load(Relaxed), BYTES.load(Relaxed));
    PEAK.store(LIVE.load(Relaxed), Relaxed);
    let live0 = LIVE.load(Relaxed);
    let c0 = os::cpu();
    let w0 = Instant::now();
    let mut times = Vec::with_capacity(n);
    for i in 0..n {
        let t = Instant::now();
        op(i);
        times.push(t.elapsed().as_secs_f64() * 1e6);
    }
    let wall = w0.elapsed().as_secs_f64();
    Sample {
        times,
        cpu: os::cpu() - c0,
        wall,
        allocs: ALLOCS.load(Relaxed) - a0,
        bytes: BYTES.load(Relaxed) - b0,
        peak_live: PEAK.load(Relaxed).saturating_sub(live0),
    }
}

fn report(name: &str, unit: &str, s: Sample) {
    let mut t = s.times.clone();
    t.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = t.len();
    let pct = |p: f64| t[((n as f64 - 1.0) * p).round() as usize];
    println!(
        "{{\"scenario\":\"{name}\",\"unit\":\"{unit}\",\"n\":{n},\"median_us\":{:.1},\"p95_us\":{:.1},\"min_us\":{:.1},\"cpu_pct\":{:.0},\"allocs_per_op\":{:.1},\"kb_per_op\":{:.1},\"peak_live_mb\":{:.2},\"peak_rss_mb\":{:.1}}}",
        pct(0.5),
        pct(0.95),
        t[0],
        100.0 * s.cpu / s.wall.max(1e-9),
        s.allocs as f64 / n as f64,
        s.bytes as f64 / n as f64 / 1024.0,
        s.peak_live as f64 / 1048576.0,
        os::peak_rss_mb()
    );
}

// ---------------------------------------------------------------- подготовка

const SNIPPET: &str = r#"/// Документация функции с «кириллицей».
pub fn compute(values: &[i64], limit: usize) -> Result<Vec<i64>, String> {
    let mut out = Vec::with_capacity(values.len());
    for (i, v) in values.iter().enumerate() {
        if i >= limit {
            break;
        }
        // Комментарий: умножаем и проверяем переполнение.
        match v.checked_mul(2) {
            Some(x) => out.push(x),
            None => return Err(format!("overflow at {i}: {v}")),
        }
    }
    let s = "строка с (скобками) и \"кавычками\"";
    let _ = s.len() + 'x' as usize;
    Ok(out)
}

"#;

struct Env {
    app: Program,
    ide: Ide,
    dir: PathBuf,
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn env(name: &str, cfg: Config, setup: impl FnOnce(&Path)) -> Env {
    let base = std::env::temp_dir().join(format!("ride_bench_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut p = Project::create(&base, "demo").unwrap();
    p.open_files.clear();
    p.save().unwrap();
    setup(&p.dir);
    let mut b = HeadlessBackend::new(160, 50);
    b.esc_budget = 0;
    let mut app = Program::new(Box::new(b), Some(menu_bar()), Some(status_line()));
    let mut ide = Ide::new(cfg, true);
    ide.startup(&mut app, vec![p.file().display().to_string()]);
    app.pump(&mut ide);
    Env { app, ide, dir: base }
}

fn no_lsp() -> Config {
    Config { lsp_enabled: false, ..Config::default() }
}

fn big_file(dir: &Path, lines: usize) -> PathBuf {
    let per = SNIPPET.lines().count();
    let f = dir.join("src").join("big.rs");
    std::fs::write(&f, SNIPPET.repeat(lines / per)).unwrap();
    f
}

fn unicode_line(chars: usize) -> String {
    let unit = "Привет, мир! 漢字テキスト 😀👍🏽 e\u{301}ñ — ";
    let mut s = String::new();
    while s.chars().count() < chars {
        s.push_str(unit);
    }
    s
}

fn key(c: char) -> Event {
    Event::KeyDown(KeyEvent::new(Key::Char(c), Mods::NONE))
}

fn file_search() {
    let mut e = env("file_search", no_lsp(), |dir| {
        let line = "let value = compute(value, 42); // a regular source line\n";
        let body = line.repeat(280);
        for folder in 0..40 {
            let dir = dir.join("src").join(format!("group_{folder:02}"));
            std::fs::create_dir_all(&dir).unwrap();
            for file in 0..40 {
                let content = if folder % 10 == 0 && file == 0 { format!("{body}// search_probe_needle\n") } else { body.clone() };
                std::fs::write(dir.join(format!("source_{file:02}.rs")), content).unwrap();
            }
        }
    });
    e.app.put_event(Event::command_event(ride::cmds::CM_FIND_FILES));
    for ch in "search_probe_needle".chars() {
        e.app.put_event(key(ch));
    }
    e.app.put_event(Event::command_event(cm::OK));
    e.app.put_event(Event::command_event(ride::cmds::CM_SHOW_PROJECT));

    let start = Instant::now();
    e.app.step(&mut e.ide);
    let dispatch_ms = start.elapsed().as_secs_f64() * 1000.0;
    e.app.step(&mut e.ide);
    assert_eq!(Ide::current_window(&e.app), e.ide.project_win);
    let ui_ms = start.elapsed().as_secs_f64() * 1000.0;
    loop {
        if e.ide
            .search_results
            .and_then(|id| e.app.find::<ride::toolwins::SearchResultsWindow>(id))
            .is_some_and(|window| window.entries.iter().any(|entry| entry.text == "— Найдено: 4 в файлах: 4"))
        {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "search did not finish");
        if !e.app.step(&mut e.ide) {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    let search_ms = start.elapsed().as_secs_f64() * 1000.0;
    println!("{{\"scenario\":\"file_search\",\"files\":1600,\"matches\":4,\"dispatch_ms\":{dispatch_ms:.3},\"ui_ms\":{ui_ms:.3},\"search_ms\":{search_ms:.3}}}");
}

fn job_output_latency() {
    fn start(e: &mut Env, exe: &Path, marker: Option<&str>) {
        let mut args = vec!["--print-job-rows", "100000"];
        args.extend(marker);
        e.ide.job = Some(ride::runner::Job::start(&e.dir, exe.to_str().unwrap(), &args, "Вывод", ride::runner::After::Nothing).unwrap());
    }

    fn finish(e: &mut Env, started: Instant) -> f64 {
        let deadline = Instant::now() + Duration::from_secs(15);
        while e.ide.job.is_some() {
            assert!(Instant::now() < deadline, "output did not finish");
            if !e.app.step(&mut e.ide) {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        let millis = started.elapsed().as_secs_f64() * 1000.0;
        let messages = e.app.find::<MessagesWindow>(e.ide.messages.unwrap()).unwrap();
        assert_eq!(messages.entries.iter().filter(|e| e.text.contains("job_probe_")).count(), 100_000);
        millis
    }

    let exe = std::env::current_exe().unwrap();
    let mut timed = env("job_output_total", no_lsp(), |_| {});
    let started = Instant::now();
    start(&mut timed, &exe, None);
    let total_ms = finish(&mut timed, started);

    let mut queued = env("job_output_queued", no_lsp(), |_| {});
    start(&mut queued, &exe, Some("writer-ready"));
    let deadline = Instant::now() + Duration::from_secs(15);
    while !queued.dir.join("writer-ready").exists() {
        assert!(Instant::now() < deadline, "output producer did not finish");
        std::thread::sleep(Duration::from_millis(1));
    }
    queued.app.put_event(Event::Nothing);
    queued.app.put_event(Event::command_event(ride::cmds::CM_SHOW_PROJECT));
    let started = Instant::now();
    queued.app.step(&mut queued.ide);
    queued.app.step(&mut queued.ide);
    assert_eq!(Ide::current_window(&queued.app), queued.ide.project_win);
    let ui_ms = started.elapsed().as_secs_f64() * 1000.0;
    finish(&mut queued, started);
    println!("{{\"scenario\":\"job_output_latency\",\"lines\":100000,\"ui_ms\":{ui_ms:.3},\"total_ms\":{total_ms:.3}}}");
}

// ---------------------------------------------------------------- сценарии

fn run(scenario: &str) {
    match scenario {
        "file_search" => file_search(),
        "job_output_latency" => job_output_latency(),
        // Полная перерисовка экрана с большим файлом: курсор вверху / внизу.
        "draw_top" | "draw_bottom" => {
            let mut e = env(scenario, no_lsp(), |_| {});
            let f = big_file(&e.dir.join("demo"), 20_000);
            let line = if scenario == "draw_top" { 1 } else { 19_900 };
            e.ide.open_file(&mut e.app, &f, Some((line, 3))).unwrap();
            e.app.pump(&mut e.ide);
            let s = measure(300, |_| e.app.redraw());
            report(scenario, "redraw", s);
        }
        // Курсор у `{` в строке ~15000: поиск пары при каждой отрисовке.
        "draw_bracket" => {
            let mut e = env(scenario, no_lsp(), |_| {});
            let f = big_file(&e.dir.join("demo"), 20_000);
            // Строка `pub fn compute(...) -> ... {` — 2-я строка фрагмента; `{` в конце.
            let per = SNIPPET.lines().count();
            let line = per * 800 + 2;
            let col = SNIPPET.lines().nth(1).unwrap().chars().count();
            e.ide.open_file(&mut e.app, &f, Some((line, col))).unwrap();
            e.app.pump(&mut e.ide);
            let s = measure(300, |_| e.app.redraw());
            report(scenario, "redraw", s);
        }
        // Простой: pump без событий (redraw + idle), большой файл, курсор внизу.
        "idle_big" => {
            let mut e = env(scenario, no_lsp(), |_| {});
            let f = big_file(&e.dir.join("demo"), 20_000);
            e.ide.open_file(&mut e.app, &f, Some((19_900, 3))).unwrap();
            e.app.pump(&mut e.ide);
            let s = measure(200, |_| e.app.pump(&mut e.ide));
            report(scenario, "pump", s);
        }
        // Набор внизу большого файла (каждая клавиша меняет текст).
        "type_big_bottom" => {
            let mut e = env(scenario, no_lsp(), |_| {});
            let f = big_file(&e.dir.join("demo"), 20_000);
            e.ide.open_file(&mut e.app, &f, Some((19_900, 5))).unwrap();
            e.app.pump(&mut e.ide);
            let typed = ['x', ' ', '1', ';'];
            let s = measure(300, |i| {
                e.app.put_event(key(typed[i % typed.len()]));
                e.app.pump(&mut e.ide);
            });
            report(scenario, "key", s);
        }
        // Набор в середине строки из 20000 символов Unicode (строковый литерал).
        "type_unicode" | "move_unicode" => {
            let mut e = env(scenario, no_lsp(), |_| {});
            let f = e.dir.join("demo").join("src").join("uni.rs");
            std::fs::write(&f, format!("fn main() {{\n    let s = \"{}\";\n}}\n", unicode_line(20_000))).unwrap();
            e.ide.open_file(&mut e.app, &f, Some((2, 10_000))).unwrap();
            e.app.pump(&mut e.ide);
            let typed = ['ж', 'ы', ' ', '字', 'a', '😀'];
            let s = if scenario == "type_unicode" {
                measure(300, |i| {
                    e.app.put_event(key(typed[i % typed.len()]));
                    e.app.pump(&mut e.ide);
                })
            } else {
                let keys = [Key::End, Key::Home, Key::Right, Key::Left, Key::Down, Key::Up];
                measure(300, |i| {
                    e.app.put_event(Event::KeyDown(KeyEvent::new(keys[i % keys.len()], Mods::NONE)));
                    e.app.pump(&mut e.ide);
                })
            };
            report(scenario, "key", s);
        }
        // Дерево проекта: 3000 файлов в 300 каталогах.
        "tree_build" | "tree_scroll" => {
            let mut e = env(scenario, no_lsp(), |dir| {
                for d in 0..300 {
                    let sub = dir.join("src").join(format!("module_{d:03}"));
                    std::fs::create_dir_all(&sub).unwrap();
                    for f in 0..10 {
                        std::fs::write(sub.join(format!("file_{f}.rs")), "fn f() {}\n").unwrap();
                    }
                }
            });
            let pw = e.ide.project_win.unwrap();
            let project = e.ide.project.clone();
            if scenario == "tree_build" {
                let s = measure(30, |_| e.app.find_mut::<ProjectWindow>(pw).unwrap().set_project(project.as_ref()));
                report(scenario, "set_project", s);
            } else {
                {
                    let w = e.app.find_mut::<ProjectWindow>(pw).unwrap();
                    let tid = w.tree_id;
                    w.win.group.find_mut::<TreeView>(tid).unwrap().expand_all();
                }
                e.app.focus(pw);
                e.app.pump(&mut e.ide);
                let s = measure(300, |i| {
                    let k = if (i / 100) % 2 == 0 { Key::Down } else { Key::Up };
                    e.app.put_event(Event::KeyDown(KeyEvent::new(k, Mods::NONE)));
                    e.app.pump(&mut e.ide);
                });
                report(scenario, "key", s);
            }
        }
        // Вывод дочернего процесса (аналог PTY): 100000 строк через Job в окно сообщений.
        "job_output" => {
            let mut e = env(scenario, no_lsp(), |_| {});
            let exe = std::env::current_exe().unwrap();
            let lines = 100_000usize;
            let dir = e.dir.clone();
            let s = measure(1, |_| {
                let job = ride::runner::Job::start(
                    &dir,
                    &exe.display().to_string(),
                    &["--print", &lines.to_string()],
                    "Вывод",
                    ride::runner::After::Nothing,
                )
                .unwrap();
                e.ide.job = Some(job);
                while e.ide.job.is_some() {
                    e.app.pump(&mut e.ide);
                    std::thread::sleep(Duration::from_millis(1));
                }
            });
            let n = e.app.find::<MessagesWindow>(e.ide.messages.unwrap()).unwrap().entries.len();
            eprintln!("строк в окне: {n}");
            report(scenario, "100k_lines", s);
        }
        // Простой после потока вывода: 100000 строк уже в окне сообщений.
        "idle_messages" => {
            let mut e = env(scenario, no_lsp(), |_| {});
            {
                let m = e.app.find_mut::<MessagesWindow>(e.ide.messages.unwrap()).unwrap();
                for i in 0..100_000 {
                    m.push(ride::toolwins::parse_cargo_line(&format!("   Compiling crate_{i} v0.1.0")));
                }
            }
            e.app.pump(&mut e.ide);
            let s = measure(200, |_| e.app.pump(&mut e.ide));
            report(scenario, "pump", s);
        }
        // Простой с сервером LSP (ride-fake-lsp) и открытым большим файлом.
        "idle_lsp" => {
            let fake = std::env::var("RIDE_FAKE_LSP").expect("RIDE_FAKE_LSP");
            let cfg = Config { lsp_command: fake, toml_lsp_command: String::new(), ..Config::default() };
            let mut e = env(scenario, cfg, |_| {});
            let f = big_file(&e.dir.join("demo"), 20_000);
            e.ide.open_file(&mut e.app, &f, Some((19_900, 3))).unwrap();
            for _ in 0..20 {
                e.app.pump(&mut e.ide);
                std::thread::sleep(Duration::from_millis(20));
            }
            let s = measure(200, |_| e.app.pump(&mut e.ide));
            report(scenario, "pump", s);
            e.ide.shutdown(&mut e.app);
        }
        // Разбивка: из чего состоит кадр большого файла.
        "parts_highlight" => {
            let text = SNIPPET.repeat(20_000 / SNIPPET.lines().count());
            let lines: Vec<&str> = text.lines().collect();
            let s = measure(30, |_| {
                let mut st = ride::highlight::State::Normal;
                for l in &lines {
                    let chars: Vec<char> = l.chars().collect();
                    std::hint::black_box(ride::highlight::highlight_line(&chars, &mut st, ride::highlight::Lang::Rust));
                }
            });
            report(scenario, "20k_lines", s);
        }
        "parts_line" => {
            let mut e = env(scenario, no_lsp(), |_| {});
            let f = big_file(&e.dir.join("demo"), 20_000);
            let id = e.ide.open_file(&mut e.app, &f, Some((1, 1))).unwrap();
            e.app.pump(&mut e.ide);
            let w = e.app.find::<ride::codeedit::CodeWindow>(id).unwrap();
            let ed = &w.editor().fe.editor;
            let n = ed.line_count();
            let s = measure(30, |_| {
                for i in 0..n {
                    std::hint::black_box(ed.line(i));
                }
            });
            report(scenario, "20k_line_calls", s);
            let s = measure(30, |_| {
                std::hint::black_box(ed.text());
            });
            report("parts_text", "text()", s);
        }
        // Разбивка набора в длинной строке: обработка клавиши и кадр отдельно.
        "parts_unicode" => {
            let mut e = env(scenario, no_lsp(), |_| {});
            let f = e.dir.join("demo").join("src").join("uni.rs");
            std::fs::write(&f, format!("fn main() {{\n    let s = \"{}\";\n}}\n", unicode_line(20_000))).unwrap();
            e.ide.open_file(&mut e.app, &f, Some((2, 10_000))).unwrap();
            e.app.pump(&mut e.ide);
            let s = measure(300, |_| e.app.redraw());
            report("parts_unicode_redraw", "redraw", s);
            let s = measure(300, |i| {
                let ev = key(['ж', ' ', '字'][i % 3]);
                e.app.handle(ev, Some(&mut e.ide));
            });
            report("parts_unicode_handle_key", "key", s);
            let s = measure(300, |i| {
                let k = [Key::Right, Key::Left][i % 2];
                e.app.handle(Event::KeyDown(KeyEvent::new(k, Mods::NONE)), Some(&mut e.ide));
            });
            report("parts_unicode_handle_move", "key", s);
            let s = measure(300, |_| tvision::AppHandler::idle(&mut e.ide, &mut e.app));
            report("parts_unicode_idle", "idle", s);
        }
        // Обход каталогов дерева: `Path::is_dir` (stat на запись) против `DirEntry::file_type`.
        "parts_fs" => {
            let e = env(scenario, no_lsp(), |dir| {
                for d in 0..300 {
                    let sub = dir.join("src").join(format!("module_{d:03}"));
                    std::fs::create_dir_all(&sub).unwrap();
                    for f in 0..10 {
                        std::fs::write(sub.join(format!("file_{f}.rs")), "fn f() {}\n").unwrap();
                    }
                }
            });
            let src = e.dir.join("demo").join("src");
            fn walk(d: &Path, by_entry: bool) -> usize {
                let mut n = 0;
                for x in std::fs::read_dir(d).unwrap().flatten() {
                    let p = x.path();
                    let dir = if by_entry { x.file_type().map(|t| t.is_dir()).unwrap_or(false) } else { p.is_dir() };
                    n += if dir { walk(&p, by_entry) } else { 1 };
                }
                n
            }
            report(
                "parts_fs_is_dir",
                "walk",
                measure(30, |_| {
                    std::hint::black_box(walk(&src, false));
                }),
            );
            report(
                "parts_fs_file_type",
                "walk",
                measure(30, |_| {
                    std::hint::black_box(walk(&src, true));
                }),
            );
        }
        other => panic!("неизвестный сценарий {other}"),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--print-job-rows") {
        use std::io::Write;
        let n: usize = args[2].parse().unwrap();
        let mut out = std::io::BufWriter::new(std::io::stdout().lock());
        for i in 0..n {
            if i % 10 == 0 {
                writeln!(out, "warning: unused variable `job_probe_{i}`").unwrap();
            } else {
                writeln!(out, "   Compiling job_probe_{i} v0.1.{} (registry)", i % 50).unwrap();
            }
        }
        out.flush().unwrap();
        if let Some(marker) = args.get(3) {
            std::fs::write(marker, []).unwrap();
        }
        return;
    }
    if args.get(1).map(String::as_str) == Some("--print") {
        use std::io::Write;
        let n: usize = args[2].parse().unwrap();
        let mut out = std::io::BufWriter::new(std::io::stdout().lock());
        for i in 0..n {
            if i % 10 == 0 {
                writeln!(out, "warning: unused variable `x_{i}`\n  --> src/module_{}/file.rs:{}:9", i % 300, i % 900 + 1).unwrap();
            } else {
                writeln!(out, "   Compiling crate_{i} v0.1.{} (registry)", i % 50).unwrap();
            }
        }
        return;
    }
    run(args.get(1).expect("сценарий"));
}
