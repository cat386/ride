//! Данные LSP, с которыми работает среда: позиции, диагностика,
//! дополнение, символы, правки, события клиента.

use std::path::PathBuf;

use crate::json::Json;

/// Важность диагностики.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error = 1,
    Warning = 2,
    Info = 3,
    Hint = 4,
}

/// Позиция в документе (строка и столбец в единицах сервера, с 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct LPos {
    pub line: usize,
    pub col: usize,
}

/// Диапазон.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct LRange {
    pub start: LPos,
    pub end: LPos,
}

/// Диагностика.
#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostic {
    pub range: LRange,
    pub severity: Severity,
    pub message: String,
    /// Код (E0308) и источник (rustc, rust-analyzer).
    pub code: String,
    pub source: String,
}

/// Место в файле.
#[derive(Clone, Debug, PartialEq)]
pub struct Location {
    pub path: PathBuf,
    pub range: LRange,
}

/// Вариант дополнения.
#[derive(Clone, Debug, PartialEq)]
pub struct CompletionItem {
    pub label: String,
    /// Подробности (тип, сигнатура).
    pub detail: String,
    /// Вид: fn, struct, field… (для значка).
    pub kind: i64,
    /// Текст вставки (сниппеты уже развёрнуты в обычный текст).
    pub insert: String,
    /// Что заменить (если сервер указал `textEdit`).
    pub range: Option<LRange>,
    /// По чему фильтровать.
    pub filter: String,
    pub sort: String,
    /// Дополнительные правки при выборе (`additionalTextEdits`): например,
    /// `use` для элемента из другого крейта или модуля.
    pub edits: Vec<TextEdit>,
    /// Исходный вариант — для догрузки правок (`completionItem/resolve`),
    /// если сервер прислал их не сразу (есть `data`).
    pub resolve: Option<Json>,
}

/// Подсказка в тексте (inlay hint): позиция и надпись.
#[derive(Clone, Debug, PartialEq)]
pub struct InlayHint {
    pub pos: LPos,
    pub label: String,
}

/// Замена текста: диапазон и новый текст.
#[derive(Clone, Debug, PartialEq)]
pub struct TextEdit {
    pub range: LRange,
    pub text: String,
}

/// Быстрое исправление (code action) с готовыми правками по файлам.
#[derive(Clone, Debug, PartialEq)]
pub struct CodeAction {
    pub title: String,
    /// Вид: `quickfix`, `refactor.rewrite`…
    pub kind: String,
    /// Предпочтительное исправление (`isPreferred`).
    pub preferred: bool,
    pub edits: Vec<(PathBuf, Vec<TextEdit>)>,
}

/// Символ файла или проекта (`documentSymbol`, `workspace/symbol`).
#[derive(Clone, Debug, PartialEq)]
pub struct Symbol {
    pub name: String,
    /// Вид по-растовски: `fn`, `struct`, `mod`… (пусто — неизвестный).
    pub kind: &'static str,
    /// Где объявлен: `Parser`, `parser::tests` (пусто — верхний уровень).
    pub container: String,
    pub location: Location,
}

/// Вид символа LSP (`SymbolKind`) — словом Rust.
pub fn symbol_kind(k: i64) -> &'static str {
    match k {
        2..=4 => "mod",
        5 | 23 => "struct",
        6 | 12 => "fn",
        7 | 8 => "field",
        10 => "enum",
        11 => "trait",
        13 => "let",
        14 => "const",
        19 => "impl",
        22 => "variant",
        26 => "type",
        _ => "",
    }
}

/// Событие от сервера для среды.
#[derive(Clone, Debug, PartialEq)]
pub enum LspEvent {
    Hover {
        id: i64,
        text: String,
        markdown: bool,
    },
    /// Сервер готов (ответ на initialize).
    Ready {
        name: String,
    },
    Diagnostics {
        path: PathBuf,
        items: Vec<Diagnostic>,
    },
    Completion {
        id: i64,
        items: Vec<CompletionItem>,
        /// Список неполный (`isIncomplete`): при наборе запрашивать заново.
        incomplete: bool,
    },
    /// Догруженные правки выбранного варианта дополнения.
    CompletionResolved {
        id: i64,
        edits: Vec<TextEdit>,
    },
    Locations {
        id: i64,
        items: Vec<Location>,
    },
    InlayHints {
        id: i64,
        items: Vec<InlayHint>,
    },
    /// Быстрые исправления; действия без правок (только команды) отброшены.
    CodeActions {
        id: i64,
        items: Vec<CodeAction>,
    },
    /// Символы файла или проекта.
    Symbols {
        id: i64,
        items: Vec<Symbol>,
    },
    /// Правки переименования по файлам (пусто — переименовывать нечего).
    Rename {
        id: i64,
        edits: Vec<(PathBuf, Vec<TextEdit>)>,
    },
    /// Подсказка сигнатуры: подпись с выделенным «‹параметром›» (пусто — нет).
    Signature {
        id: i64,
        text: String,
    },
    /// Сервер просит заново запросить подсказки в тексте
    /// (`workspace/inlayHint/refresh`).
    RefreshHints,
    /// Ход длительной работы: заголовок, процент; `None` — закончено.
    Progress {
        title: String,
        percent: Option<i64>,
        done: bool,
    },
    /// Ошибка запроса.
    Error {
        id: i64,
        message: String,
    },
    /// Сообщение для пользователя (`window/showMessage`, `logMessage` ошибки).
    Message(String),
    /// Процесс сервера завершился.
    Exited,
}
