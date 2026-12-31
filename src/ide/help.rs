//! Текст справки (`help.txt`, формат tvhc), встроенный в программу при сборке.

/// Текст справки (формат tvhc), встроен в программу.
pub const HELP_SOURCE: &str = include_str!("../help.txt");

pub(super) fn load() -> std::rc::Rc<tvision::HelpFile> {
    let source = crate::i18n::tr(HELP_SOURCE, include_str!("../help.en.txt"));
    std::rc::Rc::new(
        tvision::HelpFile::parse(&source.replace("{{COMMAND_KEYS}}", &crate::ui_commands::help_keys())).expect("embedded help must be valid"),
    )
}

const TOPICS: &[&str] = &["Nocontext", "Start", "Editor", "Lsp", "Build", "ProjectTree", "Messages", "Problems", "Keys", "Dialog", "Settings", "Git"];

pub(super) fn relabel(window: &mut tvision::HelpWindow, help: &std::rc::Rc<tvision::HelpFile>) {
    use tvision::{kb, sf, Ctx, Event, HelpViewer, Key, View};

    window.win.title = crate::i18n::tr("Справка", "Help").into();
    let viewer = window.win.group.find_mut::<HelpViewer>(window.viewer).unwrap();
    let before = viewer.text_lines();
    let mut probe = HelpViewer::new(viewer.vs().bounds(), None, None, viewer.file.clone(), 0);
    let topic = TOPICS
        .iter()
        .copied()
        .find(|topic| {
            probe.switch_to(topic);
            probe.text_lines() == before
        })
        .unwrap_or("Nocontext");
    let scroll = viewer.scroller.delta;
    let selected = viewer.selected_target().map(str::to_owned);
    viewer.file = help.clone();
    viewer.switch_to(topic);
    if let Some(selected) = selected {
        let count = help.topic_by_name(topic).map_or(0, |topic| topic.cross_refs.len());
        let state = viewer.vs().state;
        viewer.vs_mut().state |= sf::FOCUSED;
        let mut ctx = Ctx::new();
        for _ in 0..count {
            if viewer.selected_target() == Some(&selected) {
                break;
            }
            viewer.handle_event(&mut Event::KeyDown(kb::key(Key::Tab)), &mut ctx);
        }
        viewer.vs_mut().state = state;
    }
    viewer.scroller.scroll_to(scroll.x, scroll.y, viewer.vs().size);
}
