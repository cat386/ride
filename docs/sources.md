# Справочник по исходникам

Что лежит в каждом файле: назначение, главные типы и функции, а у модулей
`src/ide/*_glue` — команды, которые они обрабатывают. Общая схема модулей —
в таблице [«Устройство» в README](../README.md#устройство); здесь — подробности.

Файл создаётся из кода: `python docs/tools/sources.py` (после правок —
пересоздать, `--check` — проверить, не устарел ли). Описания берутся из
комментариев `//!` (файл) и `///` (тип или функция); перечислены объявления
верхнего уровня с `pub` и `pub(crate)` (типы и функции, без методов и констант).

## `src/`

Библиотека `ride`: модель проекта, редактор кода, LSP, Git и среда целиком. Подкаталог модуля держит его части и тесты (`tests.rs`).

- **[`cmds.rs`](../src/cmds.rs)** — Команды и контексты справки среды.
- **[`codeedit.rs`](../src/codeedit.rs)** — Редактор кода: окно с номерами строк, подсветкой синтаксиса, пометками ошибок сборки и переходом к строке.
  - `with_bg_of` — Атрибут `a` с фоном, взятым из `src` (цвет текста остаётся).
  - `class_attr` — Цвет класса лексемы на фоне обычного текста `normal`.
- **[`debug.rs`](../src/debug.rs)** — Запуск отладчика (rust-lldb, rust-gdb, lldb, gdb) после сборки.
  - `DebuggerKind` — Вид отладчика: обёртка rust-lldb / rust-gdb, lldb или gdb.
  - `Debugger` — Какой отладчик выбран и как он запускается.
  - `classify` — Вид отладчика по имени программы.
  - `resolve` — Подобрать отладчик: `override_cmd` из настроек или первый из PATH.
  - `target_exe_dir` — Каталог `target/…/profile` с учётом `--target`.
  - `binary_path` — Путь к исполняемому файлу после `cargo build` (эвристика по имени пакета).
  - `debugger_args` — Аргументы отладчика: точки останова (по имени файла и строке — так их находят и lldb, и gdb), аргументы программы и запуск `binary`.
  - `shift_breakpoints` — Сдвиг точек останова (строки с 1) после правки: строки выше `pivot` и она сама не трогаются, ниже — на `delta`; точка из удалённых строк встаёт на `pivot`.
  - `debug_foreground` — Запуск отладчика в терминале (среда скрыта, как у `cargo run`) на собранном бинарнике — и для обёрток rust-lldb/rust-gdb: под `cargo run` отлаживался бы сам cargo, и точки останова в программе не срабатывали бы.
- **[`dialogs.rs`](../src/dialogs.rs)** — Диалоги среды: новый проект, параметры сборки, поиск в файлах, параметры среды, недавние проекты.
  - `flat` — Окно без тени.
  - `exec` — Модальный диалог без тени (вместо `app.exec_dialog`).
  - `insert` — Окно на рабочий стол без тени (вместо `app.insert_window`).
  - `build_message_box` — Диалог сообщения без тени (для `ctx.exec` из представлений).
  - `message_box` — Окно сообщения 40×9 в центре экрана, без тени.
  - `message_box_rect` — Окно сообщения заданного размера, без тени.
  - `choose` — Выбор из списка (Enter или двойной щелчок — выбрать, Esc — отмена).
  - `input_box` — Окно ввода строки без тени (как `tvision::input_box`).
  - `input_box_with` — `input_box` с подсказками при наборе (например, `path_completions`).
  - `path_completions` — Подсказки путей при наборе: имена в каталоге набранного пути, которые начинаются с его последней части (без учёта регистра); каталоги — первыми и с разделителем на конце.
  - `field` — Строка «метка + поле ввода» (+ кнопка списка).
  - `path_field` — Поле пути: `field` с подсказками по файловой системе.
  - `action_cancel` — Кнопки «действие» и «Отмена» внизу диалога.
  - `NewProject` — Параметры нового проекта.
  - `new_project_dialog` — Диалог «Новый проект».
  - `read_new_project` — Прочитать диалог «Новый проект».
  - `build_options_dialog` — Диалог «Параметры сборки»: OK — сохранить и собрать, `cm::YES` — только сохранить.
  - `read_build_options` — Прочитать диалог «Параметры сборки».
  - `search_files_dialog` — Диалог «Найти в файлах» (`replace` — «Заменить в файлах»: ещё поле замены).
  - `read_search_options` — Прочитать диалог «Найти / Заменить в файлах».
  - `Config` — Настройки среды (файл `ride.json` в каталоге настроек пользователя).
  - `options_dialog` — Диалог «Параметры среды» со страницами.
  - `read_options` — Поля диалога «Параметры среды» — в настройки.
  - `recent_dialog` — Диалог «Недавние проекты» и его список.
- **[`fileio.rs`](../src/fileio.rs)** — Работа с файлами.
  - `write_atomic` — Записать файл через временный в том же каталоге.
  - `FileWalk` — Обход каталога: какие файлы собирать и что пропускать.
- **[`git.rs`](../src/git.rs)** — Работа с системным Git. Машинный вывод остаётся байтами до разбора; текст для экрана обрабатывается отдельно, чтобы сохранить пути файлов.
  - `Result` — Результат операции Git (ошибка — текстом).
  - `Change` — Изменённый файл: путь, состояние в индексе и рабочем дереве, конфликт.
  - `RepoState` — Состояние репозитория: обычное, слияние, rebase…
  - `Snapshot` — Снимок репозитория: корень, ветка, upstream, изменения.
  - `Git` — Вызов программы git в каталоге.
  - `display` — Преобразование только для интерфейса.
  - `background` — Выполнить задачу в фоновом потоке; результат — через канал.
  - `Branch` — Ветка: имя, удалённая ли, текущая ли.
  - `Commit` — Коммит: идентификатор и подпись для списка.
  - `Switch` — Как переключить ветку: локальная, отслеживать удалённую, создать новую.
  - `WorktreeUpdate` — Итог операции, менявшей рабочее дерево: новый снимок и изменённые файлы.
  - `clone_destination` — Каталог клонирования по имени последнего компонента URL.
- **[`git_ui.rs`](../src/git_ui.rs)** — Окно статуса Git и диалоги выбора файла, каталога и ветки.
  - `StatusFilter` — Какие записи `git status` показывать в списке.
  - `filter_matches` — Подходит ли изменение под фильтр панели.
  - `Panel` — Панель Git: окно, список изменений, снимок, фильтр.
  - `change_code` — Две колонки porcelain, как в `git status -sb` (для `??` — отдельная запись).
  - `conflict_marker_line` — Первая строка с конфликтным маркером (1-based), если файл текстовый.
  - `show_diff` — Terminal здесь служит просмотрщиком.
  - `compare_dialog` — Диалог сравнения версий файла: было слева, стало справа (`DiffView`), в заголовке — сколько строк добавлено, удалено и изменено.
  - `show_compare` — Показать сравнение версий файла (см.
  - `HunkPick` — Выбор в списке блоков patch: закрыть, посмотреть, применить.
  - `pick_hunk` — Выбор блока diff: просмотр, подготовка или снятие с индекса, закрытие.
  - `CloneBranch` — Прямой режим запускает clone сразу, даже когда имя ветки задано вручную.
  - `CloneRequest` — Что клонировать: адрес, каталог, ветка.
  - `clone_dialog` — Диалог «Клонировать репозиторий».
- **[`highlight.rs`](../src/highlight.rs)** — Подсветка синтаксиса: Rust, TOML, YAML и JSON.
  - `Lang` — Язык файла.
  - `Class` — Класс символа.
  - `State` — Состояние на границе строк.
  - `highlight_line` — Подсветить строку.
- **[`hover.rs`](../src/hover.rs)** — Отслеживание указателя и подготовка строк всплывающей подсказки редактора.
  - `Pointer` — Состояние ввода, общее для терминальной обёртки, среды и подсказки.
  - `Active` — Состояние интерактивной области в экранных координатах, без захвата фокуса.
  - `Diagnostic` — Полученная от LSP диагностика с теми же диапазонами, что рисует редактор.
  - `diagnostics_at` — Все сообщения в позиции, стабильно упорядоченные по серьёзности.
  - `diagnostic_text` — Формирует только буквальную часть подсказки, не смешивая её с Markdown Hover.
  - `activate` — Регистрирует имя либо все строки диагностики.
  - `SharedPointer` — Совместно используемое состояние в одном потоке интерфейса.
  - `HoverBackend` — Декоратор терминального Backend: наблюдает ввод для Hover и делегирует остальные операции исходному терминалу, сохраняя его возможности.
  - `hit` — Ищет редактор и имя либо маркер диагностики под point в координатах group.
  - `symbol_at` — Переводит ячейку local внутри видимой области ed в позицию символа.
  - `position_at` — Позиция любой ячейки текста, включая пробел, табуляцию и ровно одну ячейку за концом строки для видимого маркера пустого диапазона.
  - `Popup` — Данные подсказки для отрисовки поверх текста, без собственного View.
- **[`ide.rs`](../src/ide.rs)** — Среда RIDE: меню, строка состояния и обработчик команд, который связывает окна между собой (дерево проекта, редакторы кода, сообщения) и управляет проектом и сборкой.
- **[`json.rs`](../src/json.rs)** — Небольшой JSON без внешних зависимостей: разбор и красивая запись.
  - `Json` — Значение JSON.
  - `parse` — Разбор текста JSON.
- **[`keyboard_layout.rs`](../src/keyboard_layout.rs)** — Индикатор текущего источника ввода. Данные читаются только у локальной ОС.
  - `KeyboardLayout` — Индикатор раскладки: подпись текущего языка ввода, опрос системы с паузой.
- **[`lib.rs`](../src/lib.rs)** — # RIDE
- **[`lsp.rs`](../src/lsp.rs)** — Клиент Language Server Protocol (rust-analyzer для `.rs`, crates-lsp для `Cargo.toml`).
- **[`main.rs`](../src/main.rs)** — RIDE — запуск среды.
- **[`model.rs`](../src/model.rs)** — Модель проекта RIDE.
- **[`modfile.rs`](../src/modfile.rs)** — Объявления модулей при создании, переименовании и удалении файлов `.rs`: где родительский модуль (`main.rs`/`lib.rs`, `foo.rs` или `foo/mod.rs`) и как добавить, переименовать или убрать в нём строку `mod имя;`.
  - `parent_module` — Файл родительского модуля для `file` (`src/…/имя.rs`); `None` — файл не в `src` пакета или родитель не найден (например, `src/bin/x.rs`).
  - `add_mod` — Добавить `mod name;` после последнего объявления модуля верхнего уровня (или после вступительных `//!` и `#![…]`).
  - `rename_mod` — Переименовать объявление `mod from;` → `mod to;`.
  - `remove_mod` — Убрать объявление `mod name;`.
- **[`names.rs`](../src/names.rs)** — Имена в коде Rust: проверка идентификаторов и имён пакетов.
  - `is_ident_char` — Символ идентификатора (буква, цифра, `_`; не только латиница).
  - `is_ident` — Годится ли строка как идентификатор Rust (латиница, цифры, `_`).
  - `is_crate_name` — Годится ли строка как имя пакета Cargo.
  - `is_keyword` — Ключевые слова Rust (их нельзя брать именами).
- **[`runner.rs`](../src/runner.rs)** — Запуск cargo в фоне: вывод построчно приходит через канал, среда забирает его в простое и показывает в окне сообщений. Интерфейс при этом не замирает, сборку можно остановить.
  - `JobMsg` — Что прислал фоновый процесс.
  - `After` — Что делать после успешной сборки.
  - `Job` — Фоновая задача cargo.
  - `run_foreground` — Запустить программу проекта в терминале (среда в это время скрыта): `cargo run`, затем «нажмите Enter».
- **[`rustfmt.rs`](../src/rustfmt.rs)** — Форматирование исходного кода Rust программой rustfmt.
  - `edition_for` — Редакция Rust из ближайшего (вверх по каталогам) `Cargo.toml`.
  - `format` — Отформатировать текст `src` файла `file` командой `cmd` (обычно `rustfmt`).
- **[`start_page.rs`](../src/start_page.rs)** — Первый экран с явными действиями вместо пустых окон инструментов.
  - `StartPage` — Окно стартовой страницы: новый, открыть, клонировать, недавние проекты.
  - `recent_label` — Имя остаётся видимым, даже если каталоги занимают всю строку.
- **[`testpick.rs`](../src/testpick.rs)** — Какие тесты запускать «под курсором»: по пути файла внутри пакета и тексту находим цель cargo (`--test`, `--bin`, `--example`) и фильтр — путь функции-теста (`parser::tests::parses_empty` с `--exact`) или модуля (все его тесты).
  - `TestTarget` — Аргументы `cargo test` и подпись для сообщений.
  - `test_at` — Тесты для курсора на строке `line` (с 0) файла `rel` (путь от каталога пакета): функция-тест — она одна; иначе — модуль (встроенный `mod` или файл); в корне `main.rs`/`lib.rs` и вне модулей — все тесты цели.
- **[`textsearch.rs`](../src/textsearch.rs)** — Поиск и замена текста по файлам проекта: параметры запроса, совпадения в строке (с учётом регистра или без, целыми словами) и маска имён файлов.
  - `SearchOptions` — Параметры «Найти / Заменить в файлах» (последние запоминаются средой).
  - `find_in_line` — Совпадения запроса в строке: байтовые диапазоны, без перекрытий.
  - `replace_in_line` — Строка с заменой всех совпадений и их число.
  - `replace_in_text` — Текст целиком с заменой (переводы строк сохраняются как были).
  - `mask_matches` — Подходит ли имя файла под маску (`*.rs *.toml`; пусто — любое).
- **[`toml.rs`](../src/toml.rs)** — Небольшой разбор TOML без внешних зависимостей.
  - `parse` — Разобрать документ TOML в дерево значений (корень — объект).
- **[`toolwins.rs`](../src/toolwins.rs)** — Окна-инструменты среды: дерево проекта, сообщения сборки — и маленький «ретранслятор» сообщений.
  - `tool_palette` — Палитра окон-инструментов.
  - `MenuClock` — Часы в свободной правой части строки меню.
  - `Relay` — Невидимое представление: превращает широковещательное сообщение `cm::LIST_ITEM_SELECTED` от списка/дерева `watch` в команду `command`.
  - `enter_to_command` — Если в окне `win` в фокусе представление `id` и нажат Enter — послать команду.
  - `ProjectWindow` — Дерево проекта: исходники пакета и участников workspace, Cargo.toml.
  - `MsgKind` — Вид сообщения.
  - `MsgEntry` — Строка в окне сообщений.
  - `TestCounts` — Итоги тестов за запуск: `cargo test` печатает строку «test result:» для каждого тестового бинарника (и doc-тестов) — их складываем.
  - `test_result_counts` — «test result: FAILED. 3 passed; 1 failed; 2 ignored; 0 measured; …».
  - `parse_cargo_line` — Разбор строки cargo в формате `--message-format=short`: `src/main.rs:12:5: error[E0425]: cannot find value`.
  - `stack_above_messages` — Окно сообщений: вывод cargo, найденное «поиском в файлах», события среды.
  - `MessagesWindow` — Окно «Сообщения»: строки вывода и переход к месту.
  - `Problem` — Замечание компилятора или сервера LSP с местом в файле.
  - `ProblemsWindow` — Окно «Ошибки и предупреждения»: только замечания с местом — из последней сборки и от сервера LSP (для файла, о котором сервер уже прислал диагностику, она свежее сборки и заменяет её).
- **[`ui_commands.rs`](../src/ui_commands.rs)** — Общие подписи и сочетания клавиш меню, контекста и справки.
  - `CommandSpec` — Команда: номер, подпись, клавиша и её запись.
  - `commands` — Все команды с подписями и клавишами.
  - `spec` — Описание команды по номеру.
  - `MenuCommands` — `Menu::command(id)` — пункт меню с подписью и клавишей из таблицы.
  - `help_keys` — Список клавиш для справки.
  - `status` — Пункт строки состояния для команды.
- **[`words.rs`](../src/words.rs)** — Подсказки без сервера LSP: слова из файлов проекта.
  - `idents` — Имена (от трёх букв, не ключевые слова) в тексте.
  - `project_words` — Словарь проекта: крейты, модули и имена из его файлов `.rs`.
  - `items` — Варианты дополнения из словаря (крейты и модули — первыми).
- **[`yaml.rs`](../src/yaml.rs)** — Небольшой YAML без внешних зависимостей: запись и разбор.
  - `to_string` — Документ YAML из значения (обычно — объекта).
  - `parse` — Разобрать документ YAML.
  - `find_colon` — Позиция «:» ключа в строке: двоеточие вне кавычек и скобок, за которым пробел или конец строки.
  - `resolve_plain` — Значение простого скаляра: null, логическое, число или строка.

## `src/bin/`

Вспомогательные программы, которые собираются вместе со средой.

- **[`ride-fake-lsp.rs`](../src/bin/ride-fake-lsp.rs)** — Учебный сервер LSP для тестов RIDE.

## `src/codeedit/`

Части модуля [`codeedit.rs`](../src/codeedit.rs).

- **[`completion.rs`](../src/codeedit/completion.rs)** — Список дополнения: варианты сервера, фильтр по набранному, выбор и вставка, строки списка для отрисовки.
  - `Completion` — Открытый список дополнения.
- **[`editor.rs`](../src/codeedit/editor.rs)** — `CodeEditor`: `FileEditor` tvision-rs с подсветкой, диагностиками, автозакрытием скобок и форматированием.
  - `Underline` — Подчёркнутый диагностикой участок строки (столбцы — в символах).
  - `CodeEditor` — `FileEditor` с подсветкой синтаксиса, подчёркиванием диагностик и списком дополнения.
  - `DiskStamp` — Отпечаток файла на диске: время изменения и размер.
  - `disk_stamp` — Отпечаток файла `path` (`None` — файла нет или он недоступен).
- **[`gutter.rs`](../src/codeedit/gutter.rs)** — Полоса номеров строк с пометками ошибок и точек останова.
  - `Gutter` — Полоса номеров строк слева от текста; помечает строки с ошибками.
- **[`menu.rs`](../src/codeedit/menu.rs)** — Контекстное меню редактора кода: правая кнопка мыши над текстом или Shift+F10 у курсора. Пункты — те же команды, что в главном меню; недоступные сейчас (нет выделения, нет сервера LSP) остаются серыми.
  - `context_menu` — Контекстное меню редактора.
- **[`view.rs`](../src/codeedit/view.rs)** — Отрисовка и обработка событий редактора кода.
- **[`window.rs`](../src/codeedit/window.rs)** — Окно редактора кода: редактор, полосы прокрутки, номера строк.
  - `CodeWindow` — Окно редактора кода.

## `src/codeedit/menu/`

Части модуля [`menu.rs`](../src/codeedit/menu.rs).

- **[`tests.rs`](../src/codeedit/menu/tests.rs)** — Тесты модуля `codeedit/menu`.

## `src/debug/`

Части модуля [`debug.rs`](../src/debug.rs).

- **[`tests.rs`](../src/debug/tests.rs)** — Тесты модуля `debug`.

## `src/dialogs/`

Части модуля [`dialogs.rs`](../src/dialogs.rs).

- **[`pages.rs`](../src/dialogs/pages.rs)** — Страницы диалога сохраняют данные скрытых полей и общие кнопки действий.
  - `PagedDialog` — Диалог со страницами (вкладками).
- **[`pick.rs`](../src/dialogs/pick.rs)** — Выбор из списка и каталога без смены cwd процесса.
  - `choose_indexed` — Список с прокруткой: Enter, двойной щелчок или «Выбрать» — `Some(индекс)`.
  - `list_actions` — Список с кнопками действий (`actions` — надпись и команда: `cm::YES`, `cm::NO`, `cm::OK`; первая — кнопка по умолчанию) и «Закрыть».
  - `browse_directory` — Просмотр каталога; стандартный ChDirDialog меняет cwd всего процесса.
- **[`quick.rs`](../src/dialogs/quick.rs)** — Быстрый выбор из длинного списка: набор сразу фильтрует его (файлы проекта, символы). Строка запроса и список — одно представление, чтобы фильтр срабатывал на каждую букву без связки «строка ввода → список».
  - `PickItem` — Строка списка: что показывать и по чему в первую очередь искать (имя файла или символа — совпадение в нём важнее, чем в пути).
  - `score` — Насколько строка подходит к запросу (меньше — лучше; `None` — не подходит).
  - `other_layout` — Тот же текст в другой раскладке (ЙЦУКЕН ↔ QWERTY).
  - `QuickList` — Строка запроса и отфильтрованный список.
  - `quick_pick` — Выбор из `items` с фильтром по набору; `query` — начальный запрос.
- **[`tests.rs`](../src/dialogs/tests.rs)** — Тесты модуля `dialogs`.

## `src/fileio/`

Части модуля [`fileio.rs`](../src/fileio.rs).

- **[`tests.rs`](../src/fileio/tests.rs)** — Тесты модуля `fileio`.

## `src/git/`

Части модуля [`git.rs`](../src/git.rs).

- **[`clone_tests.rs`](../src/git/clone_tests.rs)** — Тесты модуля `git` (clone).
- **[`hunks.rs`](../src/git/hunks.rs)** — Разбор unified diff на блоки для выборочной подготовки.
  - `Hunk` — Блок patch: заголовок и текст.
  - `parse_patch_hunks` — Разбить вывод `git diff` на блоки `@@ … @@`.
- **[`timeout_tests.rs`](../src/git/timeout_tests.rs)** — Тесты модуля `git` (timeout).

## `src/git_ui/`

Части модуля [`git_ui.rs`](../src/git_ui.rs).

- **[`tests.rs`](../src/git_ui/tests.rs)** — Тесты модуля `git_ui`.

## `src/highlight/`

Части модуля [`highlight.rs`](../src/highlight.rs).

- **[`tests.rs`](../src/highlight/tests.rs)** — Тесты модуля `highlight`.

## `src/hover/`

Части модуля [`hover.rs`](../src/hover.rs).

- **[`markdown.rs`](../src/hover/markdown.rs)** — Преобразование Markdown в строки терминала без HTML, выполнения кода и открытия URL.
  - `Style` — Семантическое выделение.
- **[`tests.rs`](../src/hover/tests.rs)** — Тесты модуля `hover`.

## `src/ide/`

Среда: состояние `Ide`, обработчик событий программы, меню и строка состояния. Работа по командам меню разнесена по каталогам `*_glue` (их подмодули — блоки `impl Ide`).

- **[`handler.rs`](../src/ide/handler.rs)** — Связка `Ide` с обработчиком приложения tvision.
- **[`help.rs`](../src/ide/help.rs)** — Текст справки среды (формат tvhc), встроенный в программу.
- **[`menu.rs`](../src/ide/menu.rs)** — Строка меню и контекстные подсказки строки состояния RIDE.
  - `menu_bar` — Строка меню среды.
  - `status_line` — Строка состояния: свои подсказки у редактора кода и окон-инструментов.
- **[`paths.rs`](../src/ide/paths.rs)** — Сравнение путей и разбор путей из вывода cargo.
  - `same_file` — Один и тот же файл (с учётом относительных путей и регистра в Windows).
  - `find_project_file` — Файл проекта RIDE в каталоге (`.ride/project.yaml`), если он есть.
  - `resolve` — Путь из сообщения cargo → абсолютный.
- **[`prelude.rs`](../src/ide/prelude.rs)** — Имена для `use super::*` в glue-модулях.
- **[`state.rs`](../src/ide/state.rs)** — Состояние среды `Ide`.
  - `Ide` — Обработчик среды.
- **[`ui_glue.rs`](../src/ide/ui_glue.rs)** — «О программе», справка и параметры среды.

## `src/ide/build_glue/`

Сборка, запуск, тесты и отладка через cargo: задания, пометки ошибок, окно «Проблемы», точки останова.

- **[`breakpoints.rs`](../src/ide/build_glue/breakpoints.rs)** — Точки останова: Ctrl+B на строке, «♦» на полосе номеров, хранение в файле проекта, сдвиг при вставке и удалении строк, передача отладчику.
- **[`imports.rs`](../src/ide/build_glue/imports.rs)** — Общие `use` для модулей `build_glue`.
- **[`job.rs`](../src/ide/build_glue/job.rs)** — Запуск cargo и опрос фоновой задачи.
- **[`marks.rs`](../src/ide/build_glue/marks.rs)** — Пометки ошибок сборки в редакторе.
- **[`mod.rs`](../src/ide/build_glue/mod.rs)** — Сборка cargo, вывод в сообщения, пометки в редакторе и окно проблем.
- **[`options.rs`](../src/ide/build_glue/options.rs)** — Параметры сборки в диалоге.
- **[`problems.rs`](../src/ide/build_glue/problems.rs)** — Окно «Ошибки и предупреждения».
- **[`testing.rs`](../src/ide/build_glue/testing.rs)** — Запуск тестов: все, под курсором (F7) и повтор последнего (Shift+F7).

## `src/ide/commands_glue/`

Диспетчер команд меню и горячих клавиш: файлы, правка, поиск, сборка, дерево проекта.

- **[`build.rs`](../src/ide/commands_glue/build.rs)** — Сборка и cargo.
  Команды: `CM_CHECK` (Проверить код), `CM_BUILD` (Собрать), `CM_RUN` (Запустить приложение), `CM_DEBUG` (Отладка), `CM_BREAKPOINT` (Точка останова), `CM_BREAKPOINTS_CLEAR` (Убрать точки останова), `CM_TEST` (Тесты), `CM_TEST_HERE` (Тест под курсором), `CM_TEST_AGAIN` (Повторить тесты), `CM_CLEAN` (Очистить сборку), `CM_BUILD_OPTS` (Параметры сборки), `CM_STOP` (Остановить).
- **[`deps.rs`](../src/ide/commands_glue/deps.rs)** — Проект → Зависимости: список из Cargo.toml; добавить (`cargo add`), удалить (`cargo remove`), обновить версии (`cargo update`) — в фоне, вывод в окне сообщений. Cargo.toml после правки перечитывается сам.
- **[`editor.rs`](../src/ide/commands_glue/editor.rs)** — Команды редактора кода и LSP.
  Команды: `CM_FIND_FILES` (Найти в файлах), `CM_REPLACE_FILES` (Заменить в файлах), `CM_GOTO_FILE` (Перейти к файлу), `CM_SYMBOL_FILE` (Символ в файле), `CM_SYMBOL_PROJECT` (Символ в проекте), `CM_RENAME` (Переименовать), `CM_SIGNATURE`, `CM_COMPLETE` (Дополнить), `CM_GOTO_DEF` (К определению), `CM_FIND_REFS` (Найти ссылки), `CM_NAV_BACK` (Назад), `CM_DIAGNOSTICS` (Диагностика), `CM_CODE_ACTIONS` (Быстрые исправления), `CM_LSP_RESTART` (Перезапустить серверы), `CM_NEXT_ERR` (Следующая ошибка), `CM_PREV_ERR` (Предыдущая ошибка), `CM_MSG_GOTO`.
- **[`files.rs`](../src/ide/commands_glue/files.rs)** — Файлы и стандартные команды редактора.
  Команды: `cm::NEW` (Новый файл), `cm::OPEN` (Открыть файл), `cm::SAVE_ALL` (Сохранить всё), `cm::DOS_SHELL` (Терминал), `cm::CLOSE_ALL` (Закрыть все окна), `CM_GOTO` (Перейти к строке).
- **[`imports.rs`](../src/ide/commands_glue/imports.rs)** — Общие `use` для модулей `commands_glue`.
- **[`mod.rs`](../src/ide/commands_glue/mod.rs)** — Диспетчер команд меню и горячих клавиш.
- **[`project.rs`](../src/ide/commands_glue/project.rs)** — Проект и дерево проекта.
  Команды: `CM_NEW_PROJECT` (Новый проект), `CM_OPEN_PROJECT` (Открыть проект), `CM_RECENT` (Недавние проекты), `CM_CLOSE_PROJECT` (Закрыть проект), `CM_DEPENDENCIES` (Зависимости), `CM_TREE_NEW`, `CM_TREE_RENAME`, `CM_TREE_DELETE`, `CM_PROJ_OPEN`.
- **[`search.rs`](../src/ide/commands_glue/search.rs)** — Поиск текста по файлам проекта.
- **[`tree.rs`](../src/ide/commands_glue/tree.rs)** — Файлы в дереве проекта: Ins — создать, Ctrl+R — переименовать, Del — удалить. Для `.rs` объявление `mod имя;` в родительском модуле добавляется, переименовывается и убирается само.
- **[`ui.rs`](../src/ide/commands_glue/ui.rs)** — Окна инструментов, справка, раскладка.
  Команды: `cm::COMMAND_PALETTE` (Палитра команд), `CM_GOTO_OPEN_WINDOW` (Открытые окна), `CM_SHOW_PROJECT` (Дерево проекта), `CM_SHOW_MESSAGES` (Сообщения), `CM_SHOW_PROBLEMS` (Ошибки и предупреждения), `CM_PROB_GOTO`, `CM_LAYOUT` (Раскладка по умолчанию), `CM_OPTIONS` (Параметры среды), `CM_ABOUT` (О RIDE), `CM_KEYS` (Клавиши), `cm::HELP` (Содержание).

## `src/ide/git_glue/`

Git в среде: меню Git, панель изменений, клонирование, фоновые задачи, рабочее дерево.

- **[`clone.rs`](../src/ide/git_glue/clone.rs)** — Клонирование: параметры, запуск в фоне, открытие склонированного проекта (каталог с Cargo.toml), выбор ветки.
- **[`clone_ui_tests.rs`](../src/ide/git_glue/clone_ui_tests.rs)** — Тесты клонирования через интерфейс.
- **[`dispatch.rs`](../src/ide/git_glue/dispatch.rs)** — Обработчик команд меню Git и панели Git (`git_command`).
  Команды: `CM_GIT_SHOW` (Изменения), `CM_GIT_REFRESH`, `CM_GIT_CONFIG` (Путь к Git), `CM_GIT_INIT` (Создать репозиторий), `CM_GIT_CLONE` (Клонировать репозиторий), `CM_GIT_BRANCH` (Выбрать ветку), `CM_GIT_NEW_BRANCH` (Новая ветка), `CM_GIT_PULL` (Обновить ветку (pull)), `CM_GIT_PULL_MERGE` (Pull со слиянием), `CM_GIT_MERGE_UPSTREAM` (Слить с upstream), `CM_GIT_REBASE_UPSTREAM` (Rebase на upstream), `CM_GIT_CONTINUE` (Продолжить merge/rebase), `CM_GIT_ABORT` (Отменить merge/rebase), `CM_GIT_HISTORY` (История коммитов), `CM_GIT_FILTER`, `CM_GIT_OPEN`, `CM_GIT_HUNKS`, `CM_GIT_HUNKS_STAGED`, `CM_GIT_DIFF`, `CM_GIT_DIFF_STAGED`, `CM_GIT_STAGE`, `CM_GIT_UNSTAGE`, `CM_GIT_DISCARD`, `CM_GIT_COMMIT`, `CM_GIT_IDENTITY_LOCAL` (Автор: этот репозиторий), `CM_GIT_IDENTITY_GLOBAL` (Автор: глобально), `CM_GIT_ORIGIN` (Добавить origin), `CM_GIT_FETCH` (Получить ссылки (fetch)), `CM_GIT_PUSH` (Отправить ветку (push)).
- **[`imports.rs`](../src/ide/git_glue/imports.rs)** — Общие `use` для модулей `git_glue`.
- **[`mod.rs`](../src/ide/git_glue/mod.rs)** — Связь Git с проектом RIDE, окнами и очередью событий IDE.
- **[`panel.rs`](../src/ide/git_glue/panel.rs)** — Панель Git: блоки patch (просмотр и выбор), действия над выбранным файлом — открыть, добавить в индекс, убрать из индекса, вернуть.
- **[`tasks.rs`](../src/ide/git_glue/tasks.rs)** — Фоновые задачи Git: каталог репозитория, запуск в потоке, опрос результата в простое, вывод ошибок.
- **[`tests.rs`](../src/ide/git_glue/tests.rs)** — Тесты модуля `ide/git_glue`.
- **[`worktree.rs`](../src/ide/git_glue/worktree.rs)** — Рабочее дерево и Git: перед операцией — нет ли несохранённых правок, после — перечитать затронутые окна, закрыть окна удалённых файлов.

## `src/ide/lifecycle_glue/`

Жизненный цикл среды: запуск, простой (фоновые проверки), синхронизация окон и состояния команд.

- **[`commands.rs`](../src/ide/lifecycle_glue/commands.rs)** — Доступность пунктов меню в зависимости от состояния.
- **[`idle.rs`](../src/ide/lifecycle_glue/idle.rs)** — Цикл простоя: сборка, Git, LSP, синхронизация UI.
- **[`imports.rs`](../src/ide/lifecycle_glue/imports.rs)** — Общие `use` для модулей `lifecycle_glue`.
- **[`mod.rs`](../src/ide/lifecycle_glue/mod.rs)** — Запуск, завершение, idle-синхронизация и доступность команд.
- **[`startup.rs`](../src/ide/lifecycle_glue/startup.rs)** — Запуск и завершение среды.
- **[`sync.rs`](../src/ide/lifecycle_glue/sync.rs)** — Синхронизация дерева проекта.

## `src/ide/lsp_glue/`

Серверы LSP в среде: запуск, синхронизация документов, диагностика, дополнение, подсказки, переходы и правки.

- **[`actions.rs`](../src/ide/lsp_glue/actions.rs)** — Быстрые исправления: запрос для места под курсором; применение правок `WorkspaceEdit` к файлам.
- **[`completion.rs`](../src/ide/lsp_glue/completion.rs)** — Дополнение: у сервера LSP или из словаря проекта; показ списка, дополнительные правки выбранного варианта (`use` …), догрузка `completionItem/resolve`.
- **[`diagnostics.rs`](../src/ide/lsp_glue/diagnostics.rs)** — Диагностика: пометки и подчёркивания в редакторах (вместо пометок сборки), подсказка в строке состояния, список в окне сообщений, данные для окна «Ошибки и предупреждения».
- **[`events.rs`](../src/ide/lsp_glue/events.rs)** — Обработка событий серверов (`LspEvent`), пришедших в простое.
- **[`hints.rs`](../src/ide/lsp_glue/hints.rs)** — Подсказки в тексте (inlay hints) от сервера Cargo.toml: запрос по файлам и показ в конце строк.
- **[`hover.rs`](../src/ide/lsp_glue/hover.rs)** — Всплывающие подсказки при наведении: ожидание в простое, запрос, диагностика и ответ сервера в одном окне.
- **[`idle.rs`](../src/ide/lsp_glue/idle.rs)** — LSP в простое (`lsp_idle`) и перезапуск серверов при переходе к другому пакету рабочего пространства.
- **[`imports.rs`](../src/ide/lsp_glue/imports.rs)** — Общие импорты для `impl Ide` в подмодулях LSP.
- **[`mod.rs`](../src/ide/lsp_glue/mod.rs)** — Связь среды с серверами LSP: rust-analyzer для файлов `.rs` и crates-lsp (cargo LSP) для `.toml` — версии и features зависимостей в Cargo.toml.
  - `DocSync` — Состояние синхронизации одного документа.
  - `Srv` — Какой сервер отвечает за файл.
  - `Wait` — Чего ждём от сервера по номеру запроса.
  - `SignatureShown` — Показанная подсказка сигнатуры: пока курсор в тех же скобках.
  - `HoverKey` — Чем определяется всплывающая подсказка: поколение, окно, позиция, файл.
  - `LspState` — Всё, что среда держит для LSP.
  - `apply_text_edits` — Применить правки к тексту редактора.
- **[`navigation.rs`](../src/ide/lsp_glue/navigation.rs)** — Переход к определению и назад, поиск ссылок, список мест в окне сообщений.
- **[`refactor.rs`](../src/ide/lsp_glue/refactor.rs)** — Символы файла и проекта, переименование и подсказка сигнатуры.
- **[`server.rs`](../src/ide/lsp_glue/server.rs)** — Клиенты серверов: запуск для открытого проекта, остановка, перезапуск.
- **[`sync.rs`](../src/ide/lsp_glue/sync.rs)** — Документы на серверах: открыть, обновить, закрыть вслед за окнами кода.
- **[`target.rs`](../src/ide/lsp_glue/target.rs)** — Окно кода, к которому относится запрос (путь, курсор, сервер), и позиция в единицах сервера.

## `src/ide/project_glue/`

Проект: создание, открытие, сохранение, недавние проекты.

- **[`create.rs`](../src/ide/project_glue/create.rs)** — Новый проект, открытие, недавние.
- **[`imports.rs`](../src/ide/project_glue/imports.rs)** — Общие `use` для модулей `project_glue`.
- **[`mod.rs`](../src/ide/project_glue/mod.rs)** — Создание, открытие, сохранение и закрытие проекта.
- **[`open.rs`](../src/ide/project_glue/open.rs)** — Открытие и закрытие проекта.
- **[`save.rs`](../src/ide/project_glue/save.rs)** — Сохранение открытых окон и проекта.

## `src/ide/windows_glue/`

Окна среды: редакторы кода, расположение, стартовая страница, сообщения, изменения файлов на диске.

- **[`disk.rs`](../src/ide/windows_glue/disk.rs)** — Файлы, изменённые на диске вне редактора (`cargo fmt`, `git` из консоли, другой редактор): среда замечает это в простое и не даёт молча затереть чужие правки следующим сохранением.
- **[`editor.rs`](../src/ide/windows_glue/editor.rs)** — Открытие редактора кода и rustfmt.
- **[`imports.rs`](../src/ide/windows_glue/imports.rs)** — Общие `use` для модулей `windows_glue`.
- **[`layout.rs`](../src/ide/windows_glue/layout.rs)** — Раскладка панелей и поиск окон на рабочем столе.
- **[`messages.rs`](../src/ide/windows_glue/messages.rs)** — Окно сообщений и переход к месту ошибки.
- **[`mod.rs`](../src/ide/windows_glue/mod.rs)** — Раскладка панелей, стартовая страница, сообщения, редактор кода и переключатель открытых файлов.
- **[`start.rs`](../src/ide/windows_glue/start.rs)** — Стартовая панель.
- **[`switcher.rs`](../src/ide/windows_glue/switcher.rs)** — Переключатель открытых файлов (Окно → Открытые окна, Alt+W): список окон редакторов кода, Enter — перейти к выбранному.
  - `OpenFile` — Строка списка открытых файлов.
  - `open_file_rows` — Строки списка с выровненными столбцами: имя, путь, `*`.
- **[`tools.rs`](../src/ide/windows_glue/tools.rs)** — Дерево проекта и сообщения.

## `src/ide/windows_glue/switcher/`

Части модуля [`switcher.rs`](../src/ide/windows_glue/switcher.rs).

- **[`tests.rs`](../src/ide/windows_glue/switcher/tests.rs)** — Тесты модуля `ide/windows_glue/switcher`.

## `src/json/`

Части модуля [`json.rs`](../src/json.rs).

- **[`tests.rs`](../src/json/tests.rs)** — Тесты модуля `json`.

## `src/keyboard_layout/`

Части модуля [`keyboard_layout.rs`](../src/keyboard_layout.rs).

- **[`tests.rs`](../src/keyboard_layout/tests.rs)** — Тесты модуля `keyboard_layout`.
- **[`x11.rs`](../src/keyboard_layout/x11.rs)** — XKB через libxkbcommon-x11. Библиотека нужна только в сеансе X11.

## `src/lsp/`

Части модуля [`lsp.rs`](../src/lsp.rs).

- **[`client.rs`](../src/lsp/client.rs)** — Процесс сервера, обмен сообщениями JSON-RPC и запросы клиента.
  - `ReqKind` — Что было запрошено (чтобы понять ответ).
  - `LspClient` — Клиент LSP: процесс сервера и состояние обмена.
- **[`parse.rs`](../src/lsp/parse.rs)** — Разбор ответов и уведомлений сервера в данные среды.
  - `strip_snippet` — Развернуть сниппет LSP в обычный текст: `foo(${1:x}, $2)$0` → `foo(x, )`.
  - `parse_workspace_edit` — Правки `WorkspaceEdit`: `changes` {uri: [TextEdit]} или `documentChanges` (TextDocumentEdit; создание, переименование и удаление файлов пропускаются).
  - `parse_hover` — Hover contents: MarkupContent, MarkedString or MarkedString[].
- **[`tests.rs`](../src/lsp/tests.rs)** — Тесты модуля `lsp`.
- **[`types.rs`](../src/lsp/types.rs)** — Данные LSP, с которыми работает среда: позиции, диагностика, дополнение, символы, правки, события клиента.
  - `Severity` — Важность диагностики.
  - `LPos` — Позиция в документе (строка и столбец в единицах сервера, с 0).
  - `LRange` — Диапазон.
  - `Diagnostic` — Диагностика.
  - `Location` — Место в файле.
  - `CompletionItem` — Вариант дополнения.
  - `InlayHint` — Подсказка в тексте (inlay hint): позиция и надпись.
  - `TextEdit` — Замена текста: диапазон и новый текст.
  - `CodeAction` — Быстрое исправление (code action) с готовыми правками по файлам.
  - `Symbol` — Символ файла или проекта (`documentSymbol`, `workspace/symbol`).
  - `symbol_kind` — Вид символа LSP (`SymbolKind`) — словом Rust.
  - `LspEvent` — Событие от сервера для среды.
- **[`uri.rs`](../src/lsp/uri.rs)** — Пути и URI `file://`, пересчёт столбцов между символами редактора и единицами LSP (UTF-16 / UTF-32).
  - `path_to_uri` — Путь → `file:///…` (с процентным кодированием, как в VS Code).
  - `uri_to_path` — `file:///…` → путь.
  - `Encoding` — Кодировка столбцов, о которой договорились с сервером.
  - `col_to_lsp` — Столбец в символах → столбец в единицах сервера.
  - `col_from_lsp` — Столбец сервера → столбец в символах.

## `src/model/`

Части модуля [`model.rs`](../src/model.rs).

- **[`build_options.rs`](../src/model/build_options.rs)** — Параметры cargo для проверки, сборки, запуска и тестов проекта.
  - `BuildOptions` — Параметры cargo для проверки, сборки, запуска и тестов проекта.
  - `split_args` — Разбить строку на аргументы как командная строка: пробелы разделяют, `"…"` и `'…'` объединяют (кавычки убираются), `\"` внутри `"…"` — кавычка.
- **[`cargo.rs`](../src/model/cargo.rs)** — Сведения из `Cargo.toml`: пакеты рабочего пространства, зависимости, имя пакета.
  - `cargo_path` — Путь для `Cargo.toml`: прямые косые черты; без приставки `\\?\` длинных путей Windows (её даёт `canonicalize`, а cargo такой путь не понимает): `\\?\D:\x` → `D:/x`, `\\?\UNC\srv\share` → `//srv/share`.
  - `CrateDir` — Пакет (крейт) Cargo: имя и каталог.
  - `CargoLayout` — Состав каталога Cargo: есть ли свой пакет (`[package]`) и участники workspace (`[workspace] members`, без `exclude`).
  - `cargo_layout` — Прочитать `dir/Cargo.toml`: свой пакет и участники workspace.
  - `CargoDep` — Имя пакета из текста `Cargo.toml`: `name = "…"` в разделе `[package]`.
  - `cargo_dependencies` — Зависимости из `[dependencies]` и `[dev-dependencies]` (по алфавиту в каждом разделе).
  - `cargo_package_name` — Имя пакета из Cargo.toml построчным разбором (терпит неполный TOML).
- **[`project.rs`](../src/model/project.rs)** — Проект RIDE: каталог с `Cargo.toml` и состояние среды в `.ride/project.yaml` (открытые файлы, параметры сборки, точки останова).
  - `Project` — Проект RIDE.
  - `normalize` — Убрать из пути `.` и `..` без обращения к диску (каталога проекта ещё нет, и ОС не раскрыла бы `..` через него).
- **[`tests.rs`](../src/model/tests.rs)** — Тесты модуля `model`.

## `src/modfile/`

Части модуля [`modfile.rs`](../src/modfile.rs).

- **[`tests.rs`](../src/modfile/tests.rs)** — Тесты модуля `modfile`.

## `src/runner/`

Части модуля [`runner.rs`](../src/runner.rs).

- **[`tests.rs`](../src/runner/tests.rs)** — Тесты модуля `runner`.

## `src/rustfmt/`

Части модуля [`rustfmt.rs`](../src/rustfmt.rs).

- **[`tests.rs`](../src/rustfmt/tests.rs)** — Тесты модуля `rustfmt`.

## `src/testpick/`

Части модуля [`testpick.rs`](../src/testpick.rs).

- **[`tests.rs`](../src/testpick/tests.rs)** — Тесты модуля `testpick`.

## `src/textsearch/`

Части модуля [`textsearch.rs`](../src/textsearch.rs).

- **[`tests.rs`](../src/textsearch/tests.rs)** — Тесты модуля `textsearch`.

## `src/toml/`

Части модуля [`toml.rs`](../src/toml.rs).

- **[`tests.rs`](../src/toml/tests.rs)** — Тесты модуля `toml`.

## `src/toolwins/`

Части модуля [`toolwins.rs`](../src/toolwins.rs).

- **[`clock_tests.rs`](../src/toolwins/clock_tests.rs)** — Тесты модуля `toolwins` (clock).
- **[`tests.rs`](../src/toolwins/tests.rs)** — Тесты модуля `toolwins`.

## `src/words/`

Части модуля [`words.rs`](../src/words.rs).

- **[`tests.rs`](../src/words/tests.rs)** — Тесты модуля `words`.

## `src/yaml/`

Части модуля [`yaml.rs`](../src/yaml.rs).

- **[`tests.rs`](../src/yaml/tests.rs)** — Тесты модуля `yaml`.

## `tests/`

Интеграционные тесты: интерфейс на `HeadlessBackend`, Git, LSP, снимки экрана для руководства.

- **[`git.rs`](../tests/git.rs)** — Git с настоящим `git`: первая фиксация, разница, отправка и клонирование; панель Git в среде (добавить, отменить изменения) и версии файла для сравнения.
- **[`interface.rs`](../tests/interface.rs)** — Регрессии доступности диалогов, клавиш и первого экрана.
- **[`lsp.rs`](../tests/lsp.rs)** — Сервер LSP в редакторе кода: клиент разговаривает с учебным сервером `ride-fake-lsp` (тот же протокол, что у rust-analyzer), среда работает на «невидимом» терминале. Проверяются диагностика в реальном времени, дополнение (по Ctrl+Space и само после «.»), переход к определению и назад, поиск ссылок, список диагностик, перезапуск сервера.
- **[`screenshots.rs`](../tests/screenshots.rs)** — Снимки экрана для руководства пользователя (`docs/guide.md`).
- **[`ui.rs`](../tests/ui.rs)** — Проверка среды на «невидимом» терминале (`HeadlessBackend`): события подаются в очередь программы, результат проверяется по проекту и тексту на экране.

## `docs/tools/`

Сборка документации: этот справочник.

- **[`sources.py`](../docs/tools/sources.py)** — Справочник по исходникам: код → docs/sources.md.

## Без описаний в коде

Файлы без комментария `//!` — описаны выше по коду (строки `FILES` в `docs/tools/sources.py`):

- [`help.rs`](../src/ide/help.rs)
- [`imports.rs`](../src/ide/build_glue/imports.rs)
- [`imports.rs`](../src/ide/commands_glue/imports.rs)
- [`clone.rs`](../src/ide/git_glue/clone.rs)
- [`clone_ui_tests.rs`](../src/ide/git_glue/clone_ui_tests.rs)
- [`dispatch.rs`](../src/ide/git_glue/dispatch.rs)
- [`imports.rs`](../src/ide/git_glue/imports.rs)
- [`panel.rs`](../src/ide/git_glue/panel.rs)
- [`tasks.rs`](../src/ide/git_glue/tasks.rs)
- [`worktree.rs`](../src/ide/git_glue/worktree.rs)
- [`imports.rs`](../src/ide/lifecycle_glue/imports.rs)
- [`actions.rs`](../src/ide/lsp_glue/actions.rs)
- [`completion.rs`](../src/ide/lsp_glue/completion.rs)
- [`diagnostics.rs`](../src/ide/lsp_glue/diagnostics.rs)
- [`events.rs`](../src/ide/lsp_glue/events.rs)
- [`hints.rs`](../src/ide/lsp_glue/hints.rs)
- [`hover.rs`](../src/ide/lsp_glue/hover.rs)
- [`idle.rs`](../src/ide/lsp_glue/idle.rs)
- [`navigation.rs`](../src/ide/lsp_glue/navigation.rs)
- [`server.rs`](../src/ide/lsp_glue/server.rs)
- [`sync.rs`](../src/ide/lsp_glue/sync.rs)
- [`target.rs`](../src/ide/lsp_glue/target.rs)
- [`imports.rs`](../src/ide/project_glue/imports.rs)
- [`imports.rs`](../src/ide/windows_glue/imports.rs)
- [`git.rs`](../tests/git.rs)

Описание в коде расходится с кодом:

- [`codeedit.rs`](../src/codeedit.rs) — «Своя здесь только отрисовка» — устарело: в модуле ещё список дополнения, автозакрытие скобок, форматирование, подчёркивание диагностик и подсказки в тексте.
- [`lsp.rs`](../src/lsp.rs) — Список «Что поддержано» неполон: клиент умеет ещё всплывающие подсказки, подсказки в тексте, быстрые исправления, переименование, символы файла и проекта, сигнатуры.

Типы и функции без комментария `///` — описаны выше по коду (`ITEMS` в `docs/tools/sources.py`):

- [`debug.rs`](../src/debug.rs): `DebuggerKind`
- [`debug.rs`](../src/debug.rs): `classify`
- [`dialogs.rs`](../src/dialogs.rs): `action_cancel`
- [`dialogs.rs`](../src/dialogs.rs): `options_dialog`
- [`dialogs.rs`](../src/dialogs.rs): `read_options`
- [`dialogs.rs`](../src/dialogs.rs): `recent_dialog`
- [`fileio.rs`](../src/fileio.rs): `write_atomic`
- [`git.rs`](../src/git.rs): `Result`
- [`git.rs`](../src/git.rs): `Change`
- [`git.rs`](../src/git.rs): `RepoState`
- [`git.rs`](../src/git.rs): `Snapshot`
- [`git.rs`](../src/git.rs): `Git`
- [`git.rs`](../src/git.rs): `background`
- [`git.rs`](../src/git.rs): `Branch`
- [`git.rs`](../src/git.rs): `Commit`
- [`git.rs`](../src/git.rs): `Switch`
- [`git.rs`](../src/git.rs): `WorktreeUpdate`
- [`git_ui.rs`](../src/git_ui.rs): `filter_matches`
- [`git_ui.rs`](../src/git_ui.rs): `Panel`
- [`git_ui.rs`](../src/git_ui.rs): `HunkPick`
- [`git_ui.rs`](../src/git_ui.rs): `CloneRequest`
- [`git_ui.rs`](../src/git_ui.rs): `clone_dialog`
- [`keyboard_layout.rs`](../src/keyboard_layout.rs): `KeyboardLayout`
- [`start_page.rs`](../src/start_page.rs): `StartPage`
- [`toolwins.rs`](../src/toolwins.rs): `MessagesWindow`
- [`ui_commands.rs`](../src/ui_commands.rs): `CommandSpec`
- [`ui_commands.rs`](../src/ui_commands.rs): `commands`
- [`ui_commands.rs`](../src/ui_commands.rs): `spec`
- [`ui_commands.rs`](../src/ui_commands.rs): `MenuCommands`
- [`ui_commands.rs`](../src/ui_commands.rs): `help_keys`
- [`ui_commands.rs`](../src/ui_commands.rs): `status`
- [`pages.rs`](../src/dialogs/pages.rs): `PagedDialog`
- [`hunks.rs`](../src/git/hunks.rs): `Hunk`
- [`mod.rs`](../src/ide/lsp_glue/mod.rs): `HoverKey`
- [`cargo.rs`](../src/model/cargo.rs): `cargo_package_name`
