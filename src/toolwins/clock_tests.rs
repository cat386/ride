use super::*;
use crate::ide::Ide;
use tvision::platform::{HeadlessBackend, RawEvent};

fn clock_at_right(program: &Program) -> bool {
    let text = program.screen_text();
    let row: Vec<_> = text.lines().next().unwrap().chars().collect();
    let end = &row[row.len() - 9..];
    end[2] == ':'
        && end[5] == ':'
        && end[8] == ' '
        && [0, 1, 3, 4, 6, 7].into_iter().all(|i| end[i].is_ascii_digit())
}

#[test]
fn menu_clock_follows_resize_without_covering_items() {
        tvision::locale::set_language(tvision::locale::Language::Ru);
    let menu = crate::ide::menu_bar();
    let (x, length) = *menu.bar_positions().last().unwrap();
    let mut backend = HeadlessBackend::new(110, 25);
    backend.input.push_back(RawEvent::Resize(Point::new(
        x + length + MenuClock::CLOCK_WIDTH + MenuClock::LAYOUT_WIDTH,
        25,
    )));
    backend.input.push_back(RawEvent::Resize(Point::new(
        x + length + MenuClock::CLOCK_WIDTH + 2,
        25,
    )));
    backend.input.push_back(RawEvent::Resize(Point::new(x + length + 4, 25)));
    backend.input.push_back(RawEvent::Resize(Point::new(125, 25)));
    let mut app = Program::new(Box::new(backend), Some(menu), None);
    let mut ide = Ide::new(
        crate::dialogs::Config { language: tvision::locale::Language::Ru, lsp_enabled: false, ..Default::default() },
        true,
    );
    MenuClock::install(&mut app);
    let clock = app
        .group
        .children
        .iter_mut()
        .find_map(|view| view.as_any_mut().downcast_mut::<MenuClock>())
        .unwrap();
    clock.values.keyboard.borrow_mut().set_test_label("РУС");
    clock.values.memory.set(Some(42 * 1_048_576));
    app.redraw();
    assert!(clock_at_right(&app));
    assert!(app.screen_text().lines().next().unwrap().contains("РУС  "));
    let screen = app.screen_text();
    let menu = screen.lines().next().unwrap();
    assert!(menu.find("42.00 MiB").unwrap() < menu.find("РУС").unwrap());
    app.step(&mut ide);
    app.redraw();
    assert!(clock_at_right(&app));
    assert!(app.screen_text().lines().next().unwrap().contains("РУС"));
    assert!(!app.screen_text().lines().next().unwrap().contains("MiB"));
    app.step(&mut ide);
    app.redraw();
    assert!(clock_at_right(&app));
    assert!(!app.screen_text().lines().next().unwrap().contains("РУС"));
    assert!(!app.screen_text().lines().next().unwrap().contains("MiB"));
    app.step(&mut ide);
    app.redraw();
    assert!(!clock_at_right(&app));
    assert!(app.screen_text().lines().next().unwrap().contains("Справка"));
    app.step(&mut ide);
    app.redraw();
    assert!(clock_at_right(&app));
    assert!(app.screen_text().lines().next().unwrap().contains("42.00 MiB"));
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn menu_memory_is_refreshed_by_timer_and_not_by_drawing() {
    let mut app = Program::new(
        Box::new(HeadlessBackend::new(125, 25)),
        Some(crate::ide::menu_bar()),
        None,
    );
    MenuClock::install(&mut app);
    let clock = app
        .group
        .children
        .iter()
        .find_map(|view| view.as_any().downcast_ref::<MenuClock>())
        .unwrap();
    let values = clock.values.clone();
    values.memory.set(Some(0));
    app.redraw();
    assert_eq!(values.memory.get(), Some(0));
    app.advance_timers(std::time::Duration::from_secs(1));
    app.get_event();
    assert!(values.memory.get().is_some_and(|bytes| bytes > 0));
}
