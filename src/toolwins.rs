//! Окна-инструменты среды: дерево проекта, сообщения сборки — и маленький «ретранслятор» сообщений.

use crate::i18n::tr;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use emojis_rs::{
    EMOJI_ERROR, EMOJI_FILE, EMOJI_FOLDER, EMOJI_INFO, EMOJI_RUST,
    EMOJI_WARNING,
};
use tvision::event::{MB_LEFT, MB_RIGHT};
use tvision::*;

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

use crate::cmds::*;
use crate::file_selector::{OpenFilesSelector, SelectorFile};
use crate::model::{cargo_layout, Project};

/// Палитра окон-инструментов.
pub fn tool_palette() -> &'static [u8] {
    tvision::color::palettes::CYAN_DIALOG
}

/// Состояние пассивных индикаторов, переживающее изменение ширины меню.
struct MenuValues {
    keyboard: RefCell<crate::keyboard_layout::KeyboardLayout>,
    memory: std::cell::Cell<Option<u64>>,
    files: RefCell<(Vec<SelectorFile>, Option<ViewId>)>,
}

enum IndicatorKind {
    Memory,
    Layout,
    Clock,
}

struct MenuIndicator {
    vs: ViewState,
    kind: IndicatorKind,
    values: Rc<MenuValues>,
}

impl View for MenuIndicator {
    tvision::impl_view_basics!();

    fn palette(&self) -> &'static [u8] {
        color::palettes::MENU_VIEW
    }

    fn draw(&self, dc: &mut DrawCtx) {
        let text = match self.kind {
            IndicatorKind::Memory => self.values.memory.get().map(|bytes| {
                let mib = bytes as f64 / 1_048_576.0;
                if mib >= 1024.0 {
                    format!("{:.2} GiB   ", mib / 1024.0)
                } else {
                    format!("{mib:.2} MiB   ")
                }
            }),
            IndicatorKind::Layout => self
                .values
                .keyboard
                .borrow_mut()
                .label()
                .map(|label| format!("{label:>3}  ")),
            IndicatorKind::Clock => {
                let now = platform::time::now();
                Some(format!(
                    "{:02}:{:02}:{:02} ",
                    now.hour, now.minute, now.second
                ))
            }
        };
        if let Some(text) = text {
            let width = self.vs.size.x;
            let mut row = DrawBuffer::new(width as usize);
            row.move_str(0, &text, dc.color(1));
            dc.write_line(0, 0, width, 1, &row);
        }
    }
}

/// Таймер памяти и набор виджетов строки меню.
pub(crate) struct MenuClock {
    vs: ViewState,
    values: Rc<MenuValues>,
    system: System,
    memory_timer: TimerId,
    visible: Option<(usize, bool)>,
    selector: Option<ViewId>,
    selector_bounds: Option<Rect>,
}

impl MenuClock {
    const MEMORY_WIDTH: i32 = 12;
    const CLOCK_WIDTH: i32 = 9;
    const LAYOUT_WIDTH: i32 = 5;
    const FILES_WIDTH: i32 = OpenFilesSelector::WIDTH;

    pub(crate) fn install(app: &mut Program) {
        if app.menu_bar_id.is_none() {
            return;
        }
        let vs = ViewState::new(Rect::default());
        let memory_timer = app
            .ctx
            .start_repeating_timer(vs.id, std::time::Duration::from_secs(1));
        let values = Rc::new(MenuValues {
            keyboard: RefCell::new(
                crate::keyboard_layout::KeyboardLayout::new(),
            ),
            memory: std::cell::Cell::new(None),
            files: RefCell::new((Vec::new(), None)),
        });
        let mut clock = Self {
            vs,
            values,
            system: System::new(),
            memory_timer,
            visible: None,
            selector: None,
            selector_bounds: None,
        };
        clock.refresh_memory();
        app.group.add(clock);
        Self::sync(app);
    }

    pub(crate) fn sync(app: &mut Program) {
        let Some(bar_id) = app.menu_bar_id else { return };
        let Some(bar) = app.find::<MenuBar>(bar_id) else { return };
        let reserved =
            bar.menu.bar_positions().last().map_or(0, |&(x, width)| x + width);
        let bar_width = bar.vs.size.x;
        let available = bar_width - reserved;
        let Some(clock) = app
            .group
            .children
            .iter_mut()
            .find_map(|view| view.as_any_mut().downcast_mut::<Self>())
        else {
            return;
        };
        let has_files = !clock.values.files.borrow().0.is_empty();
        let selector_visible = has_files && available >= Self::FILES_WIDTH;
        let available =
            available - if selector_visible { Self::FILES_WIDTH } else { 0 };
        let clock_layout = Self::CLOCK_WIDTH + Self::LAYOUT_WIDTH;
        let visible = usize::from(available >= Self::CLOCK_WIDTH)
            + usize::from(available >= clock_layout)
            + usize::from(available >= clock_layout + Self::MEMORY_WIDTH);
        let indicators_width =
            (if visible >= 3 { Self::MEMORY_WIDTH } else { 0 })
                + (if visible >= 2 { Self::LAYOUT_WIDTH } else { 0 })
                + (if visible >= 1 { Self::CLOCK_WIDTH } else { 0 });
        let selector_x = bar_width
            - indicators_width
            - if selector_visible { Self::FILES_WIDTH } else { 0 };
        clock.selector_bounds = selector_visible.then(|| {
            Rect::new(selector_x, 0, selector_x + Self::FILES_WIDTH, 1)
        });
        clock.vs.set_bounds(clock.selector_bounds.unwrap_or_default());
        if clock.visible == Some((visible, selector_visible)) {
            return;
        }
        clock.visible = Some((visible, selector_visible));

        // Штатные пункты меню первичны; при нехватке места индикаторы
        // скрываются раньше selector, который идёт первым в контейнере.
        let mut widgets = tvision::widgets::BarWidgets::new(
            tvision::widgets::BarAlignment::Right,
        );
        clock.selector = None;
        if selector_visible {
            let (files, active) = &*clock.values.files.borrow();
            let mut selector = OpenFilesSelector::new(Rect::default());
            selector.set_files(files.clone(), *active);
            clock.selector = Some(widgets.add(selector, Self::FILES_WIDTH));
        }
        for (need, kind, width) in [
            (3, IndicatorKind::Memory, Self::MEMORY_WIDTH),
            (2, IndicatorKind::Layout, Self::LAYOUT_WIDTH),
            (1, IndicatorKind::Clock, Self::CLOCK_WIDTH),
        ] {
            if visible >= need {
                widgets.add(
                    MenuIndicator {
                        vs: ViewState::new(Rect::default()),
                        kind,
                        values: clock.values.clone(),
                    },
                    width,
                );
            }
        }
        if let Some(bar) = app.find_mut::<MenuBar>(bar_id) {
            bar.set_widgets(widgets);
        }
        app.request_redraw();
    }

    pub(crate) fn set_open_files(
        app: &mut Program,
        files: Vec<SelectorFile>,
        active: Option<ViewId>,
    ) {
        let Some(clock) = app
            .group
            .children
            .iter_mut()
            .find_map(|view| view.as_any_mut().downcast_mut::<Self>())
        else {
            return;
        };
        clock.values.files.replace((files.clone(), active));
        Self::sync(app);

        let selector = app.group.children.iter().find_map(|view| {
            view.as_any()
                .downcast_ref::<Self>()
                .and_then(|clock| clock.selector)
        });
        if let Some(selector) = selector {
            if let Some(bar) = app.menu_bar_mut() {
                if let Some(group) = bar.as_group_mut() {
                    if let Some(widget) =
                        group.find_mut::<OpenFilesSelector>(selector)
                    {
                        widget.set_files(files, active);
                    }
                }
            }
        }
    }

    fn refresh_memory(&mut self) {
        let pid = Pid::from_u32(std::process::id());
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[pid]),
            true,
            ProcessRefreshKind::nothing().with_memory(),
        );
        self.values.memory.set(self.system.process(pid).map(|p| p.memory()));
    }
}

impl View for MenuClock {
    tvision::impl_view_basics!();

    fn handle_event(&mut self, ev: &mut Event, ctx: &mut Ctx) {
        if let Event::MouseDown(mouse) = ev {
            if self
                .selector_bounds
                .is_some_and(|bounds| bounds.contains(mouse.pos))
            {
                if let Some(selector) = self.selector {
                    let (files, active) = &*self.values.files.borrow();
                    OpenFilesSelector::open_popup(
                        ctx,
                        selector,
                        files.clone(),
                        *active,
                    );
                    ev.clear();
                    return;
                }
            }
        }
        if matches!(ev, Event::Broadcast(m) if m.command == cm::TIMER && m.info == Info::Int(self.memory_timer.0 as i64))
        {
            self.refresh_memory();
            ctx.with_program(Self::sync);
        }
    }

    fn draw(&self, _dc: &mut DrawCtx) {}
}

// ======================================================================
// Ретранслятор
// ======================================================================

/// Невидимое представление: превращает широковещательное сообщение
/// `cm::LIST_ITEM_SELECTED` от списка/дерева `watch` в команду `command`.
///
/// Списки сообщают о выборе соседям по окну, а не самому окну и не
/// программе; ретранслятор, вставленный в то же окно, пересылает выбор
/// дальше — до обработчика среды.
pub struct Relay {
    /// Состояние представления (невидимое, нулевого размера).
    pub vs: ViewState,
    /// Список или дерево, чей выбор пересылается.
    pub watch: ViewId,
    /// Команда, которую получит среда (с `Info::Id` списка).
    pub command: u16,
}

impl Relay {
    /// Ретранслятор выбора в `watch` → команда `command`.
    pub fn new(watch: ViewId, command: u16) -> Self {
        let mut vs = ViewState::new(Rect::new(0, 0, 0, 0));
        vs.state &= !sf::VISIBLE;
        Relay { vs, watch, command }
    }
}

impl View for Relay {
    tvision::impl_view_basics!();

    fn draw(&self, _dc: &mut DrawCtx) {}

    fn handle_event(&mut self, ev: &mut Event, ctx: &mut Ctx) {
        if let Event::Broadcast(m) = ev {
            if m.command == cm::LIST_ITEM_SELECTED
                && m.info == Info::Id(self.watch)
            {
                ctx.post_command(self.command, Info::Id(self.watch));
            }
        }
    }
}

/// Общие методы окон-инструментов (окно + группа).
macro_rules! tool_window_view {
    () => {
        tool_window_view!(16, 5);
    };
    ($min_width:expr, $min_height:expr) => {
        tvision::impl_group_basics!(win.group);

        fn as_window(&self) -> Option<&Window> {
            Some(&self.win)
        }

        fn draw(&self, dc: &mut DrawCtx) {
            self.win.draw_window(dc);
        }

        fn palette(&self) -> &'static [u8] {
            self.win.palette
        }

        fn set_state(&mut self, flag: u16, enable: bool) {
            self.win.set_window_state(flag, enable);
        }

        fn valid(&mut self, command: u16, ctx: &mut Ctx) -> bool {
            self.win.group.valid(command, ctx)
        }

        fn size_limits(&self, owner_size: Point) -> (Point, Point) {
            (Point::new($min_width, $min_height), owner_size)
        }
    };
}

/// Если в окне `win` в фокусе представление `id` и нажат Enter — послать команду.
pub fn enter_to_command(
    win: &Window,
    id: ViewId,
    ev: &mut Event,
    ctx: &mut Ctx,
    command: u16,
) {
    if let Event::KeyDown(k) = ev {
        if k.key == Key::Enter
            && k.mods == Mods::NONE
            && win.group.current_view().map(|v| v.vs().id) == Some(id)
        {
            ctx.post_command(command, Info::Id(id));
            ev.clear();
        }
    }
}

// ======================================================================
// Дерево проекта
// ======================================================================

/// Дерево проекта: исходники пакета и участников workspace, Cargo.toml.
/// Данные узла (`TreeNode::data`): `dir:<путь>`, `file:<путь>`.
pub struct ProjectWindow {
    /// Окно со стандартной рамкой и полосой прокрутки.
    pub win: Window,
    /// Дерево (`TreeView`) внутри окна.
    pub tree_id: ViewId,
}

impl ProjectWindow {
    /// Пустое дерево «(нет проекта)»; узлы задаёт среда при открытии проекта.
    pub fn new(bounds: Rect) -> Self {
        let mut win = Window::new(bounds, tr("Проект", "Project"), 0);
        win.palette = tool_palette();
        win.group.vs.help_ctx = HC_PROJECT;
        let vsb = win.standard_scroll_bar(true);
        let mut tree = TreeView::new(
            win.interior(),
            vec![TreeNode::new(tr("(нет проекта)", "(no project)"))],
            Some(vsb),
            None,
        );
        tree.vs.grow_mode = gf::GROW_HI_X | gf::GROW_HI_Y;
        tree.vs.help_ctx = HC_PROJECT;
        let tree_id = win.add(tree);
        win.add(Relay::new(tree_id, CM_PROJ_OPEN));
        ProjectWindow { win, tree_id }
    }

    /// Перестроить дерево (сохраняя раскрытые узлы и курсор, где возможно).
    pub fn set_project(&mut self, p: Option<&Project>) {
        let roots = match p {
            None => {
                vec![TreeNode::new(tr("(нет проекта)", "(no project)")).data("")]
            }
            Some(p) => {
                let mut root = TreeNode::new(&p.name)
                    .icon('⚙') // ◘
                    .expanded(true)
                    .data("project");
                // Узлы пакета и участников workspace, затем файлы корня.
                let layout = cargo_layout(&p.dir);
                for n in crate_children(&p.dir) {
                    root = root.child(n);
                }
                for m in &layout.members {
                    // Имя пакета (путь к нему — в заголовке окна открытого файла).
                    let mut node =
                        TreeNode::new(&format!("{EMOJI_FOLDER} {}", m.name))
                            .data(&format!("dir:{}", m.dir.display()));
                    for n in crate_children(&m.dir) {
                        node = node.child(n);
                    }
                    node = node.child(file_leaf(
                        "Cargo.toml",
                        &m.dir.join("Cargo.toml"),
                    ));
                    root = root.child(node);
                }
                root.children
                    .sort_by_key(|node| node.data.starts_with("file:"));
                vec![root
                    .child(file_leaf("Cargo.toml", &p.dir.join("Cargo.toml")))]
            }
        };
        if let Some(t) = self.win.group.find_mut::<TreeView>(self.tree_id) {
            // Запоминаем раскрытые узлы по тексту пути.
            let mut open: Vec<Vec<usize>> = Vec::new();
            t.for_each(|path, n| {
                if n.expanded {
                    open.push(Vec::from(path));
                }
            });
            let open_texts: Vec<Vec<String>> =
                open.iter().map(|p| t.path_texts(p)).collect();
            let cur = t.cursor_path().map(|p| t.path_texts(&p));
            t.set_roots(roots);
            let mut expand: Vec<Vec<usize>> = Vec::new();
            t.for_each(|path, _| expand.push(Vec::from(path)));
            for p in expand {
                if open_texts.contains(&t.path_texts(&p)) {
                    t.expand(&p);
                }
            }
            if let Some(cur) = cur {
                let mut all: Vec<Vec<usize>> = Vec::new();
                t.for_each(|path, _| all.push(path.to_vec()));
                if let Some(p) =
                    all.into_iter().find(|p| t.path_texts(p) == cur)
                {
                    t.select_path(&p);
                }
            }
        }
    }

    /// Данные узла под курсором.
    pub fn current_data(&self) -> Option<String> {
        self.win
            .group
            .find::<TreeView>(self.tree_id)
            .and_then(|t| t.current())
            .map(|n| n.data.clone())
    }

    /// Правый щелчок по дереву: выделить узел под мышью и показать меню у
    /// мыши. `false` — щелчок мимо дерева (рамка, полоса прокрутки).
    fn right_click(&mut self, m: MouseEvent, ctx: &mut Ctx) -> bool {
        // `m.pos` — в координатах владельца окна; дереву нужны координаты окна.
        let in_window = m.pos - self.win.group.vs.origin;
        let Some(tree) = self.win.group.find_mut::<TreeView>(self.tree_id)
        else {
            return false;
        };
        let local = tree.vs.make_local(in_window);
        if local.x < 0
            || local.y < 0
            || local.x >= tree.vs.size.x
            || local.y >= tree.vs.size.y
        {
            return false;
        }
        // Пустое место бывает только под последней строкой, когда все строки
        // помещаются и дерево не прокручено. Тогда выбирается корень проекта:
        // файловые пункты недоступны, новый файл создаётся в `src`.
        if (local.y as usize) < tree.row_count() {
            // Строку выбирает само дерево — обычным щелчком левой. Точка — у
            // правого края строки, чтобы не попасть в стрелку и не свернуть узел.
            let pos =
                Point::new(tree.vs.origin.x + tree.vs.size.x - 1, in_window.y);
            let left = MouseEvent {
                pos,
                buttons: MB_LEFT,
                double: false,
                mods: Mods::NONE,
                wheel: 0,
            };
            tree.handle_event(&mut Event::MouseDown(left), ctx);
        } else {
            tree.set_cursor_row(0);
        }
        let data = tree.current().map(|n| n.data.clone()).unwrap_or_default();
        set_tree_commands(ctx, &data);
        let id = self.win.group.vs.id;
        ctx.with_program(move |app| {
            app.focus(id);
            let origin = app.group.owner_origin_of(id).unwrap_or_default();
            app.ctx.popup_menu(Rc::new(project_menu()), origin + m.pos);
        });
        true
    }
}

/// Контекстное меню дерева проекта. Клавиши — те же, что в самом дереве;
/// поиск и замена идут по всему проекту.
pub fn project_menu() -> Menu {
    Menu::new()
        .item_key(
            tr("~Н~овый файл...", "~N~ew file..."),
            CM_TREE_NEW,
            kb::key(Key::Ins),
            "Ins",
        )
        .item_key(
            tr("~П~ереименовать...", "~R~ename..."),
            CM_TREE_RENAME,
            kb::ctrl('R'),
            "Ctrl+R",
        )
        .item_key(
            tr("~У~далить...", "~D~elete..."),
            CM_TREE_DELETE,
            kb::key(Key::Del),
            "Del",
        )
        .separator()
        .item(tr("Найти в ~ф~айлах...", "Find in f~i~les..."), CM_FIND_FILES)
        .item(
            tr("Заменить в фа~й~лах...", "Replace in file~s~..."),
            CM_REPLACE_FILES,
        )
}

/// Доступность команд дерева по данным выбранного узла `data`: создать —
/// при открытом проекте, переименовать и удалить — только файл.
pub fn set_tree_commands(ctx: &mut Ctx, data: &str) {
    let file = data.starts_with("file:");
    ctx.set_command(CM_TREE_NEW, !data.is_empty());
    ctx.set_command(CM_TREE_RENAME, file);
    ctx.set_command(CM_TREE_DELETE, file);
}

/// Узел каталога с файлами `.rs` (рекурсивно, каталоги вперёд).
/// Лист дерева — файл.
fn file_leaf(name: &str, path: &Path) -> TreeNode {
    let icon = if path.extension().is_some_and(|ext| ext == "rs") {
        EMOJI_RUST
    } else {
        EMOJI_FILE
    };
    TreeNode::new(&format!("{icon} {name}"))
        .data(&format!("file:{}", path.display()))
}

/// Содержимое пакета Cargo в каталоге `dir`: свёрнутые каталоги и `build.rs`.
fn crate_children(dir: &Path) -> Vec<TreeNode> {
    let mut v = Vec::new();
    for sub in ["src", "tests", "examples", "benches"] {
        let d = dir.join(sub);
        if d.is_dir() {
            v.push(dir_node(sub, &d));
        }
    }
    if dir.join("build.rs").is_file() {
        v.push(file_leaf("build.rs", &dir.join("build.rs")));
    }
    v
}

/// Узел каталога в дереве проекта: подкаталоги, затем файлы `.rs`, каждый
/// список — по алфавиту.
fn dir_node(name: &str, dir: &Path) -> TreeNode {
    let mut node = TreeNode::new(&format!("{EMOJI_FOLDER} {name}"))
        .data(&format!("dir:{}", dir.display()));
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut files: Vec<PathBuf> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if crate::fileio::entry_is_dir(&e) {
                dirs.push(p);
            } else if p.extension().map(|x| x == "rs").unwrap_or(false) {
                files.push(p);
            }
        }
    }
    dirs.sort();
    files.sort();
    for d in dirs {
        let n = d
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        node = node.child(dir_node(&n, &d));
    }
    for f in files {
        let n = f
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        node = node.child(file_leaf(&n, &f));
    }
    node
}

impl View for ProjectWindow {
    tool_window_view!();

    fn handle_event(&mut self, ev: &mut Event, ctx: &mut Ctx) {
        // Операции с файлами: Ins — создать, Ctrl+R — переименовать, Del
        // (приходит и командой «Удалить выделенное») — удалить. Правая
        // кнопка — меню с этими же командами и поиском по файлам.
        let op = match ev {
            Event::KeyDown(k) if k.key == Key::Ins && k.mods == Mods::NONE => {
                Some(CM_TREE_NEW)
            }
            Event::KeyDown(k) if *k == kb::ctrl('R') => Some(CM_TREE_RENAME),
            Event::KeyDown(k) if k.key == Key::Del && k.mods == Mods::NONE => {
                Some(CM_TREE_DELETE)
            }
            Event::Command(m) if m.command == cm::CLEAR => Some(CM_TREE_DELETE),
            _ => None,
        };
        if let Event::MouseDown(m) = ev {
            if m.buttons & MB_RIGHT != 0 && self.right_click(*m, ctx) {
                ev.clear();
                return;
            }
        }
        if let Some(c) = op {
            ctx.post_command(c, Info::None);
            ev.clear();
            return;
        }
        self.win.handle_window_event(ev, ctx);
    }
}

// ======================================================================
// Сообщения
// ======================================================================

/// Вид сообщения.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MsgKind {
    /// Событие среды или обычный вывод команды.
    Info,
    /// Ошибка компилятора, паника или сбой команды.
    Error,
    /// Предупреждение компилятора.
    Warning,
    /// Пояснение к предыдущей ошибке (`note:`, `help:`) — без значка.
    Note,
    /// Найденное место (поиск по файлам, ссылки): F8 ходит по нему, но
    /// это не замечание компилятора и в счёт ошибок не входит.
    Found,
}

/// Строка в окне сообщений.
#[derive(Clone, Debug, PartialEq)]
pub struct MsgEntry {
    /// Текст строки (без значка).
    pub text: String,
    /// Вид: от него зависят значок и переход по F8.
    pub kind: MsgKind,
    /// Место: файл (как напечатал cargo — относительно проекта), строка, столбец (с 1).
    pub loc: Option<(String, usize, usize)>,
}

impl MsgEntry {
    pub(crate) fn display_text(&self) -> String {
        match self.kind {
            MsgKind::Error => format!("{EMOJI_ERROR}  {}", self.text),
            MsgKind::Warning => format!("{EMOJI_WARNING}  {}", self.text),
            MsgKind::Note => format!("  {}", self.text),
            MsgKind::Found => format!("🔍  {}", self.text),
            MsgKind::Info => format!("{EMOJI_INFO}  {}", self.text),
        }
    }
}

/// Итоги тестов за запуск: `cargo test` печатает строку «test result:» для
/// каждого тестового бинарника (и doc-тестов) — их складываем.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TestCounts {
    /// Пройдено тестов.
    pub passed: u32,
    /// Упало тестов.
    pub failed: u32,
    /// Пропущено (`#[ignore]`).
    pub ignored: u32,
    /// Была хотя бы одна строка итогов (иначе тесты не дошли до запуска).
    pub seen: bool,
}

impl TestCounts {
    /// Прибавить итоги ещё одного тестового бинарника.
    pub fn add(&mut self, o: TestCounts) {
        self.passed += o.passed;
        self.failed += o.failed;
        self.ignored += o.ignored;
        self.seen |= o.seen;
    }
}

/// «test result: FAILED. 3 passed; 1 failed; 2 ignored; 0 measured; …».
pub fn test_result_counts(line: &str) -> Option<TestCounts> {
    let rest = line.trim().strip_prefix("test result:")?;
    let mut c = TestCounts { seen: true, ..TestCounts::default() };
    for part in rest.split(['.', ';']) {
        let mut w = part.split_whitespace();
        let (Some(n), Some(what)) = (w.next(), w.next()) else { continue };
        let Ok(n) = n.parse::<u32>() else { continue };
        match what {
            "passed" => c.passed = n,
            "failed" => c.failed = n,
            "ignored" => c.ignored = n,
            _ => {}
        }
    }
    Some(c)
}

/// Разбор строки cargo в формате `--message-format=short`:
/// `src/main.rs:12:5: error[E0425]: cannot find value`.
pub fn parse_cargo_line(line: &str) -> MsgEntry {
    let t = line.trim_end();
    let (kind, loc) = classify_cargo_line(t);
    MsgEntry { text: t.to_string(), kind, loc }
}

/// Сохраняет буфер строки, уже выделенный потоком чтения cargo.
pub(crate) fn parse_owned_cargo_line(mut text: String) -> MsgEntry {
    text.truncate(text.trim_end().len());
    let (kind, loc) = classify_cargo_line(&text);
    MsgEntry { text, kind, loc }
}

fn classify_cargo_line(t: &str) -> (MsgKind, Option<(String, usize, usize)>) {
    // Падение теста: «thread 'a::b' panicked at src/lib.rs:10:5:» (Rust 1.73+)
    // или «… panicked at 'сообщение', src/lib.rs:10:5» — место с пробелами
    // до пути общий разбор ниже не берёт.
    if let Some(p) = t.find("panicked at ") {
        let tail = t[p + "panicked at ".len()..].trim_end_matches(':');
        let tail = tail.rsplit(", ").next().unwrap_or(tail);
        let mut it = tail.rsplitn(3, ':');
        if let (Some(col), Some(line_no), Some(file)) =
            (it.next(), it.next(), it.next())
        {
            if let (Ok(line_no), Ok(col)) =
                (line_no.parse::<usize>(), col.parse::<usize>())
            {
                if !file.is_empty() && !file.contains(' ') {
                    return (
                        MsgKind::Error,
                        Some((file.to_string(), line_no, col)),
                    );
                }
            }
        }
    }
    // «test a::b ... FAILED» — упавший тест (место — в строке «panicked at»).
    if t.starts_with("test ") && t.ends_with(" ... FAILED") {
        return (MsgKind::Error, None);
    }
    let kind_of = |s: &str| {
        let s = s.trim_start();
        if s.starts_with("error") {
            MsgKind::Error
        } else if s.starts_with("warning") {
            MsgKind::Warning
        } else if s.starts_with("note") || s.starts_with("help") {
            MsgKind::Note
        } else {
            MsgKind::Info
        }
    };
    // Ищем «:строка:столбец:» — путь может содержать «C:\».
    for (i, _) in t.match_indices(':') {
        let Some((line, tail)) = t[i + 1..].split_once(':') else { break };
        if line.is_empty() || !line.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let Some((col, rest)) = tail.split_once(':') else { break };
        if col.is_empty() || !col.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let file = t[..i].trim().trim_start_matches("--> ");
        if !file.is_empty() && !file.contains(' ') {
            return (
                kind_of(rest),
                Some((
                    file.to_string(),
                    line.parse().unwrap_or(1),
                    col.parse().unwrap_or(1),
                )),
            );
        }
    }
    let start = t.trim_start().as_bytes();
    let kind = if start
        .get(..5)
        .is_some_and(|p| p.eq_ignore_ascii_case(b"error"))
    {
        MsgKind::Error
    } else if start.get(..7).is_some_and(|p| p.eq_ignore_ascii_case(b"warning"))
    {
        MsgKind::Warning
    } else {
        MsgKind::Info
    };
    (kind, None)
}

/// Верхняя координата Y области, куда встаёт панель над «Сообщениями».
pub fn stack_above_messages(app: &Program) -> i32 {
    let extent = app.desktop().group.vs.extent();
    app.desktop()
        .group
        .children
        .iter()
        .find_map(|v| {
            v.as_any()
                .downcast_ref::<MessagesWindow>()
                .map(|_| v.vs().origin.y.max(0))
        })
        .map(|top| if top == 0 { extent.height() } else { top })
        .unwrap_or(extent.height() - ((extent.height() / 4).clamp(5, 9) - 2))
}

/// Окно сообщений: вывод cargo, найденное «поиском в файлах», события среды.
/// Enter или двойной щелчок по строке с местом — открыть файл на этой строке.
pub struct MessagesWindow {
    /// Окно со списком и полосой прокрутки.
    pub win: Window,
    /// Список строк (`ListBox`).
    pub list_id: ViewId,
    /// Строки с местом и видом — параллельно показанным в списке.
    pub entries: Vec<MsgEntry>,
    translations: Vec<(usize, [String; 2])>,
}

impl MessagesWindow {
    /// Пустое окно сообщений; выбор строки посылает `CM_MSG_GOTO`.
    pub fn new(bounds: Rect) -> Self {
        let mut win = Window::new(bounds, tr("Сообщения", "Messages"), 0);
        win.palette = tool_palette();
        win.group.vs.help_ctx = HC_MESSAGES;
        let vsb = win.standard_scroll_bar(true);
        let mut list = ListBox::new(win.interior(), 1, Some(vsb));
        list.vs.grow_mode = gf::GROW_HI_X | gf::GROW_HI_Y;
        list.vs.help_ctx = HC_MESSAGES;
        let list_id = win.add(list);
        win.add(Relay::new(list_id, CM_MSG_GOTO));
        MessagesWindow {
            win,
            list_id,
            entries: Vec::new(),
            translations: Vec::new(),
        }
    }

    /// Список строк окна.
    fn list_mut(&mut self) -> Option<&mut ListBox> {
        let id = self.list_id;
        self.win.group.find_mut::<ListBox>(id)
    }

    /// Очистить окно (перед новой сборкой или поиском).
    pub fn clear(&mut self) {
        self.entries.clear();
        self.translations.clear();
        if let Some(l) = self.list_mut() {
            l.set_items(Vec::new());
        }
    }

    /// Добавить строку (и показать её — список прокручивается вниз).
    pub fn push(&mut self, e: MsgEntry) {
        let shown = e.display_text();
        self.entries.push(e);
        let n = self.entries.len();
        if let Some(l) = self.list_mut() {
            let mut items = std::mem::take(&mut l.items);
            items.push(shown);
            let focused = l.focused;
            let follow = focused + 2 >= n || n == 1;
            l.items = items;
            if follow {
                l.focus_item(n - 1);
            }
        }
    }

    /// Добавить порцию готовых строк. Прокручивать вниз, пока список уже в хвосте.
    pub(crate) fn append_prepared(
        &mut self,
        entries: Vec<MsgEntry>,
        shown: Vec<String>,
    ) {
        debug_assert_eq!(entries.len(), shown.len());
        self.entries.extend(entries);
        if let Some(list) = self.list_mut() {
            let follow = list.focused + 1 >= list.items.len();
            list.items.extend(shown);
            if follow {
                list.focus_item(list.items.len().saturating_sub(1));
            }
        }
    }

    /// Добавить сведения: каждая строка `text` — отдельной записью.
    pub fn info(&mut self, text: &str) {
        for line in text.lines() {
            self.push(MsgEntry {
                text: line.to_string(),
                kind: MsgKind::Info,
                loc: None,
            });
        }
    }

    pub(crate) fn info_localized(&mut self, [ru, en]: [String; 2]) {
        let mut ru = ru.lines().peekable();
        let mut en = en.lines().peekable();
        while ru.peek().is_some() || en.peek().is_some() {
            let pair = [
                ru.next().unwrap_or_default().into(),
                en.next().unwrap_or_default().into(),
            ];
            let [ru, en]: &[String; 2] = &pair;
            let index = self.entries.len();
            self.push(MsgEntry {
                text: tr(ru, en).into(),
                kind: MsgKind::Info,
                loc: None,
            });
            self.translations.push((index, pair));
        }
    }

    fn relabel_messages(&mut self) {
        let list = self.win.group.find_mut::<ListBox>(self.list_id).unwrap();
        for (index, [ru, en]) in &self.translations {
            if let (Some(entry), Some(label)) =
                (self.entries.get_mut(*index), list.items.get_mut(*index))
            {
                entry.text = tr(ru, en).into();
                *label = entry.display_text();
            }
        }
    }

    /// Номер строки под курсором.
    pub fn focused(&self) -> usize {
        self.win
            .group
            .find::<ListBox>(self.list_id)
            .map(|l| l.focused)
            .unwrap_or(0)
    }

    /// Поставить курсор на строку.
    pub fn focus(&mut self, i: usize) {
        if let Some(l) = self.list_mut() {
            l.focus_item(i);
        }
    }

    /// Следующая (или предыдущая) строка с местом, начиная от курсора.
    pub fn next_location(&self, forward: bool) -> Option<usize> {
        let n = self.entries.len();
        if n == 0 {
            return None;
        }
        let cur = self.focused();
        let is_target = |e: &MsgEntry| {
            e.loc.is_some()
                && matches!(
                    e.kind,
                    MsgKind::Error | MsgKind::Warning | MsgKind::Found
                )
        };
        if forward {
            ((cur + 1)..n).chain(0..=cur).find(|&i| is_target(&self.entries[i]))
        } else {
            (0..cur)
                .rev()
                .chain((cur..n).rev())
                .find(|&i| is_target(&self.entries[i]))
        }
    }

    /// Число ошибок и предупреждений.
    pub fn counts(&self) -> (usize, usize) {
        let e = self
            .entries
            .iter()
            .filter(|m| m.kind == MsgKind::Error && m.loc.is_some())
            .count();
        let w = self
            .entries
            .iter()
            .filter(|m| m.kind == MsgKind::Warning && m.loc.is_some())
            .count();
        (e, w)
    }
}

impl View for MessagesWindow {
    tool_window_view!();

    fn handle_event(&mut self, ev: &mut Event, ctx: &mut Ctx) {
        enter_to_command(&self.win, self.list_id, ev, ctx, CM_MSG_GOTO);
        self.win.handle_window_event(ev, ctx);
    }
}

pub(crate) mod result_groups;

use result_groups::{Group as ResultGroup, Groups as ResultGroups};

/// Результаты поиска. Строка файла ведёт к его первому совпадению.
pub struct SearchResultsWindow {
    pub win: Window,
    pub list_id: ViewId,
    pub entries: Rc<[MsgEntry]>,
    labels: Vec<String>,
    groups: ResultGroups,
}

impl SearchResultsWindow {
    pub(crate) fn new(bounds: Rect) -> Self {
        let mut win =
            Window::new(bounds, tr("Результаты поиска", "Search Results"), 0);
        win.group.vs.help_ctx = HC_SEARCH_RESULTS;
        win.palette = tool_palette();
        let scroll = win.standard_scroll_bar(true);
        let mut list = ListBox::new(win.interior(), 1, Some(scroll));
        list.vs.help_ctx = HC_SEARCH_RESULTS;
        list.vs.grow_mode = gf::GROW_HI_X | gf::GROW_HI_Y;
        let list_id = win.add(list);
        win.add(Relay::new(list_id, CM_SEARCH_GOTO));
        Self {
            win,
            list_id,
            entries: Rc::default(),
            labels: Vec::new(),
            groups: ResultGroups::default(),
        }
    }

    pub(crate) fn set_results(
        &mut self,
        entries: Rc<[MsgEntry]>,
        shown: Vec<String>,
    ) {
        let mut groups = Vec::new();
        let mut first = None;
        let mut i = 0;
        while i < entries.len() {
            let Some((file, _, _)) = entries[i].loc.as_ref() else {
                i += 1;
                continue;
            };
            let row = i;
            first.get_or_insert(row);
            i += 1;
            while entries
                .get(i)
                .and_then(|e| e.loc.as_ref())
                .is_some_and(|(path, _, _)| path == file)
            {
                i += 1;
            }
            groups.push(ResultGroup {
                row,
                end: i,
                total: i - row - 1,
                failed: None,
            });
        }
        self.entries = entries;
        self.labels = shown;
        self.groups.reset(groups);
        self.render(first.unwrap_or(0));
    }

    pub(crate) fn relabel_results(
        &mut self,
        captions: Option<(String, String)>,
    ) {
        match (self.labels.as_mut_slice(), captions) {
            ([first, .., last], Some((heading, summary))) => {
                *first = heading;
                *last = summary;
            }
            ([status], _) => {
                *status = match status.as_str() {
                    "Поиск в файлах…" | "Searching files…" => {
                        tr("Поиск в файлах…", "Searching files…")
                    }
                    "Поиск остановлен." | "Search stopped." => {
                        tr("Поиск остановлен.", "Search stopped.")
                    }
                    "Фоновый поиск прерван."
                    | "Background search interrupted." => tr(
                        "Фоновый поиск прерван.",
                        "Background search interrupted.",
                    ),
                    "Запустите «Найти в файлах» из меню «Код»."
                    | "Choose Find in Files from the Code menu." => tr(
                        "Запустите «Найти в файлах» из меню «Код».",
                        "Choose Find in Files from the Code menu.",
                    ),
                    _ => return,
                }
                .into();
            }
            _ => return,
        }
        self.render(0);
    }

    fn render(&mut self, first: usize) {
        if let Some(list) = self.win.group.find_mut::<ListBox>(self.list_id) {
            self.groups.render(list, self.labels.len(), first, None, |row| {
                &self.labels[row]
            });
        }
    }

    pub(crate) fn can_open_source(&self) -> bool {
        self.win
            .group
            .current_view()
            .is_some_and(|view| view.vs().id == self.list_id)
            && self.selected().is_some()
    }

    pub(crate) fn selected(&self) -> Option<&(String, usize, usize)> {
        let list = self.win.group.find::<ListBox>(self.list_id)?;
        self.entries.get(self.groups.row(list.focused)?)?.loc.as_ref()
    }
}

impl View for SearchResultsWindow {
    tool_window_view!();

    fn handle_event(&mut self, ev: &mut Event, ctx: &mut Ctx) {
        if let Event::KeyDown(key) = ev {
            if let Some(list) = self
                .win
                .group
                .find::<ListBox>(self.list_id)
                .filter(|list| list.vs.is_focused())
            {
                if self.groups.toggle(list.focused, *key) {
                    self.render(0);
                    ev.clear();
                    return;
                }
            }
        }
        enter_to_command(&self.win, self.list_id, ev, ctx, CM_SEARCH_GOTO);
        self.win.handle_window_event(ev, ctx);
    }
}

mod build;
pub(crate) use build::BuildProgress;
pub use build::BuildWindow;

/// Пометки TODO и FIX в файлах проекта.
pub struct NotesWindow {
    pub win: Window,
    pub list_id: ViewId,
    locations: Vec<(PathBuf, usize, usize)>,
}

impl NotesWindow {
    pub(crate) fn new(bounds: Rect) -> Self {
        let mut win = Window::new(bounds, tr("TODO и FIX", "TODO and FIX"), 0);
        win.palette = tool_palette();
        let scroll = win.standard_scroll_bar(true);
        let mut list = ListBox::new(win.interior(), 1, Some(scroll));
        list.vs.grow_mode = gf::GROW_HI_X | gf::GROW_HI_Y;
        list.set_items(vec![tr("Поиск пометок…", "Finding markers…").into()]);
        let list_id = win.add(list);
        win.add(Relay::new(list_id, CM_PROJECT_NOTE_GOTO));
        Self { win, list_id, locations: Vec::new() }
    }

    pub(crate) fn set_results(
        &mut self,
        labels: Vec<String>,
        locations: Vec<(PathBuf, usize, usize)>,
    ) {
        if locations.is_empty() {
            self.set_status(tr(
                "Пометки TODO и FIX не найдены",
                "No TODO or FIX markers found",
            ));
            return;
        }
        let Some(list) = self.win.group.find_mut::<ListBox>(self.list_id)
        else {
            return;
        };
        let row = list.focused;
        let top = list.top_item;
        let focused = self
            .locations
            .get(row)
            .and_then(|location| {
                locations.iter().position(|candidate| candidate == location)
            })
            .unwrap_or(row);
        self.locations = locations;
        list.set_items(labels);
        list.top_item = top
            .min(list.range().saturating_sub(list.vs.size.y.max(1) as usize));
        list.focus_item(focused);
    }

    pub(crate) fn set_status(&mut self, message: &str) {
        self.locations.clear();
        if let Some(list) = self.win.group.find_mut::<ListBox>(self.list_id) {
            list.set_items(vec![message.into()]);
        }
    }

    pub(crate) fn selected(&self) -> Option<&(PathBuf, usize, usize)> {
        let list = self.win.group.find::<ListBox>(self.list_id)?;
        self.locations.get(list.focused)
    }
}

impl View for NotesWindow {
    tool_window_view!();

    fn handle_event(&mut self, ev: &mut Event, ctx: &mut Ctx) {
        enter_to_command(
            &self.win,
            self.list_id,
            ev,
            ctx,
            CM_PROJECT_NOTE_GOTO,
        );
        self.win.handle_window_event(ev, ctx);
    }
}

/// Результаты последнего прогона тестов.
pub struct TestResultsWindow {
    pub win: Window,
    pub list_id: ViewId,
    pub rows: Vec<crate::testresults::TestResultRow>,
    filter: ViewId,
    only_failed: bool,
    groups: ResultGroups,
    failures: std::collections::BTreeSet<usize>,
}

impl TestResultsWindow {
    pub(crate) fn new(bounds: Rect) -> Self {
        let mut win = Window::new(bounds, tr("Тесты", "Tests"), 0);
        win.group.vs.help_ctx = HC_TEST_RESULTS;
        win.palette = tool_palette();
        let scroll = win.standard_scroll_bar(true);
        let mut interior = win.interior();
        interior.a.y += 1;
        interior.b.y -= 2;
        let mut list = ListBox::new(interior, 1, Some(scroll));
        list.vs.help_ctx = HC_TEST_RESULTS;
        list.vs.grow_mode = gf::GROW_HI_X | gf::GROW_HI_Y;
        let list_id = win.add(list);
        let filter = win.add(CheckBoxes::check_boxes(
            Rect::new(1, 1, interior.b.x.min(25), 2),
            &[tr("Только упа~в~шие", "Only ~f~ailed")],
        ));
        win.add(Relay::new(list_id, CM_TEST_GOTO));
        let y = interior.b.y;
        let mut retry = Button::new(
            Rect::new(1, y + 1, (interior.b.x - 1).clamp(2, 24), y + 2),
            tr("Повторить упавшие", "Rerun failed"),
            CM_TEST_FAILED,
            bf::COMPACT,
        );
        retry.vs.grow_mode = gf::GROW_LO_Y | gf::GROW_HI_Y;
        win.add(retry);
        win.select(list_id);
        Self {
            win,
            list_id,
            rows: Vec::new(),
            filter,
            only_failed: false,
            groups: ResultGroups::default(),
            failures: Default::default(),
        }
    }

    pub(crate) fn set_results(&mut self, report: crate::testresults::Report) {
        self.rows = report.rows;
        self.failures = report.failures;
        self.groups.reset(report.groups);
        let first =
            self.rows.iter().position(|row| row.1.is_some()).unwrap_or(0);
        self.render(first);
    }

    pub(crate) fn relabel_rows(
        &mut self,
        rows: Vec<crate::testresults::TestResultRow>,
    ) {
        if rows.len() == self.rows.len() {
            self.rows = rows;
            self.render(0);
        }
    }

    fn render(&mut self, first: usize) {
        if let Some(list) = self.win.group.find_mut::<ListBox>(self.list_id) {
            self.groups.render(
                list,
                self.rows.len(),
                first,
                self.only_failed.then_some(&self.failures),
                |row| &self.rows[row].0,
            );
        }
    }

    pub(crate) fn can_open_source(&self) -> bool {
        self.win
            .group
            .current_view()
            .is_some_and(|view| view.vs().id == self.list_id)
            && self.selected().is_some()
    }

    pub(crate) fn selected(&self) -> Option<&(String, usize, usize)> {
        let list = self.win.group.find::<ListBox>(self.list_id)?;
        self.rows.get(self.groups.row(list.focused)?)?.1.as_ref()
    }
}

impl View for TestResultsWindow {
    tool_window_view!();

    fn handle_event(&mut self, ev: &mut Event, ctx: &mut Ctx) {
        if let Event::KeyDown(key) = ev {
            if let Some(list) = self
                .win
                .group
                .find::<ListBox>(self.list_id)
                .filter(|list| list.vs.is_focused())
            {
                if self.groups.toggle(list.focused, *key) {
                    self.render(0);
                    ev.clear();
                    return;
                }
            }
        }
        enter_to_command(&self.win, self.list_id, ev, ctx, CM_TEST_GOTO);
        self.win.handle_window_event(ev, ctx);
        if let Some(filter) = self.win.group.find::<CheckBoxes>(self.filter) {
            let enabled = filter.value != 0;
            if self.only_failed != enabled {
                self.only_failed = enabled;
                self.render(0);
            }
        }
    }
}

/// Два представления отладки с независимым выделением и прокруткой.
pub struct DebugWindow {
    pub win: Window,
    pub list_id: ViewId,
    pub locals_id: ViewId,
    status_id: ViewId,
    tabs_id: ViewId,
    stack_scroll: ViewId,
    locals_scroll: ViewId,
    show_locals: bool,
    frames: usize,
    selected: Option<i64>,
}

impl DebugWindow {
    pub(crate) fn new(bounds: Rect) -> Self {
        let mut win = Window::new(bounds, tr("Отладка", "Debug"), 0);
        win.group.vs.help_ctx = HC_DEBUG_WINDOW;
        win.palette = tool_palette();
        let mut header = |y| {
            let mut view =
                StaticText::new(Rect::new(1, y, win.interior().b.x, y + 1), "");
            view.vs.grow_mode = gf::GROW_HI_X;
            win.add(view)
        };
        let status_id = header(1);
        let tabs_id = header(2);
        let mut area = win.interior();
        area.a.y = 3;
        let mut pane = || {
            let scroll = win.standard_scroll_bar(true);
            let mut list = ListBox::new(area, 1, Some(scroll));
            list.vs.help_ctx = HC_DEBUG_WINDOW;
            list.vs.grow_mode = gf::GROW_HI_X | gf::GROW_HI_Y;
            (win.add(list), scroll)
        };
        let (list_id, stack_scroll) = pane();
        let (locals_id, locals_scroll) = pane();
        win.add(Relay::new(list_id, CM_DEBUG_FRAME));
        let mut result = Self {
            win,
            list_id,
            locals_id,
            status_id,
            tabs_id,
            stack_scroll,
            locals_scroll,
            show_locals: false,
            frames: 0,
            selected: None,
        };
        result.show_pane(false);
        result
    }

    pub fn status(&self) -> &str {
        self.win
            .group
            .find::<StaticText>(self.status_id)
            .map_or("", |view| view.text.as_str())
    }

    fn set_header(&mut self, id: ViewId, text: &str) {
        if let Some(view) = self.win.group.find_mut::<StaticText>(id) {
            view.text = crate::dap::safe_text(text);
        }
    }

    fn show_pane(&mut self, locals: bool) {
        self.show_locals = locals;
        self.set_header(
            self.tabs_id,
            if locals {
                tr("Стек  [Переменные]  Tab", "Stack  [Variables]  Tab")
            } else {
                tr("[Стек]  Переменные  Tab", "[Stack]  Variables  Tab")
            },
        );
        for (id, show) in [
            (self.list_id, !locals),
            (self.stack_scroll, !locals),
            (self.locals_id, locals),
            (self.locals_scroll, locals),
        ] {
            if let Some(view) = self.win.group.view_mut(id) {
                view.set_state(sf::VISIBLE, show);
            }
        }
        self.win.select(if locals { self.locals_id } else { self.list_id });
    }

    pub(crate) fn update(
        &mut self,
        status: &str,
        session: Option<&crate::dap::Session>,
    ) {
        self.set_header(
            self.status_id,
            if status.is_empty() {
                tr("Shift+F5 — начать отладку", "Shift+F5 — start debugging")
            } else {
                status
            },
        );
        let stopped = session.filter(|s| s.state == crate::dap::State::Stopped);
        let frames = stopped.map_or(&[][..], |s| s.frames.as_slice());
        self.frames = frames.len();
        let selection = stopped.map_or(0, |s| s.selected);
        let selected = frames.get(selection).map(|frame| frame.id);
        let frame_changed = self.selected != selected;
        self.selected = selected;

        let mut stack: Vec<_> = frames
            .iter()
            .enumerate()
            .map(|(index, frame)| {
                let name = crate::dap::safe_text(&frame.name);
                let current = if index == selection { ">" } else { " " };
                let location = frame
                    .location
                    .as_ref()
                    .map(|(file, line, _)| {
                        let name = file
                            .file_name()
                            .unwrap_or(file.as_os_str())
                            .to_string_lossy();
                        format!(" · {}:{line}", crate::dap::safe_text(&name))
                    })
                    .unwrap_or_default();
                format!("{current} {name}{location}")
            })
            .collect();
        if stack.is_empty() {
            stack.push(
                if stopped.is_some() {
                    tr("Ожидание стека…", "Waiting for stack…")
                } else {
                    tr(
                        "Стек доступен после остановки.",
                        "Stack is available when paused.",
                    )
                }
                .into(),
            );
        }

        let mut locals = Vec::new();
        if let Some(session) = stopped {
            for (scope, vars) in &session.locals {
                locals.push(format!("  {}", crate::dap::safe_text(scope)));
                locals.extend(vars.iter().map(|var| format!("    {var}")));
            }
        }
        if locals.is_empty() {
            locals.push(
                if stopped.is_some() {
                    tr(
                        "Нет доступных локальных переменных.",
                        "No local variables available.",
                    )
                } else {
                    tr(
                        "Переменные доступны после остановки.",
                        "Variables are available when paused.",
                    )
                }
                .into(),
            );
        }

        if let Some(list) = self.win.group.find_mut::<ListBox>(self.list_id) {
            if list.items != stack {
                let top = list.top_item;
                list.set_items(stack);
                list.top_item = top;
                list.focus_item(selection);
            }
        }
        if let Some(list) = self.win.group.find_mut::<ListBox>(self.locals_id) {
            if list.items != locals || frame_changed {
                let (focus, top) = if frame_changed {
                    (0, 0)
                } else {
                    (list.focused, list.top_item)
                };
                list.set_items(locals);
                list.top_item = top;
                list.focus_item(focus);
            }
        }
    }

    pub(crate) fn selected_frame(&self) -> Option<usize> {
        if self.show_locals {
            return None;
        }
        let index = self.win.group.find::<ListBox>(self.list_id)?.focused;
        (index < self.frames).then_some(index)
    }
}

impl View for DebugWindow {
    tool_window_view!();

    fn handle_event(&mut self, ev: &mut Event, ctx: &mut Ctx) {
        if self.vs().is_focused()
            && matches!(ev, Event::KeyDown(k) if k.is(kb::key(Key::Tab)) || k.is(KeyEvent::new(Key::Tab, Mods::SHIFT)))
        {
            self.show_pane(!self.show_locals);
            ev.clear();
            return;
        }
        if !self.show_locals {
            enter_to_command(&self.win, self.list_id, ev, ctx, CM_DEBUG_FRAME);
        }
        self.win.handle_window_event(ev, ctx);
    }
}

// ======================================================================
// Ошибки и предупреждения
// ======================================================================

/// Замечание компилятора или сервера LSP с местом в файле.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    /// Ошибка или предупреждение.
    pub kind: MsgKind,
    /// Полный путь к файлу.
    pub path: PathBuf,
    /// Путь для показа (относительно проекта).
    pub shown: String,
    /// Строка и столбец (с 1).
    pub line: usize,
    /// Столбец (с 1).
    pub col: usize,
    /// Текст замечания.
    pub text: String,
    /// Откуда: «cargo» или «LSP».
    pub source: &'static str,
}

/// Флажки фильтра окна ошибок.
const PF_ERRORS: u32 = 1;
const PF_WARNINGS: u32 = 2;

/// Окно «Ошибки и предупреждения»: только замечания с местом — из
/// последней сборки и от сервера LSP (для файла, о котором сервер уже
/// прислал диагностику, она свежее сборки и заменяет её). Сначала
/// ошибки, потом предупреждения; флажки сверху — что показывать.
/// Enter или двойной щелчок — открыть файл на месте замечания.
pub struct ProblemsWindow {
    /// Окно с флажками фильтра и списком.
    pub win: Window,
    /// Список замечаний (`ListBox`).
    pub list_id: ViewId,
    filter_id: ViewId,
    filter: u32,
    /// Все замечания (как передала среда).
    pub all: Vec<Problem>,
    /// Показанные строки — номера в `all`.
    shown: Vec<usize>,
}

impl ProblemsWindow {
    /// Пустое окно: фильтр «ошибки и предупреждения», список в фокусе.
    pub fn new(bounds: Rect) -> Self {
        let mut win =
            Window::new(bounds, tr("Ошибки и предупреждения", "Problems"), 0);
        win.palette = tool_palette();
        win.group.vs.help_ctx = HC_PROBLEMS;
        let r = win.interior();
        // Список вставляется первым — он и получает фокус; Tab — к флажкам.
        let vsb = win.standard_scroll_bar(true);
        let mut list = ListBox::new(
            Rect::new(r.a.x, r.a.y + 1, r.b.x, r.b.y),
            1,
            Some(vsb),
        );
        list.vs.grow_mode = gf::GROW_HI_X | gf::GROW_HI_Y;
        list.vs.help_ctx = HC_PROBLEMS;
        let list_id = win.add(list);
        win.add(Relay::new(list_id, CM_PROB_GOTO));
        let mut cb = CheckBoxes::check_boxes(
            Rect::new(r.a.x, r.a.y, r.b.x.min(r.a.x + 44), r.a.y + 1),
            &[tr("~О~шибки", "~E~rrors"), tr("~П~редупреждения", "~W~arnings")],
        );
        cb.value = PF_ERRORS | PF_WARNINGS;
        cb.vs.help_ctx = HC_PROBLEMS;
        let filter_id = win.add(cb);
        let mut w = ProblemsWindow {
            win,
            list_id,
            filter_id,
            filter: PF_ERRORS | PF_WARNINGS,
            all: Vec::new(),
            shown: Vec::new(),
        };
        w.refill();
        w
    }

    /// Задать замечания (если они изменились).
    pub fn set_problems(&mut self, mut v: Vec<Problem>) {
        v.sort_by(|a, b| {
            let rank = |k: MsgKind| if k == MsgKind::Error { 0 } else { 1 };
            (rank(a.kind), &a.shown, a.line, a.col).cmp(&(
                rank(b.kind),
                &b.shown,
                b.line,
                b.col,
            ))
        });
        if v != self.all {
            self.all = v;
            self.refill();
        }
    }

    /// Число ошибок и предупреждений (всех, без учёта фильтра).
    pub fn counts(&self) -> (usize, usize) {
        let e = self.all.iter().filter(|p| p.kind == MsgKind::Error).count();
        (e, self.all.len() - e)
    }

    /// Показанные строки списка.
    pub fn lines(&self) -> Vec<String> {
        self.win
            .group
            .find::<ListBox>(self.list_id)
            .map(|l| l.items.clone())
            .unwrap_or_default()
    }

    /// Замечание под курсором списка.
    pub fn current(&self) -> Option<&Problem> {
        let i = self.win.group.find::<ListBox>(self.list_id)?.focused;
        self.all.get(*self.shown.get(i)?)
    }

    /// Задать фильтр (флажки «Ошибки», «Предупреждения» — биты 0 и 1).
    pub fn set_filter(&mut self, f: u32) {
        if let Some(c) = self.win.group.find_mut::<CheckBoxes>(self.filter_id) {
            c.value = f;
        }
        self.filter = f;
        self.refill();
    }

    /// Пересобрать список по фильтру (курсор остаётся на той же строке, если она есть).
    fn refill(&mut self) {
        let keep = self.current().cloned();
        let want = |k: MsgKind| match k {
            MsgKind::Error => self.filter & PF_ERRORS != 0,
            _ => self.filter & PF_WARNINGS != 0,
        };
        self.shown =
            (0..self.all.len()).filter(|&i| want(self.all[i].kind)).collect();
        let items: Vec<String> = if self.all.is_empty() {
            vec![tr("  Ошибок и предупреждений нет", "  No errors or warnings")
                .to_string()]
        } else {
            self.shown
                .iter()
                .map(|&i| {
                    let p = &self.all[i];
                    let icon =
                        if p.kind == MsgKind::Error { '■' } else { '▲' };
                    format!(
                        "{} {}:{}:{}  {}  [{}]",
                        icon, p.shown, p.line, p.col, p.text, p.source
                    )
                })
                .collect()
        };
        let pos = keep
            .and_then(|k| self.shown.iter().position(|&i| self.all[i] == k))
            .unwrap_or(0);
        let (e, w) = self.counts();
        self.win.title = crate::ui_format!(
            "Ошибки и предупреждения: ■ {}  ▲ {}",
            "Problems: ■ {}  ▲ {}",
            e,
            w
        );
        if let Some(l) = self.win.group.find_mut::<ListBox>(self.list_id) {
            l.set_items(items);
            l.focus_item(pos);
        }
    }
}

impl View for ProblemsWindow {
    tool_window_view!();

    fn handle_event(&mut self, ev: &mut Event, ctx: &mut Ctx) {
        enter_to_command(&self.win, self.list_id, ev, ctx, CM_PROB_GOTO);
        self.win.handle_window_event(ev, ctx);
        let f = self
            .win
            .group
            .find::<CheckBoxes>(self.filter_id)
            .map(|c| c.value)
            .unwrap_or(self.filter);
        if f != self.filter {
            self.filter = f;
            self.refill();
        }
    }
}

/// Update localized captions in place without replacing window or list views.
pub(crate) fn relabel(view: &mut dyn View, no_project: bool) {
    if let Some(w) = view.as_any_mut().downcast_mut::<ProjectWindow>() {
        w.win.title = tr("Проект", "Project").into();
        if no_project {
            w.set_project(None);
        }
    } else if let Some(w) = view.as_any_mut().downcast_mut::<MessagesWindow>() {
        w.win.title = tr("Сообщения", "Messages").into();
        w.relabel_messages();
    } else if let Some(w) =
        view.as_any_mut().downcast_mut::<SearchResultsWindow>()
    {
        w.win.title = tr("Результаты поиска", "Search Results").into();
    } else if let Some(w) = view.as_any_mut().downcast_mut::<NotesWindow>() {
        w.win.title = tr("TODO и FIX", "TODO and FIX").into();
        if w.locations.is_empty() {
            if let Some(list) = w.win.group.find_mut::<ListBox>(w.list_id) {
                if let Some(text) = list.items.first_mut() {
                    *text = match text.as_str() {
                        "Поиск пометок…" | "Finding markers…" => {
                            tr("Поиск пометок…", "Finding markers…")
                        }
                        "Пометки TODO и FIX не найдены"
                        | "No TODO or FIX markers found" => tr(
                            "Пометки TODO и FIX не найдены",
                            "No TODO or FIX markers found",
                        ),
                        _ => return,
                    }
                    .into();
                }
            }
        }
    } else if let Some(w) =
        view.as_any_mut().downcast_mut::<TestResultsWindow>()
    {
        w.win.title = tr("Тесты", "Tests").into();
        if let Some(filter) = w.win.group.find_mut::<CheckBoxes>(w.filter) {
            filter.strings[0] = tr("Только упа~в~шие", "Only ~f~ailed").into();
        }
        for child in &mut w.win.group.children {
            if let Some(button) = child.as_any_mut().downcast_mut::<Button>() {
                if button.command == CM_TEST_FAILED {
                    button.title =
                        tr("Повторить упавшие", "Rerun failed").into();
                }
            }
        }
    } else if let Some(w) = view.as_any_mut().downcast_mut::<ProblemsWindow>() {
        let (errors, warnings) = w.counts();
        w.win.title = crate::ui_format!(
            "Ошибки и предупреждения: ■ {errors}  ▲ {warnings}",
            "Problems: ■ {errors}  ▲ {warnings}"
        );
        if let Some(filter) = w.win.group.find_mut::<CheckBoxes>(w.filter_id) {
            filter.strings[0] = tr("~О~шибки", "~E~rrors").into();
            filter.strings[1] = tr("~П~редупреждения", "~W~arnings").into();
        }
        if w.shown.is_empty() {
            if let Some(list) = w.win.group.find_mut::<ListBox>(w.list_id) {
                list.items[0] = tr(
                    "  Ошибок и предупреждений нет",
                    "  No errors or warnings",
                )
                .into();
            }
        }
    } else if let Some(w) = view.as_any_mut().downcast_mut::<DebugWindow>() {
        w.win.title = tr("Отладка", "Debug").into();
        w.set_header(
            w.tabs_id,
            if w.show_locals {
                tr("Стек  [Переменные]  Tab", "Stack  [Variables]  Tab")
            } else {
                tr("[Стек]  Переменные  Tab", "[Stack]  Variables  Tab")
            },
        );
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod clock_tests;
