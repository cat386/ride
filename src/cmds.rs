//! Команды и контексты справки среды.
//!
//! Команды до 255 можно запрещать (`disable_command`) — так выключаются
//! пункты меню, когда нет проекта. Команды выше 255 разрешены
//! всегда.

// --- Сборка (запрещаются без проекта) ---
/// Проверить код: `cargo check` или `cargo clippy` (Alt+F9).
pub const CM_CHECK: u16 = 140;
/// Собрать проект: `cargo build` (F9).
pub const CM_BUILD: u16 = 141;
/// Собрать и запустить программу (Ctrl+F9): в терминале или в окне сообщений.
pub const CM_RUN: u16 = 142;
/// Запустить все тесты проекта: `cargo test`.
pub const CM_TEST: u16 = 143;
/// Очистить сборку: `cargo clean` с профилем, target и пакетом из параметров.
pub const CM_CLEAN: u16 = 144;
/// Остановить фоновую задачу cargo (сборку, тесты, запуск в окне сообщений).
pub const CM_STOP: u16 = 145;
/// Окно хода сборки.
pub const CM_BUILD_WINDOW: u16 = 146;
/// Параметры сборки (профиль, features, платформа…) и сборка с ними.
pub const CM_BUILD_OPTS: u16 = 147;
/// Собрать и отладить (lldb/gdb).
pub const CM_DEBUG: u16 = 148;
/// Тест под курсором (или тесты модуля под курсором).
pub const CM_TEST_HERE: u16 = 149;
/// Повторить последний запуск тестов.
pub const CM_TEST_AGAIN: u16 = 211;

// --- Навигация и рефакторинг ---
/// Перейти к файлу проекта по имени (фильтр по набору).
pub const CM_GOTO_FILE: u16 = 212;
/// Символ текущего файла (LSP `documentSymbol`).
pub const CM_SYMBOL_FILE: u16 = 213;
/// Символ проекта по имени (LSP `workspace/symbol`).
pub const CM_SYMBOL_PROJECT: u16 = 214;
/// Переименовать символ под курсором (LSP `rename`).
pub const CM_RENAME: u16 = 215;
/// Подсказка сигнатуры (редактор шлёт её после «(» и «,»).
pub const CM_SIGNATURE: u16 = 216;

// --- Отладка ---
/// Поставить или снять точку останова на строке курсора.
pub const CM_BREAKPOINT: u16 = 217;
/// Убрать все точки останова проекта.
pub const CM_BREAKPOINTS_CLEAR: u16 = 218;
/// Заменить текст во всех файлах проекта (с предпросмотром).
pub const CM_REPLACE_FILES: u16 = 219;
/// Дерево проекта: новый файл (Ins), переименовать (Ctrl+R), удалить (Del).
pub const CM_TREE_NEW: u16 = 220;
/// Дерево проекта: переименовать выбранный файл (Ctrl+R).
pub const CM_TREE_RENAME: u16 = 221;
/// Дерево проекта: удалить выбранный файл после подтверждения (Del).
pub const CM_TREE_DELETE: u16 = 222;
/// Зависимости проекта: список, cargo add / remove / update.
pub const CM_DEPENDENCIES: u16 = 223;

// --- Проект ---
/// Закрыть проект (с вопросом о несохранённых файлах).
pub const CM_CLOSE_PROJECT: u16 = 194;
/// Найти текст во всех файлах проекта; найденное — в окне сообщений.
pub const CM_FIND_FILES: u16 = 197;
/// Перейти к строке в редакторе (Alt+G).
pub const CM_GOTO: u16 = 198;
/// Следующая ошибка, предупреждение или найденное место (F8).
pub const CM_NEXT_ERR: u16 = 199;
/// Предыдущая ошибка, предупреждение или найденное место (Shift+F8).
pub const CM_PREV_ERR: u16 = 200;

// --- Сервер LSP (rust-analyzer); разрешены, когда открыт редактор кода ---
/// Дополнение (Ctrl+Space; само — после `.` и `::`). Info::Str — символ-триггер.
pub const CM_COMPLETE: u16 = 203;
/// Перейти к определению (F12).
pub const CM_GOTO_DEF: u16 = 204;
/// Найти ссылки (Shift+F12).
pub const CM_FIND_REFS: u16 = 205;
/// Вернуться назад после перехода (Alt+←).
pub const CM_NAV_BACK: u16 = 206;
/// Все диагностики сервера — в окно сообщений.
pub const CM_DIAGNOSTICS: u16 = 207;
/// Быстрые исправления под курсором (Alt+Enter, Ctrl+.).
pub const CM_CODE_ACTIONS: u16 = 208;

// --- Всегда разрешённые ---
/// Создать проект: каталог с `Cargo.toml` и `src/main.rs`.
pub const CM_NEW_PROJECT: u16 = 1100;
/// Открыть проект: выбрать его `Cargo.toml`.
pub const CM_OPEN_PROJECT: u16 = 1101;
/// Список недавних проектов.
pub const CM_RECENT: u16 = 1102;
/// Показать окно «Проект» (дерево проекта).
pub const CM_SHOW_PROJECT: u16 = 1105;
/// Показать окно «Сообщения».
pub const CM_SHOW_MESSAGES: u16 = 1106;
/// Вернуть панели и редакторы на места по умолчанию.
pub const CM_LAYOUT: u16 = 1107;
/// Диалог «Параметры среды».
pub const CM_OPTIONS: u16 = 1108;
/// Окно «О RIDE».
pub const CM_ABOUT: u16 = 1109;
/// Справка: список клавиш.
pub const CM_KEYS: u16 = 1110;
/// Перезапустить сервер LSP.
pub const CM_LSP_RESTART: u16 = 1112;
/// Окно «Ошибки и предупреждения» (Ctrl+F8).
pub const CM_SHOW_PROBLEMS: u16 = 1113;
/// Список открытых файлов: перейти к выбранному окну (Alt+W).
pub const CM_GOTO_OPEN_WINDOW: u16 = 1114;
/// Пометки TODO и FIX в комментариях проекта.
pub const CM_PROJECT_NOTES: u16 = 1115;

// --- Внутренние ---
/// Сообщения: перейти к месту (Info::Id списка или Info::Int строки).
pub const CM_MSG_GOTO: u16 = 1120;
/// Дерево проекта: открыть узел (Info::Id дерева).
pub const CM_PROJ_OPEN: u16 = 1121;
/// Окно ошибок: перейти к месту замечания под курсором.
pub const CM_PROB_GOTO: u16 = 1123;

// --- Контексты справки (они же выбирают подсказки строки состояния) ---
/// Контекст справки и строки состояния: редактор кода.
pub const HC_EDITOR: u16 = 1001;
/// Контекст справки и строки состояния: дерево проекта.
pub const HC_PROJECT: u16 = 1004;
/// Контекст справки и строки состояния: окно сообщений.
pub const HC_MESSAGES: u16 = 1005;
/// Контекст справки: тема «Сборка и запуск» (номер темы в help.txt).
pub const HC_BUILD: u16 = 1007;
/// Контекст справки: тема «Клавиши».
pub const HC_KEYS: u16 = 1008;
/// Контекст справки и строки состояния: окно «Ошибки и предупреждения».
pub const HC_PROBLEMS: u16 = 1009;
/// Git: открыть панель изменений (первая команда диапазона Git).
pub const CM_GIT_SHOW: u16 = 1250;
/// Git: путь к программе git.
pub const CM_GIT_CONFIG: u16 = 1251;
/// Git: создать репозиторий в каталоге проекта (`git init`).
pub const CM_GIT_INIT: u16 = 1252;
/// Git: клонировать репозиторий и открыть его как проект.
pub const CM_GIT_CLONE: u16 = 1253;
/// Панель Git: перечитать состояние репозитория.
pub const CM_GIT_REFRESH: u16 = 1254;
/// Панель Git: сравнить рабочую копию файла с индексом.
pub const CM_GIT_DIFF: u16 = 1255;
/// Панель Git: сравнить индекс с HEAD.
pub const CM_GIT_DIFF_STAGED: u16 = 1256;
/// Панель Git: добавить файл в индекс (`git add`).
pub const CM_GIT_STAGE: u16 = 1257;
/// Панель Git: убрать файл из индекса, сохранив правки.
pub const CM_GIT_UNSTAGE: u16 = 1258;
/// Панель Git: зафиксировать индекс (`git commit`).
pub const CM_GIT_COMMIT: u16 = 1259;
/// Git: имя и почта автора для этого репозитория.
pub const CM_GIT_IDENTITY_LOCAL: u16 = 1260;
/// Git: имя и почта автора глобально (`git config --global`).
pub const CM_GIT_IDENTITY_GLOBAL: u16 = 1261;
/// Git: добавить удалённый репозиторий `origin`.
pub const CM_GIT_ORIGIN: u16 = 1262;
/// Git: получить ссылки с сервера (`git fetch`).
pub const CM_GIT_FETCH: u16 = 1263;
/// Git: отправить текущую ветку в `origin` и установить upstream.
pub const CM_GIT_PUSH: u16 = 1264;
/// Git: переключиться на другую ветку.
pub const CM_GIT_BRANCH: u16 = 1265;
/// Git: создать ветку от HEAD и переключиться на неё.
pub const CM_GIT_NEW_BRANCH: u16 = 1266;
/// Git: обновить ветку только перемоткой (fetch и `git merge --ff-only`).
pub const CM_GIT_PULL: u16 = 1267;
/// Git: история коммитов текущей ветки.
pub const CM_GIT_HISTORY: u16 = 1268;
/// Панель Git: переключить фильтр списка (все, конфликты, новые, в индексе, на диске).
pub const CM_GIT_FILTER: u16 = 1269;
/// Панель Git: открыть файл в редакторе (у конфликта — на первом маркере).
pub const CM_GIT_OPEN: u16 = 1270;
/// Панель Git: блоки diff рабочей копии — выборочно добавить в индекс.
pub const CM_GIT_HUNKS: u16 = 1271;
/// Список блоков: посмотреть выбранный блок.
pub const CM_GIT_HUNK_VIEW: u16 = 1272;
/// Список блоков: добавить выбранный блок в индекс.
pub const CM_GIT_HUNK_STAGE: u16 = 1273;
/// Панель Git: блоки diff индекса — выборочно убрать из индекса.
pub const CM_GIT_HUNKS_STAGED: u16 = 1274;
/// Список блоков: убрать выбранный блок из индекса.
pub const CM_GIT_HUNK_UNSTAGE: u16 = 1275;
/// Git: слить upstream в текущую ветку (`git merge`).
pub const CM_GIT_MERGE_UPSTREAM: u16 = 1276;
/// Git: перенести текущую ветку на upstream (`git rebase`).
pub const CM_GIT_REBASE_UPSTREAM: u16 = 1277;
/// Git: продолжить merge или rebase после разрешения конфликтов.
pub const CM_GIT_CONTINUE: u16 = 1278;
/// Git: отменить merge или rebase.
pub const CM_GIT_ABORT: u16 = 1279;
/// Git: pull со слиянием (`git fetch` + `git merge` с upstream).
pub const CM_GIT_PULL_MERGE: u16 = 1280;
/// Панель Git: вернуть файл к состоянию индекса (правки теряются).
pub const CM_GIT_DISCARD: u16 = 1281;
/// Последняя команда Git: обработчик Git принимает `CM_GIT_SHOW..=CM_GIT_LAST`.
pub const CM_GIT_LAST: u16 = CM_GIT_DISCARD;

/// Остановить фоновый поиск или подготовку замены в файлах.
pub const CM_CANCEL_SEARCH: u16 = 1290;
/// Фоновый поиск подготовил результат.
pub(crate) const CM_SEARCH_READY: u16 = 1291;
/// Открыть совпадение, выбранное в окне результатов поиска.
pub(crate) const CM_SEARCH_GOTO: u16 = 1292;
/// Открыть окно последнего прогона тестов.
pub const CM_TEST_RESULTS: u16 = 224;
/// Запустить только тесты, упавшие в последнем прогоне.
pub const CM_TEST_FAILED: u16 = 225;
pub const CM_DEBUG_WINDOW: u16 = 226;
pub const CM_DEBUG_CONTINUE: u16 = 227;
pub const CM_DEBUG_NEXT: u16 = 228;
pub const CM_DEBUG_STEP_IN: u16 = 229;
pub const CM_DEBUG_STEP_OUT: u16 = 230;
pub const CM_DEBUG_PAUSE: u16 = 231;
pub const CM_DEBUG_STOP: u16 = 232;
pub(crate) const CM_DEBUG_FRAME: u16 = 1294;
pub(crate) const CM_PROJECT_NOTES_READY: u16 = 1295;
pub(crate) const CM_PROJECT_NOTE_GOTO: u16 = 1296;
/// Показать последнее окно поиска в файлах.
pub const CM_SHOW_SEARCH_RESULTS: u16 = 233;
/// Вернуться к последнему активному окну редактора.
pub const CM_FOCUS_EDITOR: u16 = 234;
pub const CM_TOGGLE_FOLD: u16 = 235;
pub const CM_FOLD_ALL: u16 = 236;
pub const CM_UNFOLD_ALL: u16 = 237;
pub(crate) const CM_TEST_GOTO: u16 = 1293;

/// «Пустое» оповещение: его никто не обрабатывает, но после любого события
/// tvision обновляет полосы прокрутки, индикатор и доступность команд —
/// нужно после правок текста и диалогов, начатых не из события (в простое).
pub const CM_REFRESH: u16 = 0xFFFE;

/// Контекст справки и строки состояния: обычный диалог.
pub const HC_DIALOG: u16 = 1010;
/// Контекст справки и строки состояния: диалог со страницами (параметры среды).
pub const HC_PAGED_DIALOG: u16 = 1011;
pub(crate) const HC_SEARCH_RESULTS: u16 = 1012;
pub(crate) const HC_TEST_RESULTS: u16 = 1013;
pub(crate) const HC_DEBUG_WINDOW: u16 = 1014;
pub(crate) const HC_QUICK_SEARCH: u16 = 1015;
