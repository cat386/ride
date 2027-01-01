//! Данные LSP, с которыми работает среда: позиции, диагностика,
//! дополнение, символы, правки, события клиента.

use std::path::PathBuf;

use crate::json::Json;

/// Важность диагностики.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// Ошибка: код не соберётся.
    Error = 1,
    /// Предупреждение.
    Warning = 2,
    /// Сведения.
    Info = 3,
    /// Подсказка (обычно — предложение улучшить код).
    Hint = 4,
}

/// Позиция в документе (строка и столбец в единицах сервера, с 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct LPos {
    /// Строка, с 0.
    pub line: usize,
    /// Столбец в единицах, о которых договорились с сервером (UTF-16 или UTF-32).
    pub col: usize,
}

/// Диапазон.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct LRange {
    /// Начало (включительно).
    pub start: LPos,
    /// Конец (не включительно).
    pub end: LPos,
}

/// Диагностика.
#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostic {
    /// Где замечание.
    pub range: LRange,
    /// Важность.
    pub severity: Severity,
    /// Текст сообщения, как прислал сервер.
    pub message: String,
    /// Код (E0308) и источник (rustc, rust-analyzer).
    pub code: String,
    /// Кто прислал: `rustc`, `rust-analyzer`, `clippy`…
    pub source: String,
}

/// Место в файле.
#[derive(Clone, Debug, PartialEq)]
pub struct Location {
    /// Абсолютный путь к файлу.
    pub path: PathBuf,
    /// Диапазон в файле.
    pub range: LRange,
}

/// Вариант дополнения.
#[derive(Clone, Debug, PartialEq)]
pub struct CompletionItem {
    /// Надпись в списке.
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
    /// Ключ сортировки (`sortText`; пусто — по надписи).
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
    /// Где показывать: позиция в строке.
    pub pos: LPos,
    /// Текст подсказки (`: i32`, `name:` и т. п.).
    pub label: String,
}

/// Замена текста: диапазон и новый текст.
#[derive(Clone, Debug, PartialEq)]
pub struct TextEdit {
    /// Что заменить.
    pub range: LRange,
    /// Новый текст (пустой — удалить диапазон).
    pub text: String,
}

/// Быстрое исправление (code action) с готовыми правками по файлам.
#[derive(Clone, Debug, PartialEq)]
pub struct CodeAction {
    /// Подпись в списке исправлений.
    pub title: String,
    /// Вид: `quickfix`, `refactor.rewrite`…
    pub kind: String,
    /// Предпочтительное исправление (`isPreferred`).
    pub preferred: bool,
    /// Правки по файлам: путь и замены в нём.
    pub edits: Vec<(PathBuf, Vec<TextEdit>)>,
}

/// Символ файла или проекта (`documentSymbol`, `workspace/symbol`).
#[derive(Clone, Debug, PartialEq)]
pub struct Symbol {
    /// Имя символа.
    pub name: String,
    /// Вид по-растовски: `fn`, `struct`, `mod`… (пусто — неизвестный).
    pub kind: &'static str,
    /// Где объявлен: `Parser`, `parser::tests` (пусто — верхний уровень).
    pub container: String,
    /// Где объявлен.
    pub location: Location,
    /// Полный диапазон объявления, включая тело, если сервер прислал его.
    pub(crate) body: Option<LRange>,
    /// Индекс родителя в ответе, развёрнутом в порядке обхода дерева.
    pub(crate) parent: Option<usize>,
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
    /// Ответ на `textDocument/hover`.
    Hover {
        /// Номер запроса.
        id: i64,
        /// Текст подсказки.
        text: String,
        /// Текст — Markdown (иначе выводится буквально).
        markdown: bool,
    },
    /// Сервер готов (ответ на initialize).
    Ready {
        /// Имя и версия сервера.
        name: String,
    },
    /// Диагностика файла (`publishDiagnostics`): заменяет прежнюю для этого файла.
    Diagnostics {
        /// Файл.
        path: PathBuf,
        /// Все замечания файла (пусто — замечаний нет).
        items: Vec<Diagnostic>,
    },
    /// Варианты дополнения.
    Completion {
        /// Номер запроса.
        id: i64,
        /// Варианты.
        items: Vec<CompletionItem>,
        /// Список неполный (`isIncomplete`): при наборе запрашивать заново.
        incomplete: bool,
    },
    /// Догруженные правки выбранного варианта дополнения.
    CompletionResolved {
        /// Номер запроса.
        id: i64,
        /// Дополнительные правки (`additionalTextEdits`).
        edits: Vec<TextEdit>,
    },
    /// Места: определение или ссылки.
    Locations {
        /// Номер запроса.
        id: i64,
        /// Найденные места.
        items: Vec<Location>,
    },
    /// Подсказки в тексте для файла.
    InlayHints {
        /// Номер запроса.
        id: i64,
        /// Подсказки.
        items: Vec<InlayHint>,
    },
    /// Диапазоны сворачивания, границы с нуля и включительно.
    FoldingRanges { id: i64, ranges: Vec<(usize, usize)> },
    /// Быстрые исправления; действия без правок (только команды) отброшены.
    CodeActions {
        /// Номер запроса.
        id: i64,
        /// Исправления с правками.
        items: Vec<CodeAction>,
    },
    /// Символы файла или проекта.
    Symbols {
        /// Номер запроса.
        id: i64,
        /// Найденные символы.
        items: Vec<Symbol>,
    },
    /// Правки переименования по файлам (пусто — переименовывать нечего).
    Rename {
        /// Номер запроса.
        id: i64,
        /// Правки по файлам.
        edits: Vec<(PathBuf, Vec<TextEdit>)>,
    },
    /// Подсказка сигнатуры: подпись с выделенным «‹параметром›» (пусто — нет).
    Signature {
        /// Номер запроса.
        id: i64,
        /// Подпись с выделенным параметром.
        text: String,
    },
    /// Сервер просит заново запросить подсказки в тексте
    /// (`workspace/inlayHint/refresh`).
    RefreshHints,
    /// Ход длительной работы: заголовок, процент; `None` — закончено.
    Progress {
        /// Что делает сервер («Indexing», «Loading»…).
        title: String,
        /// Процент выполнения, если сервер его сообщает.
        percent: Option<i64>,
        /// Работа закончена.
        done: bool,
    },
    /// Ошибка запроса.
    Error {
        /// Номер запроса.
        id: i64,
        /// Текст ошибки от сервера.
        message: String,
    },
    /// Сообщение для пользователя (`window/showMessage`, `logMessage` ошибки).
    Message(String),
    /// Процесс сервера завершился.
    Exited,
}
