//! Окно статуса Git и диалоги выбора файла, каталога и ветки.

use crate::i18n::tr;
use crate::cmds::*;
use crate::git::{Change, Hunk, RepoState, Snapshot};
use crate::toolwins::Relay;
use std::path::PathBuf;
use tvision::layout::{item, HBox, VBox};
use tvision::*;

/// Какие записи `git status` показывать в списке.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StatusFilter {
    /// Все изменения.
    #[default]
    All,
    /// Только конфликты.
    Conflicts,
    /// Новые неотслеживаемые файлы.
    Untracked,
    /// Файлы с изменениями в индексе.
    Staged,
    /// Файлы с изменениями на диске (не в индексе).
    Worktree,
}

impl StatusFilter {
    /// Подпись фильтра на кнопке и в заголовке панели.
    fn title(self) -> &'static str {
        match self {
            Self::All => tr("все", "all"),
            Self::Conflicts => tr("конфликты", "conflicts"),
            Self::Untracked => tr("новые", "untracked"),
            Self::Staged => tr("в индексе", "staged"),
            Self::Worktree => tr("на диске", "working tree"),
        }
    }

    /// Следующий фильтр по кругу (кнопка «Фильтр»).
    fn next(self) -> Self {
        match self {
            Self::All => Self::Conflicts,
            Self::Conflicts => Self::Untracked,
            Self::Untracked => Self::Staged,
            Self::Staged => Self::Worktree,
            Self::Worktree => Self::All,
        }
    }
}

/// Показывать ли изменение `change` при фильтре `filter`.
pub fn filter_matches(filter: StatusFilter, change: &Change) -> bool {
    match filter {
        StatusFilter::All => true,
        StatusFilter::Conflicts => change.unmerged,
        StatusFilter::Untracked => change.index == '?',
        StatusFilter::Staged => change.index != '.' && change.index != '?',
        StatusFilter::Worktree => change.worktree != '.' || change.index == '?',
    }
}

/// Панель Git: окно со списком изменений, кнопками и фильтром.
pub struct Panel {
    /// Окно панели.
    pub window: ViewId,
    /// Список изменений.
    pub list: ViewId,
    /// Последний снимок репозитория (`None` — ещё читается или ошибка).
    pub snapshot: Option<Snapshot>,
    /// Текущий фильтр списка.
    filter: StatusFilter,
    /// Кнопка фильтра (её подпись меняется).
    filter_btn: ViewId,
    /// Индексы в `snapshot.changes`, соответствующие строкам списка.
    visible: Vec<usize>,
}

impl Panel {
    /// Открыть панель Git над окном сообщений: список изменений, кнопки
    /// действий и фильтра; до первого снимка в списке «Загрузка…».
    pub fn open(app: &mut Program) -> Self {
        let extent = app.desktop().group.vs.extent();
        let bottom = crate::toolwins::stack_above_messages(app);
        let mut window = Window::new(Rect::new(1, 0, extent.width() - 1, bottom), "Git", 0);
        window.group.vs.grow_mode = gf::GROW_HI_X | gf::GROW_HI_Y;

        let scroll1 = window.add(ScrollBar::new(Rect::new(0, 0, 1, 10)));

        let mut list = ListBox::new(Rect::default(), 1, Some(scroll1));
        list.set_items(vec![tr("Загрузка…", "Loading…").into()]);
        let list_view = window.add(list);

        let line = window.add(Line::new(Rect::default()).to_frame());

        window.add(Relay::new(list_view, CM_GIT_DIFF));

        let refresh = button(&mut window, panel_button_title(CM_GIT_REFRESH).unwrap(), CM_GIT_REFRESH);
        let filter_btn = button(&mut window, panel_button_title(CM_GIT_FILTER).unwrap(), CM_GIT_FILTER);
        let diff = button(&mut window, panel_button_title(CM_GIT_DIFF).unwrap(), CM_GIT_DIFF);
        let staged = button(&mut window, panel_button_title(CM_GIT_DIFF_STAGED).unwrap(), CM_GIT_DIFF_STAGED);
        let open = button(&mut window, panel_button_title(CM_GIT_OPEN).unwrap(), CM_GIT_OPEN);
        let discard = button(&mut window, panel_button_title(CM_GIT_DISCARD).unwrap(), CM_GIT_DISCARD);
        let add = button(&mut window, panel_button_title(CM_GIT_STAGE).unwrap(), CM_GIT_STAGE);
        let remove = button(&mut window, panel_button_title(CM_GIT_UNSTAGE).unwrap(), CM_GIT_UNSTAGE);
        let hunks = button(&mut window, panel_button_title(CM_GIT_HUNKS).unwrap(), CM_GIT_HUNKS);
        let hunks_staged = button(&mut window, panel_button_title(CM_GIT_HUNKS_STAGED).unwrap(), CM_GIT_HUNKS_STAGED);
        let commit = button(&mut window, panel_button_title(CM_GIT_COMMIT).unwrap(), CM_GIT_COMMIT);
        let branch = button(&mut window, panel_button_title(CM_GIT_BRANCH).unwrap(), CM_GIT_BRANCH);
        let merge = button(&mut window, panel_button_title(CM_GIT_MERGE_UPSTREAM).unwrap(), CM_GIT_MERGE_UPSTREAM);
        let rebase = button(&mut window, panel_button_title(CM_GIT_REBASE_UPSTREAM).unwrap(), CM_GIT_REBASE_UPSTREAM);
        let cont = button(&mut window, panel_button_title(CM_GIT_CONTINUE).unwrap(), CM_GIT_CONTINUE);
        let abort = button(&mut window, panel_button_title(CM_GIT_ABORT).unwrap(), CM_GIT_ABORT);
        window.set_layout(
            VBox::new()
                .add(HBox::new().add(item(list_view).expand().stretch(1)).add(scroll1))
                .space(1)
                .add(line)
                .add(HBox::new().spacing(1).add(refresh).add(filter_btn).add(diff).add(staged).add(open).add(discard))
                .add(HBox::new().spacing(1).add(add).add(remove).add(hunks).add(hunks_staged).add(commit).add(branch))
                .add(HBox::new().spacing(1).add(merge).add(rebase).add(cont).add(abort)),
        );
        window.select(list_view);
        let window = crate::dialogs::insert(app, window);
        Self { window, list: list_view, snapshot: None, filter: StatusFilter::default(), filter_btn, visible: Vec::new() }
    }

    pub(crate) fn relabel(&mut self, app: &mut Program) {
        if let Some(window) = app.find_mut::<Window>(self.window) {
            for child in &mut window.group.children {
                if let Some(button) = child.as_any_mut().downcast_mut::<Button>() {
                    if let Some(title) = panel_button_title(button.command) {
                        button.title = title.into();
                    }
                }
            }
        }
        let top = app.find::<ListBox>(self.list).map_or(0, |list| list.top_item);
        if let Some(snapshot) = self.snapshot.take() {
            self.set(app, snapshot);
            if let Some(list) = app.find_mut::<ListBox>(self.list) {
                list.top_item = top;
                list.focus_item(list.focused);
            }
        } else {
            self.sync_filter_button(app);
            if let Some(list) = app.find_mut::<ListBox>(self.list) {
                if let Some(text) = list.items.first_mut() {
                    if matches!(text.as_str(), "Загрузка…" | "Loading…") {
                        *text = tr("Загрузка…", "Loading…").into();
                    } else {
                        self.error(app);
                    }
                }
            }
        }
    }

    /// Переключить фильтр и перестроить список по последнему снимку.
    pub fn cycle_filter(&mut self, app: &mut Program) {
        self.filter = self.filter.next();
        self.sync_filter_button(app);
        if let Some(snapshot) = self.snapshot.take() {
            self.set(app, snapshot);
        }
    }

    /// Обновить подпись кнопки фильтра.
    fn sync_filter_button(&self, app: &mut Program) {
        let title = crate::ui_format!("Фильтр: {}", "Filter: {}", self.filter.title());
        if let Some(button) = app.find_mut::<Button>(self.filter_btn) {
            button.title = title;
        }
    }

    /// Изменение под курсором списка (с учётом фильтра).
    pub fn selected(&self, app: &Program) -> Option<&Change> {
        let focused = app.find::<ListBox>(self.list)?.focused;
        let snapshot = self.snapshot.as_ref()?;
        let index = self.visible.get(focused)?;
        snapshot.changes.get(*index)
    }

    /// Сохраняем выбор по пути: после подготовки файла порядок записей
    /// статуса меняется и номер строки может указывать на другой файл.
    pub fn set(&mut self, app: &mut Program, snapshot: Snapshot) {
        let keep: Option<PathBuf> = self.selected(app).map(|entry| entry.path.clone());
        self.visible =
            snapshot.changes.iter().enumerate().filter_map(|(index, change)| filter_matches(self.filter, change).then_some(index)).collect();
        let mut rows = self.visible.iter().map(|&index| format_change_row(&snapshot.changes[index])).collect::<Vec<_>>();
        if rows.is_empty() {
            let hint = if snapshot.changes.is_empty() { tr("Нет изменений", "No changes") } else { tr("Нет файлов под этот фильтр", "No files match the filter") };
            rows.push(hint.into());
            self.visible.clear();
        }
        if let Some(list) = app.find_mut::<ListBox>(self.list) {
            let old = list.focused;
            let cursor = keep
                .and_then(|path| self.visible.iter().position(|&index| snapshot.changes[index].path == path))
                .unwrap_or(old.min(rows.len().saturating_sub(1)));
            list.set_items(rows);
            list.focus_item(cursor);
        }
        self.snapshot = Some(snapshot);
        self.ready_title(app);
        self.sync_filter_button(app);
    }

    /// Заголовок панели по снимку: ветка и upstream, незавершённая операция,
    /// число конфликтов, файлов в индексе и действующий фильтр.
    pub fn ready_title(&self, app: &mut Program) {
        if let Some(snapshot) = &self.snapshot {
            let upstream = if snapshot.upstream.is_empty() { String::new() } else { format!(" → {}", snapshot.upstream) };
            let op = if snapshot.repo_state != RepoState::Normal { format!("  •  {}", snapshot.repo_state.label()) } else { String::new() };
            let conflicts = snapshot.changes.iter().filter(|c| c.unmerged).count();
            let conflict = if conflicts > 0 { crate::ui_format!("  •  конфликтов {conflicts}", "  •  {conflicts} conflicts") } else { String::new() };
            let pending = snapshot.changes.iter().filter(|entry| !matches!(entry.index, '.' | '?') && !entry.unmerged).count();
            let filter = if self.filter == StatusFilter::All {
                String::new()
            } else {
                crate::ui_format!("  •  показано {} ({})", "  •  showing {} ({})", self.visible.len(), self.filter.title())
            };
            self.title(
                app,
                crate::ui_format!(
                    "Git — {}{}{}{}  •  файлов {}  •  в индексе {}{}", "Git — {}{}{}{}  •  {} files  •  {} staged{}",
                    snapshot.branch,
                    upstream,
                    op,
                    conflict,
                    snapshot.changes.len(),
                    pending,
                    filter
                ),
            );
        } else {
            self.title(app, tr("Git — нет данных", "Git — no data").into());
        }
    }

    /// Показать, что статус прочитать не удалось (текст ошибки — в сообщениях).
    pub fn error(&self, app: &mut Program) {
        if self.snapshot.is_none() {
            if let Some(list) = app.find_mut::<ListBox>(self.list) {
                list.set_items(vec![tr("Не удалось прочитать статус. Подробности — в сообщениях.", "Couldn't read status. See Messages for details.").into()]);
            }
        }
        self.title(app, tr("Git — ошибка, см. сообщения", "Git — error, see Messages").into());
    }

    /// Задать заголовок окна панели.
    pub fn title(&self, app: &mut Program, title: String) {
        if let Some(window) = app.find_mut::<Window>(self.window) {
            window.title = title;
        }
    }
}

fn panel_button_title(command: u16) -> Option<&'static str> {
    Some(match command {
        CM_GIT_REFRESH => tr("~О~бновить", "~R~efresh"),
        CM_GIT_FILTER => tr("Фильтр: все", "Filter: all"),
        CM_GIT_DIFF => tr("~И~зменения", "~C~hanges"),
        CM_GIT_DIFF_STAGED => tr("Изменения и~н~декса", "~I~ndex diff"),
        CM_GIT_OPEN => tr("Отк~р~ыть", "~O~pen"),
        CM_GIT_DISCARD => tr("Верн~у~ть", "~D~iscard"),
        CM_GIT_STAGE => tr("~+~ В индекс", "~+~ Stage"),
        CM_GIT_UNSTAGE => tr("~-~ Из индекса", "~-~ Unstage"),
        CM_GIT_HUNKS => tr("~Б~локи +", "~H~unks +"),
        CM_GIT_HUNKS_STAGED => tr("Б~л~оки -", "H~u~nks -"),
        CM_GIT_COMMIT => tr("~К~оммит...", "Co~m~mit..."),
        CM_GIT_BRANCH => tr("~В~етка...", "~B~ranch..."),
        CM_GIT_MERGE_UPSTREAM => tr("~С~лить", "Mer~g~e"),
        CM_GIT_REBASE_UPSTREAM => "R~e~base",
        CM_GIT_CONTINUE => tr("~П~родолжить", "Co~n~tinue"),
        CM_GIT_ABORT => tr("О~т~менить", "~A~bort"),
        _ => return None,
    })
}

/// Две колонки porcelain, как в `git status -sb` (для `??` — отдельная запись).
pub fn change_code(change: &Change) -> String {
    if change.index == '?' {
        "??".into()
    } else {
        let index = if change.index == '.' { ' ' } else { change.index };
        let worktree = if change.worktree == '.' { ' ' } else { change.worktree };
        format!("{index}{worktree}")
    }
}

/// Строка списка: код состояния, подпись и путь (перевод строки в имени — «↵»).
fn format_change_row(change: &Change) -> String {
    let path = crate::git::display(change.path.to_string_lossy().as_bytes()).replace('\n', "↵");
    format!("{}  {}  {}", change_code(change), change_label(change), path)
}

/// Первая строка с конфликтным маркером (1-based), если файл текстовый.
pub fn conflict_marker_line(path: &std::path::Path) -> Option<usize> {
    let text = std::fs::read_to_string(path).ok()?;
    text.lines().position(|line| line.starts_with("<<<<<<<")).map(|line| line + 1)
}

/// Понятная подпись состояния файла для списка.
fn change_label(change: &Change) -> &'static str {
    if change.unmerged {
        tr("Конфликт", "Conflict")
    } else if change.index == '?' {
        tr("Новый файл", "Untracked")
    } else if change.index != '.' && change.worktree != '.' {
        tr("Индекс + правки", "Staged + modified")
    } else if change.index != '.' {
        tr("В индексе", "Staged")
    } else if change.worktree == 'D' {
        tr("Удалён", "Deleted")
    } else {
        tr("Изменён", "Modified")
    }
}

/// Кнопка панели с командой `command` (место задаёт раскладка панели).
fn button(window: &mut Window, title: &str, command: u16) -> ViewId {
    window.add(Button::new(Rect::default(), title, command, bf::NORMAL))
}

/// Показать текст `git diff` в окне только для чтения. Просмотрщиком служит
/// Terminal: он даёт прокрутку длинных строк и не меняет рабочее дерево.
pub fn show_diff(app: &mut Program, title: &str, text: &str) {
    let area = app.desktop().group.vs.extent();
    let mut dialog = Dialog::centered((area.width() - 2).clamp(20, 140), (area.height() - 2).max(8), title);
    let vertical = dialog.win.standard_scroll_bar(true);
    let horizontal = dialog.win.standard_scroll_bar(false);
    let mut terminal = Terminal::new(Rect::default(), Some(horizontal), Some(vertical), 20_001);
    let mut lines = text.lines();
    for line in lines.by_ref().take(20_000) {
        terminal.write_line(line);
    }
    if lines.next().is_some() {
        terminal.write_line(tr("… Показаны первые 20 000 строк", "… Showing the first 20,000 lines"));
    }
    if text.is_empty() {
        terminal.write_line(tr("Нет изменений для выбранной версии файла.", "No changes for this version of the file."));
    }
    terminal.scroller.delta = Point::new(0, 0);
    let viewer = dialog.add(terminal);
    let ok = dialog.add(Button::new(Rect::default(), tr("Закрыть", "Close"), cm::OK, bf::DEFAULT));
    dialog.set_layout(VBox::new().add(item(viewer).expand().stretch(1)).add(ok));
    dialog.select(viewer);
    crate::dialogs::exec(app, dialog);
}

/// Диалог сравнения версий файла: было слева, стало справа (`DiffView`),
/// в заголовке — сколько строк добавлено, удалено и изменено.
pub fn compare_dialog(area: Rect, title: &str, old: &str, new: &str) -> Dialog {
    let mut dialog = Dialog::centered((area.width() - 2).clamp(40, 160), (area.height() - 2).max(10), title);
    let vertical = dialog.win.standard_scroll_bar(true);
    let horizontal = dialog.win.standard_scroll_bar(false);
    let view = DiffView::new(Rect::default(), old, new, Some(horizontal), Some(vertical));
    let (added, removed, changed) = view.stats();
    dialog.win.title = if added + removed + changed == 0 {
        crate::ui_format!("{title} — без изменений", "{title} — no changes")
    } else {
        format!("{title} — +{added} −{removed} ~{changed}")
    };
    let viewer = dialog.add(view);
    let hint = dialog.add(StaticText::new(Rect::default(), tr("F8 / Shift+F8 — к следующему / предыдущему изменению", "F8 / Shift+F8 — next / previous change")));
    let ok = dialog.add(Button::new(Rect::default(), tr("Закрыть", "Close"), cm::OK, bf::DEFAULT));
    dialog.set_layout(VBox::new().add(item(viewer).expand().stretch(1)).add(HBox::new().spacing(2).add(item(hint).expand().stretch(1)).add(ok)));
    dialog.select(viewer);
    dialog
}

/// Показать сравнение версий файла (см. [`compare_dialog`]).
pub fn show_compare(app: &mut Program, title: &str, old: &str, new: &str) {
    let area = app.desktop().group.vs.extent();
    crate::dialogs::exec(app, compare_dialog(area, title, old, new));
}

/// Что выбрал пользователь в окне блоков diff.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HunkPick {
    /// Закрыть окно.
    Close,
    /// Посмотреть блок с номером.
    View(usize),
    /// Добавить блок в индекс (или убрать из него).
    Apply(usize),
}

/// Выбор блока diff: просмотр, подготовка или снятие с индекса, закрытие.
pub fn pick_hunk(app: &mut Program, path: &std::path::Path, hunks: &[Hunk], unstage: bool) -> HunkPick {
    if hunks.is_empty() {
        return HunkPick::Close;
    }
    let rows: Vec<String> = hunks.iter().enumerate().map(|(i, h)| format!("{}. {}", i + 1, h.header.trim())).collect();
    let title = if unstage { crate::ui_format!("Блоки индекса — {}", "Staged hunks — {}", path.display()) } else { crate::ui_format!("Блоки — {}", "Hunks — {}", path.display()) };
    let area = app.desktop().group.vs.extent();
    let mut dialog = Dialog::centered((area.width() - 2).clamp(36, 100), (rows.len().min(16) as i32 + 6).min((area.height() - 2).max(8)), &title);
    let scroll = dialog.win.standard_scroll_bar(true);
    let mut list = ListBox::new(Rect::default(), 1, Some(scroll));
    list.set_items(rows);
    let list = dialog.add(list);
    let apply_cmd = if unstage { CM_GIT_HUNK_UNSTAGE } else { CM_GIT_HUNK_STAGE };
    let apply_label = if unstage { tr("~−~ Из индекса", "~−~ Unstage") } else { tr("~+~ В индекс", "~+~ Stage") };
    dialog.add(Relay::new(list, apply_cmd));
    let view = dialog.add(Button::new(Rect::default(), tr("~П~росмотр", "~P~review"), CM_GIT_HUNK_VIEW, bf::NORMAL));
    let stage = dialog.add(Button::new(Rect::default(), apply_label, apply_cmd, bf::DEFAULT));
    let close = dialog.add(Button::new(Rect::default(), tr("Закрыть", "Close"), cm::CANCEL, bf::NORMAL));
    dialog.set_layout(VBox::new().add(item(list).expand().stretch(1)).add(HBox::new().spacing(1).add(view).add(stage).add(close)));
    dialog.select(list);
    let (command, dialog) = crate::dialogs::exec(app, dialog);
    if command == cm::CANCEL {
        return HunkPick::Close;
    }
    let index = dialog.win.group.find::<ListBox>(list).map(|l| l.focused).unwrap_or(0);
    if index >= hunks.len() {
        return HunkPick::Close;
    }
    if command == CM_GIT_HUNK_VIEW {
        HunkPick::View(index)
    } else {
        HunkPick::Apply(index)
    }
}

/// Ветка для клонирования: указана сразу (`Direct`, `None` — ветка по
/// умолчанию) или выбирается из списка, запрошенного у сервера (`List`).
/// Прямой режим запускает clone сразу, даже когда имя ветки задано вручную;
/// запрос списка может потребовать отдельной авторизации на сервере.
#[derive(Debug, PartialEq, Eq)]
pub enum CloneBranch {
    /// Клонировать сразу: указанную ветку или ветку по умолчанию (`None`).
    Direct(Option<String>),
    /// Сначала получить список веток с сервера и выбрать из него.
    List,
}

/// Что клонировать: ответ диалога «Клонирование репозитория».
#[derive(Debug, PartialEq, Eq)]
pub struct CloneRequest {
    /// Адрес репозитория или путь к нему.
    pub url: String,
    /// Каталог, в котором создаётся каталог клона.
    pub parent: PathBuf,
    /// Какую ветку взять.
    pub branch: CloneBranch,
}

/// Диалог «Клонирование репозитория»: адрес, каталог назначения и ветка.
/// Выбор каталога открывает отдельный диалог, после которого этот диалог
/// создаётся заново с уже введёнными значениями. `None` — отмена.
pub fn clone_dialog(app: &mut Program, start: &std::path::Path) -> Option<CloneRequest> {
    let mut url = String::new();
    let mut parent = start.to_string_lossy().into_owned();
    // При возврате из выбора папки переносим введённые значения
    // в новый диалог и возвращаем фокус в поле назначения.
    let mut focus_on_parent = false;
    let mut branch_name = String::new();
    loop {
        let width = (app.desktop().group.vs.size.x - 2).clamp(42, 76);
        let mut dialog = Dialog::centered(width, 15, tr("Клонирование репозитория", "Clone Repository"));
        let mut address = InputLine::new(Rect::new(2, 2, width - 2, 3), 2048);
        address.set_text(&url);
        let address = dialog.add(address);
        dialog.add(Label::new(Rect::new(2, 1, width - 2, 2), tr("~А~дрес репозитория", "Repository ~U~RL"), Some(address)));
        let mut destination = InputLine::new(Rect::new(2, 5, width - 9, 6), 2048).with_completer(crate::dialogs::path_completions);
        destination.set_text(&parent);
        let destination = dialog.add(destination);
        dialog.add(Label::new(Rect::new(2, 4, width - 2, 5), tr("~К~аталог назначения", "~D~estination directory"), Some(destination)));
        dialog.add(Button::new(Rect::new(width - 8, 5, width - 2, 7), "~…~", cm::YES, bf::NORMAL));
        let mut branch = InputLine::new(Rect::new(2, 9, width - 23, 10), 256);
        branch.set_text(&branch_name);
        let branch = dialog.add(branch);
        dialog.add(Label::new(Rect::new(2, 8, width - 2, 9), tr("~В~етка (пусто — основная)", "~B~ranch (blank for default)"), Some(branch)));
        dialog.add(Button::new(Rect::new(width / 2 - 15, 12, width / 2, 14), tr("К~л~онировать", "~C~lone"), cm::OK, bf::DEFAULT));
        dialog.add(Button::new(Rect::new(width - 21, 8, width - 2, 10), tr("~С~писок веток...", "List ~b~ranches..."), cm::NO, bf::NORMAL));
        dialog.add(Button::new(Rect::new(width / 2 + 1, 12, width / 2 + 13, 14), tr("Отмена", "Cancel"), cm::CANCEL, bf::NORMAL));
        dialog.add(StaticText::new(Rect::new(3, 10, width - 2, 12), tr("В каталоге назначения будет создана папка репозитория.", "A repository folder will be created in the destination directory.")));
        dialog.select(if focus_on_parent { destination } else { address });
        let (command, dialog) = crate::dialogs::exec(app, dialog);
        if !matches!(command, cm::YES | cm::OK | cm::NO) {
            return None;
        }
        url = dialog.win.group.find::<InputLine>(address)?.text();
        parent = dialog.win.group.find::<InputLine>(destination)?.text();
        branch_name = dialog.win.group.find::<InputLine>(branch)?.text();
        let folder = if parent.trim().is_empty() { start.to_path_buf() } else { start.join(parent.trim()) };
        if command == cm::YES {
            if let Some(path) = crate::dialogs::browse_directory(app, folder) {
                parent = path.to_string_lossy().into_owned();
            }
            focus_on_parent = true;
        } else if !folder.is_dir() {
            crate::dialogs::message_box(app, tr("Выберите существующий каталог назначения.", "Select an existing destination directory."), mf::ERROR | mf::OK_BUTTON);
            focus_on_parent = true;
        } else {
            match crate::git::clone_destination(&folder, &url) {
                Ok(_) => {
                    let branch = if command == cm::NO {
                        CloneBranch::List
                    } else {
                        let name = branch_name.trim();
                        CloneBranch::Direct((!name.is_empty()).then(|| name.to_owned()))
                    };
                    return Some(CloneRequest { url: url.trim().into(), parent: folder, branch });
                }
                Err(error) => {
                    crate::dialogs::message_box(app, &error, mf::ERROR | mf::OK_BUTTON);
                    focus_on_parent = false;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
