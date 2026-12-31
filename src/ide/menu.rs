//! Строка меню и контекстные подсказки строки состояния RIDE.

use tvision::*;

use crate::cmds::*;
use crate::ui_commands::MenuCommands;

use super::git_glue;

/// Сочетание клавиш (короткая запись для таблицы меню).
fn k(key: Key, mods: Mods) -> KeyEvent {
    KeyEvent::new(key, mods)
}

/// Строка меню среды.
pub fn menu_bar() -> Menu {
    Menu::new()
        .submenu(
            "~Ф~айл",
            Menu::new()
                .item("~Н~овый проект...", CM_NEW_PROJECT)
                .item("~О~ткрыть проект...", CM_OPEN_PROJECT)
                .item("~К~лонировать репозиторий...", CM_GIT_CLONE)
                .item("Н~е~давние проекты...", CM_RECENT)
                .item("~З~акрыть проект", CM_CLOSE_PROJECT)
                .separator()
                .item("Новый ~ф~айл", cm::NEW)
                .command(cm::OPEN)
                .command(cm::SAVE)
                .item("Сохранить к~а~к...", cm::SAVE_AS)
                .command(cm::SAVE_ALL)
                .separator()
                .item("~Т~ерминал", cm::DOS_SHELL)
                .separator()
                .item("~П~араметры среды...", CM_OPTIONS)
                .separator()
                .item_key("В~ы~ход", cm::QUIT, kb::ALT_X, "Alt+X"),
        )
        .submenu(
            "~П~равка",
            Menu::new()
                .command(cm::UNDO)
                .command(cm::REDO)
                .separator()
                .command(cm::CUT)
                .command(cm::COPY)
                .command(cm::PASTE)
                .command(cm::CLEAR)
                .command(cm::SELECT_ALL),
        )
        .submenu(
            "~К~од",
            Menu::new()
                .command(cm::FIND)
                .command(cm::REPLACE)
                .command(cm::SEARCH_AGAIN)
                .separator()
                .command(CM_GOTO)
                .item("Найти в ~ф~айлах...", CM_FIND_FILES)
                .item("Заменить в фа~й~лах...", CM_REPLACE_FILES)
                .item("Остановить поиск", CM_CANCEL_SEARCH)
                .command(CM_GOTO_FILE)
                .command(CM_SYMBOL_FILE)
                .command(CM_SYMBOL_PROJECT)
                .separator()
                .item("~T~ODO и FIX...", CM_PROJECT_NOTES)
                .separator()
                .command(CM_COMPLETE)
                .command(CM_GOTO_DEF)
                .command(CM_FIND_REFS)
                .command(CM_NAV_BACK)
                .command(CM_CODE_ACTIONS)
                .command(CM_RENAME)
                .submenu(
                    "С~е~рверы LSP",
                    Menu::new()
                        .item("~Д~иагностика", CM_DIAGNOSTICS)
                        .item("~П~ерезапустить серверы", CM_LSP_RESTART),
                )
                .separator()
                .command(CM_NEXT_ERR)
                .command(CM_PREV_ERR),
        )
        .submenu(
            "Про~е~кт",
            Menu::new()
                .command(CM_SHOW_PROJECT)
                .item("~З~ависимости...", CM_DEPENDENCIES)
                .separator()
                .submenu("~G~it", git_glue::menu()),
        )
        .submenu(
            "~С~борка",
            Menu::new()
                .command(CM_CHECK)
                .command(CM_BUILD)
                .command(CM_RUN)
                //.command(CM_DEBUG)
                //.command(CM_BREAKPOINT)
                //.item("~У~брать точки останова", CM_BREAKPOINTS_CLEAR)
                .separator()
                .item("Параметры с~б~орки...", CM_BUILD_OPTS)
                .item("О~ч~истить сборку", CM_CLEAN)
                .separator()
                .item("Запустить ~т~есты", CM_TEST)
                .command(CM_TEST_RESULTS)
                .item("Повтор~и~ть упавшие тесты", CM_TEST_FAILED)
                .command(CM_TEST_HERE)
                .command(CM_TEST_AGAIN)
                .separator()
                .command(CM_SHOW_PROBLEMS)
                .separator()
                .item("Остано~в~ить", CM_STOP),
        )
        .submenu(
            "Отла~д~ка",
            Menu::new()
                .command(CM_DEBUG)
                .command(CM_DEBUG_WINDOW)
                .command(CM_BREAKPOINT)
                //.separator()
                .item("~У~брать точки останова", CM_BREAKPOINTS_CLEAR)
                .separator()
                .command(CM_DEBUG_CONTINUE)
                .command(CM_DEBUG_NEXT)
                .command(CM_DEBUG_STEP_IN)
                .command(CM_DEBUG_STEP_OUT)
                .item("Приос~т~ановить", CM_DEBUG_PAUSE)
                .command(CM_DEBUG_STOP),
        )
        .submenu(
            "~О~кно",
            Menu::new()
                .command(cm::COMMAND_PALETTE)
                .separator()
                .command(CM_GOTO_OPEN_WINDOW)
                .separator()
                .command(CM_FOCUS_EDITOR)
                .command(CM_SHOW_PROJECT)
                .command(CM_SHOW_MESSAGES)
                .item_key(
                    "О~ш~ибки и предупреждения",
                    CM_SHOW_PROBLEMS,
                    crate::ui_commands::panel_key('3'),
                    "Ctrl+Alt+3",
                )
                .submenu(
                    "Резул~ь~таты",
                    Menu::new()
                        .command(CM_SHOW_SEARCH_RESULTS)
                        .command(CM_TEST_RESULTS)
                        .command(CM_DEBUG_WINDOW),
                )
                .item("Раскладка по ~у~молчанию", CM_LAYOUT)
                .separator()
                .item("~М~озаика", cm::TILE)
                .item("~К~аскад", cm::CASCADE)
                .item_key("Сле~д~ующее", cm::NEXT, kb::F6, "F6")
                .item_key("Пр~е~дыдущее", cm::PREV, kb::SHIFT_F6, "Shift+F6")
                .item_key(
                    "Размер/переме~щ~ение",
                    cm::RESIZE,
                    kb::CTRL_F5,
                    "Ctrl+F5",
                )
                .item_key("Р~а~звернуть", cm::ZOOM, kb::F5, "F5")
                .command(cm::CLOSE)
                .item("Закрыть ~в~се окна", cm::CLOSE_ALL),
        )
        .submenu(
            "Спр~а~вка",
            Menu::new()
                .item_key("~С~одержание", cm::HELP, kb::F1, "F1")
                .item("~К~лавиши", CM_KEYS)
                .item("~О~ RIDE", CM_ABOUT),
        )
}

/// Пункт строки состояния без клавиши и команды — только подсказка.
fn hint_item(text: &str) -> StatusItem {
    StatusItem { text: text.into(), key: None, command: 0 }
}

/// Строка состояния: свои подсказки у редактора кода и окон-инструментов.
pub fn status_line() -> Vec<StatusDef> {
    status_line_for(false, false)
}

fn short_status(command: u16, label: &str) -> StatusItem {
    let spec = crate::ui_commands::spec(command);
    StatusItem::new(&format!("~{}~ {label}", spec.shortcut), spec.key, command)
}

fn status_line_for(stepping: bool, stoppable: bool) -> Vec<StatusDef> {
    let hidden = || {
        vec![
            StatusItem::new("", kb::F10, cm::MENU),
            StatusItem::new(
                "",
                crate::ui_commands::spec(cm::CLOSE).key,
                cm::CLOSE,
            ),
            StatusItem::new("", kb::F5, cm::ZOOM),
            StatusItem::new("", kb::F6, cm::NEXT),
            StatusItem::new("", kb::SHIFT_F6, cm::PREV),
            StatusItem::new(
                "",
                crate::ui_commands::spec(CM_GOTO_OPEN_WINDOW).key,
                CM_GOTO_OPEN_WINDOW,
            ),
            StatusItem::new("", kb::CTRL_F5, cm::RESIZE),
            StatusItem::new("", kb::F1, cm::HELP),
        ]
    };
    let with = |mut v: Vec<StatusItem>| {
        v.extend(hidden());
        v
    };
    let back = || crate::ui_commands::status(CM_FOCUS_EDITOR);
    let tool = |ctx: u16, actions: &[&str]| {
        let mut items: Vec<_> =
            actions.iter().map(|text| hint_item(text)).collect();
        items.insert(1, back());
        StatusDef::range(ctx, ctx, with(items))
    };
    let mut editor = vec![
        crate::ui_commands::status(cm::SAVE),
        crate::ui_commands::status(CM_BUILD),
        crate::ui_commands::status(CM_GOTO_DEF),
        StatusItem::new(
            "",
            crate::ui_commands::spec(CM_FIND_REFS).key,
            CM_FIND_REFS,
        ),
        StatusItem::new("", k(Key::Left, Mods::ALT), CM_NAV_BACK),
        StatusItem::new("", kb::ctrl_f(9), CM_RUN),
        StatusItem::new("", kb::alt('G'), CM_GOTO),
        StatusItem::new("~F8~ Ошибка", kb::f(8), CM_NEXT_ERR),
    ];
    let mut debugger = vec![hint_item("~Enter~ К кадру"), back()];
    if stoppable {
        let stop = short_status(CM_DEBUG_STOP, "Стоп");
        let actions = if stepping {
            for item in &mut editor {
                item.text.clear();
            }
            vec![
                short_status(CM_DEBUG_NEXT, "Через"),
                short_status(CM_DEBUG_STEP_IN, "Внутрь"),
                short_status(CM_DEBUG_STEP_OUT, "Наружу"),
                short_status(CM_DEBUG_CONTINUE, "Продолжить"),
                stop,
            ]
        } else {
            vec![stop]
        };
        editor.splice(..0, actions.iter().cloned());
        debugger = actions;
        let mut back = back();
        if stepping {
            back.text.clear();
        }
        debugger.push(back);
    }
    vec![
        StatusDef::range(
            HC_PROJECT,
            HC_PROJECT,
            with(vec![
                hint_item("~Enter~ Открыть"),
                hint_item("~Ins~ Создать"),
                hint_item("~Ctrl+R~ Имя"),
                hint_item("~Del~ Удалить"),
                back(),
            ]),
        ),
        tool(HC_MESSAGES, &["~Enter~ К месту ошибки"]),
        tool(HC_PROBLEMS, &["~Enter~ К месту ошибки", "~Tab~ Фильтр"]),
        tool(HC_SEARCH_RESULTS, &["", "~Пробел~ Группа"]),
        tool(HC_TEST_RESULTS, &["", "~Пробел~ Группа", "~Tab~ Фильтр"]),
        StatusDef::range(HC_DEBUG_WINDOW, HC_DEBUG_WINDOW, with(debugger)),
        StatusDef::range(HC_QUICK_SEARCH, HC_QUICK_SEARCH, Vec::new()),
        StatusDef::range(HC_EDITOR, HC_EDITOR, with(editor)),
        StatusDef::range(
            HC_DIALOG,
            HC_PAGED_DIALOG,
            vec![
                hint_item("~Enter~ Подтвердить"),
                hint_item("~Esc~ Отмена"),
                hint_item("~Tab~ Поле"),
                StatusItem::new("~F1~ Справка", kb::F1, cm::HELP),
            ],
        ),
        StatusDef::all(with(vec![
            StatusItem::new("~F1~ Справка", kb::F1, cm::HELP),
            StatusItem::new("~F9~ Собрать", kb::f(9), CM_BUILD),
            StatusItem::new("~Ctrl+F9~ Запустить", kb::ctrl_f(9), CM_RUN),
            StatusItem::new("~F10~ Меню", kb::F10, cm::MENU),
            StatusItem::new("~Alt+X~ Выход", kb::ALT_X, cm::QUIT),
        ])),
    ]
}

pub(super) fn sync_status_hints(
    app: &mut Program,
    stepping: bool,
    stoppable: bool,
    search_source: bool,
    test_source: bool,
) {
    let Some(status) = app.status_line_mut() else { return };
    let editor = status.defs.iter().find(|def| def.min == HC_EDITOR);
    let has = |command| {
        editor.is_some_and(|def| {
            def.items.iter().any(|item| item.command == command)
        })
    };
    let state_changed =
        has(CM_DEBUG_NEXT) != stepping || has(CM_DEBUG_STOP) != stoppable;
    if state_changed {
        status.defs = status_line_for(stepping, stoppable);
    }
    let mut changed = state_changed;
    for (ctx, available) in
        [(HC_SEARCH_RESULTS, search_source), (HC_TEST_RESULTS, test_source)]
    {
        let text = if available { "~Enter~ К исходнику" } else { "" };
        if let Some(item) = status
            .defs
            .iter_mut()
            .find(|def| def.min == ctx)
            .and_then(|def| def.items.first_mut())
        {
            if item.text != text {
                item.text = text.into();
                changed = true;
            }
        }
    }
    if changed {
        app.request_redraw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tvision::platform::HeadlessBackend;

    #[test]
    fn debug_status_shows_available_actions_without_clipping_at_80x24() {
        let mut app = Program::new(
            Box::new(HeadlessBackend::new(80, 24)),
            Some(menu_bar()),
            Some(status_line()),
        );
        let extent = app.desktop().group.vs.extent();
        crate::dialogs::insert(
            &mut app,
            crate::toolwins::DebugWindow::new(extent),
        );
        let status_text = |app: &mut Program| {
            app.redraw();
            app.screen_text().lines().last().unwrap().to_string()
        };
        sync_status_hints(&mut app, false, false, false, false);
        assert!(status_text(&mut app).contains("Ctrl+Alt+0 К редактору"));
        sync_status_hints(&mut app, true, true, false, false);
        let stopped = status_text(&mut app);
        assert!(
            stopped.contains("Ctrl+F11 Продолжить")
                && stopped.contains("Ctrl+F7 Стоп"),
            "{stopped}"
        );
        sync_status_hints(&mut app, false, true, false, false);
        let running = status_text(&mut app);
        assert!(
            running.contains("Ctrl+F7 Стоп")
                && !running.contains("Alt+F11 Через"),
            "{running}"
        );
        sync_status_hints(&mut app, false, false, false, false);
        assert!(!status_text(&mut app).contains("Ctrl+F7 Стоп"));
    }
}
