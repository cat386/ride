//! Связь среды с серверами LSP: rust-analyzer для файлов `.rs` и
//! crates-lsp (cargo LSP) для `.toml` — версии и features зависимостей
//! в Cargo.toml.
//!
//! Серверов два, каждый со своей кодировкой столбцов и своими номерами
//! запросов ([`Srv`]); какой из них отвечает за файл — решает расширение.
//!
//! Здесь — всё, что знает и о редакторах кода, и о сервере:
//! * синхронизация открытых файлов (`didOpen`, `didChange` с задержкой
//!   после набора, `didSave` после сохранения, `didClose`);
//! * диагностика: пометки на полосе номеров, подсветка мест в тексте,
//!   сообщение текущей строки в строке состояния, список по команде;
//! * дополнение (Ctrl+Space, а также само после `.` и `::`);
//! * переход к определению (F12), назад (Alt+←), поиск ссылок (Shift+F12);
//! * подсказки в тексте от сервера Cargo.toml (crates-lsp: «✓» или новая
//!   версия зависимости) — серым в конце строки;
//! * быстрые исправления (Alt+Enter, Ctrl+.) — список действий сервера
//!   для места под курсором и применение выбранной правки;
//! * ход индексации — в заголовке окна сообщений.
//!
//! Всё асинхронно: запрос уходит сразу, ответ разбирается в простое
//! ([`Ide::lsp_idle`]) — среда не замирает, пока сервер думает.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use tvision::{Point, Pos, ViewId};

use crate::lsp::{col_from_lsp, Diagnostic, Encoding, InlayHint, LPos, TextEdit};

/// Пауза после последней правки, через которую текст уходит серверу.
pub const CHANGE_DELAY: Duration = Duration::from_millis(300);

/// Состояние синхронизации одного документа.
#[derive(Default)]
pub struct DocSync {
    /// Что сервер знает о тексте.
    sent: String,
    /// Окно и ревизия последнего текста, сверенного с сервером.
    checked: Option<(ViewId, u64)>,
    fold_revision: Option<(ViewId, u64)>,
    /// Когда обнаружена ещё не сверенная ревизия.
    changed: Option<Instant>,
    /// Флаг «изменён» на прошлой проверке (true → false значит «сохранён»).
    modified: bool,
}

impl DocSync {
    fn update_text(&mut self, version: (ViewId, u64), now: Instant, flush: bool, read_text: impl FnOnce() -> String) -> Option<&str> {
        if self.checked == Some(version) {
            self.changed = None;
            return None;
        }
        let since = *self.changed.get_or_insert(now);
        if !flush && now.duration_since(since) < CHANGE_DELAY {
            return None;
        }
        let text = read_text();
        self.checked = Some(version);
        self.changed = None;
        if text == self.sent {
            return None;
        }
        self.sent = text;
        Some(&self.sent)
    }
}

/// Какой сервер отвечает за файл.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Srv {
    /// rust-analyzer: файлы `.rs`.
    Rust,
    /// crates-lsp (cargo LSP): файлы `.toml`, прежде всего Cargo.toml.
    Toml,
}

impl Srv {
    pub const ALL: [Srv; 2] = [Srv::Rust, Srv::Toml];

    /// Сервер для файла (по расширению); `None` — файл серверам не показывается.
    pub fn for_path(p: &Path) -> Option<Srv> {
        match p.extension().and_then(|x| x.to_str()) {
            Some("rs") => Some(Srv::Rust),
            Some("toml") => Some(Srv::Toml),
            _ => None,
        }
    }

    /// `languageId` документов.
    pub fn language(self) -> &'static str {
        match self {
            Srv::Rust => "rust",
            Srv::Toml => "toml",
        }
    }

    /// Название в сообщениях: «Сервер LSP …», «Сервер Cargo.toml …».
    pub fn title(self) -> &'static str {
        match self {
            Srv::Rust => "LSP",
            Srv::Toml => "Cargo.toml",
        }
    }
}

/// Чего ждём от сервера по номеру запроса.
#[derive(Clone, Debug)]
pub enum Wait {
    Hover {
        key: HoverKey,
    },
    /// Дополнение в окне `win`; позиция курсора на момент запроса.
    Completion {
        win: ViewId,
        at: Pos,
        /// Автопоказ при наборе: без сообщения «вариантов нет».
        quiet: bool,
    },
    /// Догрузка правок выбранного варианта дополнения (`use` …).
    Resolve {
        win: ViewId,
    },
    Definition {
        from: (PathBuf, usize, usize),
    },
    References {
        word: String,
    },
    /// Подсказки в тексте для файла.
    Hints {
        path: PathBuf,
    },
    Folds { win: ViewId, path: PathBuf, revision: u64 },
    /// Быстрые исправления.
    Actions,
    /// Символы файла или (`project`) проекта.
    Symbols,
    /// Переименование `from` → `to`.
    Rename {
        from: String,
        to: String,
    },
    /// Подсказка сигнатуры вызова со скобкой в столбце `open` строки `line`.
    Signature {
        win: ViewId,
        line: usize,
        open: usize,
    },
}

/// Показанная подсказка сигнатуры: пока курсор в тех же скобках.
#[derive(Clone, Debug)]
pub struct SignatureShown {
    win: ViewId,
    line: usize,
    open: usize,
    text: String,
}

/// Чем определяется всплывающая подсказка; изменение любого поля делает
/// её (и ожидаемый ответ сервера) устаревшей.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HoverKey {
    /// Поколение указателя мыши: растёт при каждой отмене подсказки.
    generation: u64,
    /// Окно кода.
    win: ViewId,
    /// Позиция в тексте под мышью.
    pos: Pos,
    /// Файл окна.
    path: PathBuf,
    /// Текст файла в момент запроса.
    text: String,
    /// Прокрутка редактора.
    scroll: Pos,
    scroll_x: i32,
    size: Point,
    /// Координаты мыши внутри редактора.
    local: Point,
}

type SymbolReply = ((Srv, i64), Result<Vec<crate::lsp::Symbol>, String>);

/// Всё, что среда держит для LSP.
#[derive(Default)]
pub struct LspState {
    /// Состояние мыши, общее с `HoverBackend`: позиция, задержка, видимая подсказка.
    pub pointer: crate::hover::SharedPointer,
    /// Для чего показана или запрошена подсказка (`None` — мышь не над текстом).
    hover_key: Option<HoverKey>,
    /// Запрос `hover` для текущего ключа уже отправлен.
    hover_requested: bool,
    /// Документы, открытые на серверах: что и когда отправлено.
    pub docs: HashMap<PathBuf, DocSync>,
    /// Последние диагностики по файлам (как прислал сервер).
    pub diags: HashMap<PathBuf, Vec<Diagnostic>>,
    /// Диагностики изменились — пора обновить пометки в окнах.
    pub diags_dirty: bool,
    /// Подсказки в тексте по файлам (от сервера Cargo.toml — crates-lsp).
    pub inlay: HashMap<PathBuf, Vec<InlayHint>>,
    /// Подсказки в тексте изменились — пора вывести их в окнах.
    pub inlay_dirty: bool,
    /// Файлы, для которых пора запросить подсказки заново.
    pub inlay_want: HashSet<PathBuf>,
    /// Ожидаемые ответы: (сервер, номер запроса).
    pub wait: HashMap<(Srv, i64), Wait>,
    pub(in crate::ide) symbol_replies: Vec<SymbolReply>,
    /// Откуда уходили переходом к определению (для Alt+←).
    pub nav: Vec<(PathBuf, usize, usize)>,
    /// Ход индексации («Indexing 40%»), пусто — сервер свободен.
    pub status: String,
    /// Имя сервера из ответа initialize.
    pub name: String,
    /// Имя сервера TOML (crates-lsp) из ответа initialize.
    pub toml_name: String,
    /// Сообщение диагностики текущей строки — для строки состояния.
    pub hint: Rc<RefCell<String>>,
    /// Запуск не удался — не пытаться снова до перезапуска вручную.
    pub failed: bool,
    /// То же для сервера TOML.
    pub toml_failed: bool,
    /// Участник workspace активного редактора (для перезапуска LSP).
    member_dir: Option<PathBuf>,
    /// Подсказка сигнатуры для строки состояния.
    signature: Option<SignatureShown>,
}

mod actions;
mod completion;
mod diagnostics;
mod events;
mod hints;
mod hover;
mod idle;
mod imports;
mod navigation;
mod refactor;
mod server;
mod sync;
mod target;

/// Применить правки к тексту редактора. Диапазоны — в единицах сервера
/// (`enc`) относительно исходного текста, поэтому правки идут с конца к
/// началу: более ранние позиции от поздних правок не сдвигаются. Курсор
/// остаётся на своём месте в тексте (сдвигается вместе с ним, если правка
/// выше — например, добавленный `use`).
pub fn apply_text_edits(e: &mut tvision::Editor, edits: &[TextEdit], enc: Encoding) {
    let mut list: Vec<&TextEdit> = edits.iter().collect();
    list.sort_by_key(|t| std::cmp::Reverse(t.range.start));
    let to_pos = |e: &tvision::Editor, p: LPos| {
        let n = e.line_count();
        if p.line >= n {
            let last = n.saturating_sub(1);
            return Pos::new(last, e.line(last).chars().count());
        }
        Pos::new(p.line, col_from_lsp(&e.line(p.line), p.col, enc))
    };
    let mut cur = e.cursor();
    for t in list {
        let a = to_pos(e, t.range.start);
        let b = to_pos(e, t.range.end).max(a);
        e.set_select(a, b);
        e.insert_text(&t.text, false);
        // Правка до курсора — курсор едет вместе с текстом.
        if b <= cur {
            let nl = t.text.matches('\n').count();
            let last_len = t.text.rsplit('\n').next().map(|l| l.chars().count()).unwrap_or(0);
            cur = if b.line == cur.line {
                let col = if nl == 0 { a.col + last_len } else { last_len };
                Pos::new(a.line + nl, col + (cur.col - b.col))
            } else {
                Pos::new(cur.line + nl - (b.line - a.line), cur.col)
            };
        }
    }
    e.set_select(cur, cur);
    e.track_cursor(false);
}
