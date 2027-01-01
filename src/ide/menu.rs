//! Строка меню и контекстные подсказки строки состояния RIDE.

use crate::i18n::tr;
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
            tr("~Ф~айл", "~F~ile"),
            Menu::new()
                .item(
                    tr("~Н~овый проект...", "~N~ew project..."),
                    CM_NEW_PROJECT,
                )
                .item(
                    tr("~О~ткрыть проект...", "Open pro~j~ect..."),
                    CM_OPEN_PROJECT,
                )
                .item(
                    tr("~К~лонировать репозиторий...", "~C~lone repository..."),
                    CM_GIT_CLONE,
                )
                .item(
                    tr("Н~е~давние проекты...", "~R~ecent projects..."),
                    CM_RECENT,
                )
                .item(
                    tr("~З~акрыть проект", "C~l~ose project"),
                    CM_CLOSE_PROJECT,
                )
                .separator()
                .item(tr("Новый ~ф~айл", "New f~i~le"), cm::NEW)
                .command(cm::OPEN)
                .command(cm::SAVE)
                .item(tr("Сохранить к~а~к...", "Save ~a~s..."), cm::SAVE_AS)
                .command(cm::SAVE_ALL)
                .separator()
                .item(tr("~Т~ерминал", "~T~erminal"), cm::DOS_SHELL)
                .separator()
                .item(tr("~П~араметры среды...", "S~e~ttings..."), CM_OPTIONS)
                .separator()
                .item_key(
                    tr("В~ы~ход", "E~x~it"),
                    cm::QUIT,
                    kb::ALT_X,
                    "Alt+X",
                ),
        )
        .submenu(
            tr("~П~равка", "~E~dit"),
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
            tr("~К~од", "~C~ode"),
            Menu::new()
                .command(cm::FIND)
                .command(cm::REPLACE)
                .command(cm::SEARCH_AGAIN)
                .separator()
                .command(CM_GOTO)
                .item(
                    tr("Найти в ~ф~айлах...", "Find in f~i~les..."),
                    CM_FIND_FILES,
                )
                .item(
                    tr("Заменить в фа~й~лах...", "Replace in file~s~..."),
                    CM_REPLACE_FILES,
                )
                .item(tr("Остановить поиск", "Stop search"), CM_CANCEL_SEARCH)
                .command(CM_GOTO_FILE)
                .command(CM_SYMBOL_FILE)
                .command(CM_SYMBOL_PROJECT)
                .separator()
                .item(
                    tr("~T~ODO и FIX...", "~T~ODO and FIX..."),
                    CM_PROJECT_NOTES,
                )
                .separator()
                .command(CM_COMPLETE)
                .command(CM_GOTO_DEF)
                .command(CM_FIND_REFS)
                .command(CM_NAV_BACK)
                .command(CM_TOGGLE_FOLD)
                .command(CM_CODE_ACTIONS)
                .command(CM_RENAME),
        )
        .submenu(
            tr("Проек~т~", "~P~roject"),
            Menu::new()
                .command(CM_SHOW_PROJECT)
                .item(
                    tr("~З~ависимости...", "~D~ependencies..."),
                    CM_DEPENDENCIES,
                )
                .separator()
                .submenu("~G~it", git_glue::menu())
                .separator()
                .item(
                    tr(
                        "~Д~иагностика LSP серверов",
                        "D~i~agnostics LSP servers",
                    ),
                    CM_DIAGNOSTICS,
                )
                .item(
                    tr("~П~ерезапустить серверы LSP", "~R~estart LSP servers"),
                    CM_LSP_RESTART,
                ),
        )
        .submenu(
            tr("~С~борка", "~B~uild"),
            Menu::new()
                .command(CM_CHECK)
                .command(CM_BUILD)
                .command(CM_RUN)
                .separator()
                .command(CM_NEXT_ERR)
                .command(CM_PREV_ERR)
                //.command(CM_DEBUG)
                //.command(CM_BREAKPOINT)
                //.item("~У~брать точки останова", CM_BREAKPOINTS_CLEAR)
                .separator()
                .item(
                    tr("Параметры с~б~орки...", "Build ~o~ptions..."),
                    CM_BUILD_OPTS,
                )
                .item(tr("О~ч~истить сборку", "C~l~ean build"), CM_CLEAN)
                .separator()
                .item(tr("Запустить ~т~есты", "Run ~t~ests"), CM_TEST)
                .command(CM_TEST_RESULTS)
                .item(
                    tr("Повторить ~у~павшие тесты", "Rerun fa~i~led tests"),
                    CM_TEST_FAILED,
                )
                .command(CM_TEST_HERE)
                .command(CM_TEST_AGAIN)
                .separator()
                .command(CM_SHOW_PROBLEMS)
                .separator()
                .item(tr("Остано~в~ить", "~S~top"), CM_STOP)
                .item(tr("~Х~од сборки", "Build pro~g~ress"), CM_BUILD_WINDOW),
        )
        .submenu(
            tr("Отла~д~ка", "~D~ebug"),
            Menu::new()
                .command(CM_DEBUG)
                .command(CM_DEBUG_WINDOW)
                .command(CM_BREAKPOINT)
                .separator()
                .item(
                    tr("~У~брать точки останова", "~R~emove breakpoints"),
                    CM_BREAKPOINTS_CLEAR,
                )
                .separator()
                .command(CM_DEBUG_CONTINUE)
                .command(CM_DEBUG_NEXT)
                .command(CM_DEBUG_STEP_IN)
                .command(CM_DEBUG_STEP_OUT)
                .item(tr("Приос~т~ановить", "~P~ause"), CM_DEBUG_PAUSE)
                .command(CM_DEBUG_STOP),
        )
        .submenu(
            tr("~О~кно", "~W~indow"),
            Menu::new()
                .command(cm::COMMAND_PALETTE)
                .separator()
                .command(CM_GOTO_OPEN_WINDOW)
                .separator()
                .command(CM_FOCUS_EDITOR)
                .command(CM_SHOW_PROJECT)
                .command(CM_SHOW_MESSAGES)
                .item_key(
                    tr("О~ш~ибки и предупреждения", "~P~roblems"),
                    CM_SHOW_PROBLEMS,
                    crate::ui_commands::panel_key('3'),
                    "Ctrl+Alt+3",
                )
                .submenu(
                    tr("Резул~ь~таты", "~R~esults"),
                    Menu::new()
                        .command(CM_SHOW_SEARCH_RESULTS)
                        .command(CM_TEST_RESULTS)
                        .command(CM_DEBUG_WINDOW),
                )
                .item(
                    tr("Раскладка по ~у~молчанию", "~D~efault layout"),
                    CM_LAYOUT,
                )
                .separator()
                .item(tr("~М~озаика", "T~i~le"), cm::TILE)
                .item(tr("~К~аскад", "Ca~s~cade"), cm::CASCADE)
                .item_key(tr("Сле~д~ующее", "~N~ext"), cm::NEXT, kb::F6, "F6")
                .item_key(
                    tr("Пр~е~дыдущее", "Pre~v~ious"),
                    cm::PREV,
                    kb::SHIFT_F6,
                    "Shift+F6",
                )
                .item_key(
                    tr("Размер/переме~щ~ение", "Resi~z~e / move"),
                    cm::RESIZE,
                    kb::CTRL_F5,
                    "Ctrl+F5",
                )
                .item_key(
                    tr("Р~а~звернуть", "Ma~x~imize"),
                    cm::ZOOM,
                    kb::F5,
                    "F5",
                )
                .command(cm::CLOSE)
                .item(
                    tr("Закрыть ~в~се окна", "Close ~a~ll windows"),
                    cm::CLOSE_ALL,
                ),
        )
        .submenu(
            tr("Спр~а~вка", "~H~elp"),
            Menu::new()
                .item_key(
                    tr("~С~одержание", "~C~ontents"),
                    cm::HELP,
                    kb::F1,
                    "F1",
                )
                .item(tr("~К~лавиши", "~K~eyboard shortcuts"), CM_KEYS)
                .item(tr("~О~ RIDE", "~A~bout RIDE"), CM_ABOUT),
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
        StatusItem::new(tr("~F8~ Ошибка", "~F8~ Error"), kb::f(8), CM_NEXT_ERR),
    ];
    let mut debugger =
        vec![hint_item(tr("~Enter~ К кадру", "~Enter~ Frame")), back()];
    if stoppable {
        let stop = short_status(CM_DEBUG_STOP, tr("Стоп", "Stop"));
        let actions = if stepping {
            for item in &mut editor {
                item.text.clear();
            }
            vec![
                short_status(CM_DEBUG_NEXT, tr("Через", "Over")),
                short_status(CM_DEBUG_STEP_IN, tr("Внутрь", "Into")),
                short_status(CM_DEBUG_STEP_OUT, tr("Наружу", "Out")),
                short_status(CM_DEBUG_CONTINUE, tr("Продолжить", "Continue")),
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
                hint_item(tr("~Enter~ Открыть", "~Enter~ Open")),
                hint_item(tr("~Ins~ Создать", "~Ins~ New")),
                hint_item(tr("~Ctrl+R~ Имя", "~Ctrl+R~ Rename")),
                hint_item(tr("~Del~ Удалить", "~Del~ Delete")),
                back(),
            ]),
        ),
        tool(
            HC_MESSAGES,
            &[tr("~Enter~ К месту ошибки", "~Enter~ Go to error")],
        ),
        tool(
            HC_PROBLEMS,
            &[
                tr("~Enter~ К месту ошибки", "~Enter~ Go to error"),
                tr("~Tab~ Фильтр", "~Tab~ Filter"),
            ],
        ),
        tool(HC_SEARCH_RESULTS, &["", tr("~Пробел~ Группа", "~Space~ Group")]),
        tool(
            HC_TEST_RESULTS,
            &[
                "",
                tr("~Пробел~ Группа", "~Space~ Group"),
                tr("~Tab~ Фильтр", "~Tab~ Filter"),
            ],
        ),
        StatusDef::range(HC_DEBUG_WINDOW, HC_DEBUG_WINDOW, with(debugger)),
        StatusDef::range(HC_QUICK_SEARCH, HC_QUICK_SEARCH, Vec::new()),
        StatusDef::range(HC_EDITOR, HC_EDITOR, with(editor)),
        StatusDef::range(
            HC_DIALOG,
            HC_PAGED_DIALOG,
            vec![
                hint_item(tr("~Enter~ Подтвердить", "~Enter~ Confirm")),
                hint_item(tr("~Esc~ Отмена", "~Esc~ Cancel")),
                hint_item(tr("~Tab~ Поле", "~Tab~ Field")),
                StatusItem::new(
                    tr("~F1~ Справка", "~F1~ Help"),
                    kb::F1,
                    cm::HELP,
                ),
            ],
        ),
        StatusDef::all(with(vec![
            StatusItem::new(tr("~F1~ Справка", "~F1~ Help"), kb::F1, cm::HELP),
            StatusItem::new(
                tr("~F9~ Собрать", "~F9~ Build"),
                kb::f(9),
                CM_BUILD,
            ),
            StatusItem::new(
                tr("~Ctrl+F9~ Запустить", "~Ctrl+F9~ Run"),
                kb::ctrl_f(9),
                CM_RUN,
            ),
            StatusItem::new(tr("~F10~ Меню", "~F10~ Menu"), kb::F10, cm::MENU),
            StatusItem::new(
                tr("~Alt+X~ Выход", "~Alt+X~ Exit"),
                kb::ALT_X,
                cm::QUIT,
            ),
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
        let text = if available {
            tr("~Enter~ К исходнику", "~Enter~ Source")
        } else {
            ""
        };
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
        tvision::locale::set_language(tvision::locale::Language::Ru);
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
