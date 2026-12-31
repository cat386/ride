use super::*;
use tvision::platform::HeadlessBackend;

#[test]
fn clone_dialog_keeps_url_while_browsing() {
    let base = std::env::temp_dir();
    let url = "https://example.test/team/project.git";
    let mut backend = HeadlessBackend::new(100, 30);
    for c in url.chars() {
        backend.push_key(KeyEvent::new(Key::Char(c), Mods::NONE));
    }
    backend.push_key(kb::key(Key::Tab));
    backend.push_key(kb::key(Key::Tab));
    backend.push_key(kb::key(Key::Char(' '))); // кнопка «…»
    backend.push_key(kb::ENTER); // Выбрать этот каталог
    backend.push_key(kb::ENTER); // Клонировать
    let mut app = Program::new(Box::new(backend), None, None);
    assert_eq!(clone_dialog(&mut app, &base), Some(CloneRequest { url: url.into(), parent: base, branch: CloneBranch::Direct(None) }));
}

#[test]
fn git_actions_fit_above_messages_and_empty_status_is_explicit() {
        tvision::locale::set_language(tvision::locale::Language::Ru);
    for (width, height) in [(80, 25), (100, 30), (120, 40)] {
        let mut app = Program::new(Box::new(HeadlessBackend::new(width, height)), Some(crate::ide::menu_bar()), Some(crate::ide::status_line()));
        let desktop = app.desktop().group.vs.size;
        let top = desktop.y - ((desktop.y / 4).clamp(5, 9) - 2);
        let messages = crate::dialogs::insert(&mut app, crate::toolwins::MessagesWindow::new(Rect::new(0, top, width, desktop.y)));
        let mut panel = Panel::open(&mut app);
        let window = app.find::<Window>(panel.window).unwrap();
        assert!(window.group.vs.origin.y + window.group.vs.size.y <= top);
        panel.set(
            &mut app,
            Snapshot {
                root: PathBuf::new(),
                branch: "main".into(),
                upstream: String::new(),
                changes: vec![],
                initial: false,
                repo_state: crate::git::RepoState::Normal,
            },
        );
        app.focus(messages); // Даже поверх активной панели окно сообщений не закрывает кнопки.
        app.redraw();
        let text = app.screen_text();
        for label in ["Нет изменений", "Фильтр", "Открыть", "В индекс", "Из индекса", "Блоки", "Коммит", "Ветка"]
        {
            assert!(text.contains(label), "{label}: {text}");
        }
        assert!(panel.selected(&app).is_none());
    }
}

#[test]
fn git_status_labels_distinguish_staged_worktree_and_conflicts() {
        tvision::locale::set_language(tvision::locale::Language::Ru);
    let mut change = Change { path: "src/main.rs".into(), index: '.', worktree: 'M', unmerged: false };
    assert_eq!(change_label(&change), "Изменён");
    assert_eq!(change_code(&change), " M");
    change.index = 'M';
    assert_eq!(change_label(&change), "Индекс + правки");
    assert_eq!(change_code(&change), "MM");
    change.worktree = '.';
    assert_eq!(change_label(&change), "В индексе");
    assert_eq!(change_code(&change), "M ");
    change.unmerged = true;
    assert_eq!(change_label(&change), "Конфликт");
    change.index = '?';
    change.worktree = '?';
    assert_eq!(change_code(&change), "??");
    assert!(filter_matches(StatusFilter::Untracked, &change));
    assert!(!filter_matches(StatusFilter::Staged, &change));
}

#[test]
fn git_filter_hides_untracked_from_staged_list() {
    let changes = [
        Change { path: "new.txt".into(), index: '?', worktree: '?', unmerged: false },
        Change { path: "src/a.rs".into(), index: 'M', worktree: '.', unmerged: false },
    ];
    assert_eq!(changes.iter().filter(|c| filter_matches(StatusFilter::Staged, c)).count(), 1);
    assert_eq!(changes.iter().filter(|c| filter_matches(StatusFilter::Untracked, c)).count(), 1);
}

#[test]
fn compare_dialog_shows_both_versions_and_counts() {
        tvision::locale::set_language(tvision::locale::Language::Ru);
    let mut app = Program::new(Box::new(tvision::platform::HeadlessBackend::new(100, 30)), None, None);
    let d = compare_dialog(Rect::new(0, 0, 100, 30), "a.txt: индекс ↔ рабочая копия", "a\nb\n", "a\nB\nc\n");
    crate::dialogs::insert(&mut app, d);
    app.redraw();
    let s = app.screen_text();
    assert!(s.contains("a.txt: индекс ↔ рабочая копия — +1 −0 ~1"), "{s}");
    assert!(s.lines().any(|l| l.contains('b') && l.contains('B')), "было и стало — в одной строке:\n{s}");
    let same = compare_dialog(Rect::new(0, 0, 100, 30), "x", "a\n", "a\n");
    assert!(same.win.title.ends_with("без изменений"));
}
