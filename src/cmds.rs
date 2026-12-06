//! Команды и контексты справки среды.
//!
//! Команды до 255 можно запрещать (`disable_command`) — так выключаются
//! пункты меню, когда нет проекта. Команды выше 255 разрешены
//! всегда.

// --- Сборка (запрещаются без проекта) ---
pub const CM_CHECK: u16 = 140;
pub const CM_BUILD: u16 = 141;
pub const CM_RUN: u16 = 142;
pub const CM_TEST: u16 = 143;
pub const CM_CLEAN: u16 = 144;
pub const CM_STOP: u16 = 145;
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
pub const CM_TREE_RENAME: u16 = 221;
pub const CM_TREE_DELETE: u16 = 222;
/// Зависимости проекта: список, cargo add / remove / update.
pub const CM_DEPENDENCIES: u16 = 223;

// --- Проект ---
pub const CM_CLOSE_PROJECT: u16 = 194;
pub const CM_FIND_FILES: u16 = 197;
pub const CM_GOTO: u16 = 198;
pub const CM_NEXT_ERR: u16 = 199;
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
pub const CM_NEW_PROJECT: u16 = 1100;
pub const CM_OPEN_PROJECT: u16 = 1101;
pub const CM_RECENT: u16 = 1102;
pub const CM_SHOW_PROJECT: u16 = 1105;
pub const CM_SHOW_MESSAGES: u16 = 1106;
pub const CM_LAYOUT: u16 = 1107;
pub const CM_OPTIONS: u16 = 1108;
pub const CM_ABOUT: u16 = 1109;
pub const CM_KEYS: u16 = 1110;
/// Перезапустить сервер LSP.
pub const CM_LSP_RESTART: u16 = 1112;
/// Окно «Ошибки и предупреждения» (Ctrl+F8).
pub const CM_SHOW_PROBLEMS: u16 = 1113;
/// Список открытых файлов: перейти к выбранному окну (Alt+W).
pub const CM_GOTO_OPEN_WINDOW: u16 = 1114;

// --- Внутренние ---
/// Сообщения: перейти к месту (Info::Id списка или Info::Int строки).
pub const CM_MSG_GOTO: u16 = 1120;
/// Дерево проекта: открыть узел (Info::Id дерева).
pub const CM_PROJ_OPEN: u16 = 1121;
/// Окно ошибок: перейти к месту замечания под курсором.
pub const CM_PROB_GOTO: u16 = 1123;
/// Новый проект: кнопка «…» выбора каталога.
pub const CM_BROWSE: u16 = 1210;

// --- Контексты справки (они же выбирают подсказки строки состояния) ---
pub const HC_EDITOR: u16 = 1001;
pub const HC_PROJECT: u16 = 1004;
pub const HC_MESSAGES: u16 = 1005;
pub const HC_BUILD: u16 = 1007;
pub const HC_KEYS: u16 = 1008;
pub const HC_PROBLEMS: u16 = 1009;
pub const CM_GIT_SHOW: u16 = 1250;
pub const CM_GIT_CONFIG: u16 = 1251;
pub const CM_GIT_INIT: u16 = 1252;
pub const CM_GIT_CLONE: u16 = 1253;
pub const CM_GIT_REFRESH: u16 = 1254;
pub const CM_GIT_DIFF: u16 = 1255;
pub const CM_GIT_DIFF_STAGED: u16 = 1256;
pub const CM_GIT_STAGE: u16 = 1257;
pub const CM_GIT_UNSTAGE: u16 = 1258;
pub const CM_GIT_COMMIT: u16 = 1259;
pub const CM_GIT_IDENTITY_LOCAL: u16 = 1260;
pub const CM_GIT_IDENTITY_GLOBAL: u16 = 1261;
pub const CM_GIT_ORIGIN: u16 = 1262;
pub const CM_GIT_FETCH: u16 = 1263;
pub const CM_GIT_PUSH: u16 = 1264;
pub const CM_GIT_BRANCH: u16 = 1265;
pub const CM_GIT_NEW_BRANCH: u16 = 1266;
pub const CM_GIT_PULL: u16 = 1267;
pub const CM_GIT_HISTORY: u16 = 1268;
pub const CM_GIT_FILTER: u16 = 1269;
pub const CM_GIT_OPEN: u16 = 1270;
pub const CM_GIT_HUNKS: u16 = 1271;
pub const CM_GIT_HUNK_VIEW: u16 = 1272;
pub const CM_GIT_HUNK_STAGE: u16 = 1273;
pub const CM_GIT_HUNKS_STAGED: u16 = 1274;
pub const CM_GIT_HUNK_UNSTAGE: u16 = 1275;
pub const CM_GIT_MERGE_UPSTREAM: u16 = 1276;
pub const CM_GIT_REBASE_UPSTREAM: u16 = 1277;
pub const CM_GIT_CONTINUE: u16 = 1278;
pub const CM_GIT_ABORT: u16 = 1279;
pub const CM_GIT_PULL_MERGE: u16 = 1280;
pub const CM_GIT_DISCARD: u16 = 1281;
/// Последняя команда Git: обработчик Git принимает `CM_GIT_SHOW..=CM_GIT_LAST`.
pub const CM_GIT_LAST: u16 = CM_GIT_DISCARD;

/// «Пустое» оповещение: его никто не обрабатывает, но после любого события
/// tvision обновляет полосы прокрутки, индикатор и доступность команд —
/// нужно после правок текста и диалогов, начатых не из события (в простое).
pub const CM_REFRESH: u16 = 0xFFFE;

pub const HC_DIALOG: u16 = 1010;
pub const HC_PAGED_DIALOG: u16 = 1011;
