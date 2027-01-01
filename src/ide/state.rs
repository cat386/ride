//! Состояние среды [`Ide`].

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use tvision::{HelpFile, ViewId};

use crate::dialogs::Config;
use crate::lsp::LspClient;
use crate::model::Project;
use crate::runner::Job;
use crate::toolwins::{MsgEntry, MsgKind};

use super::git_glue;
use super::lsp_glue::LspState;

/// Обработчик среды.
pub struct Ide {
    pub(super) start_page: Option<ViewId>,
    /// Открытый проект (`None` — стартовая страница или пустая среда).
    pub project: Option<Project>,
    /// Настройки среды (`ride.json`).
    pub cfg: Config,
    /// Идущая или последняя фоновая задача cargo.
    pub job: Option<Job>,
    pub debug_window: Option<ViewId>,
    pub(super) debug_session: Option<crate::dap::Session>,
    pub(super) debug_status: String,
    pub(super) metadata: super::metadata::Metadata,
    pub(super) launch: Option<super::build_glue::Launch>,
    pub(super) build_window: Option<ViewId>,
    pub(super) build_progress: Option<crate::toolwins::BuildProgress>,
    /// Ускоряет опрос терминала, пока остались необработанные строки сборки.
    pub(super) job_output_timer: Option<tvision::TimerId>,
    pub(super) git: git_glue::State,
    /// Справка: тема «Клавиши» собирается из [`crate::ui_commands`].
    pub help: Rc<HelpFile>,
    /// Тестовый режим: не сохранять настройки, не запускать программу в терминале.
    pub headless: bool,
    /// Окно «Проект» (дерево файлов).
    pub project_win: Option<ViewId>,
    /// Окно «Сообщения».
    pub messages: Option<ViewId>,
    /// Окно «Результаты поиска».
    pub search_results: Option<ViewId>,
    pub(super) notes_window: Option<ViewId>,
    pub(super) search_entries: Rc<[MsgEntry]>,
    pub(super) search_captions: Option<(crate::textsearch::SearchOptions, usize, usize)>,
    pub(super) last_editor: Option<ViewId>,
    pub test_results: Option<ViewId>,
    pub(super) test_run: Option<crate::testresults::TestRun>,
    /// Окно «Ошибки и предупреждения».
    pub problems: Option<ViewId>,
    /// Замечания с местом из вывода последней сборки.
    pub(super) build_diags: Vec<MsgEntry>,
    /// Пора пересобрать список окна ошибок.
    pub(super) problems_dirty: bool,
    /// Пометки ошибок последней сборки по файлам.
    pub(super) marks: HashMap<PathBuf, Vec<(usize, MsgKind)>>,
    pub(super) win_no: i16,
    pub(super) tree_dirty: bool,
    pub(super) layout_state: super::windows_glue::LayoutState,
    /// Последняя ошибка (в тестовом режиме ошибки не показываются окном).
    pub last_error: Option<String>,
    /// Сервер LSP (rust-analyzer) открытого проекта.
    pub lsp: Option<LspClient>,
    /// Словарь проекта для дополнения без сервера: (когда собран, каталог, слова).
    pub words_cache: Option<(std::time::Instant, PathBuf, std::collections::BTreeMap<String, i64>)>,
    /// Сервер LSP для `.toml` (crates-lsp: версии и features зависимостей в Cargo.toml).
    pub lsp_toml: Option<LspClient>,
    /// Состояние обмена с серверами LSP: запросы, ожидания, флаги обновления.
    pub lsp_state: LspState,
    /// Когда открытые файлы последний раз сверялись с диском.
    pub(super) disk_checked: Option<std::time::Instant>,
    /// Последний запуск тестов (аргументы после `cargo test`, подпись) — для
    /// «Повторить тесты».
    pub(super) last_test: Option<(Vec<String>, String)>,
    /// Итоги идущего запуска тестов (`None` — идёт не `cargo test`).
    pub(super) test_counts: Option<crate::toolwins::TestCounts>,
    /// Окно кода → (число строк, строка курсора) на прошлой проверке: по
    /// изменению числа строк сдвигаются точки останова.
    pub(super) bp_track: HashMap<ViewId, (usize, usize)>,
    /// Последний запрос «Найти / Заменить в файлах».
    pub(super) last_search: crate::textsearch::SearchOptions,
    pub(super) quick_preview: bool,
    /// Фоновый поиск текущего проекта.
    pub(super) notes_task: Option<super::commands_glue::NotesTask>,
    pub(super) search: Option<super::commands_glue::SearchTask>,
}

impl Ide {
    /// Среда без проекта с настройками `cfg`. `headless` — тестовый режим без
    /// терминала и записи настроек.
    pub fn new(cfg: Config, headless: bool) -> Self {
        tvision::locale::set_language(cfg.language);
        let help = super::help::load();
        Ide {
            start_page: None,
            project: None,
            cfg,
            job: None,
            debug_window: None,
            debug_session: None,
            debug_status: String::new(),
            metadata: Default::default(),
            launch: None,
            build_window: None,
            build_progress: None,
            job_output_timer: None,
            git: git_glue::State::default(),
            help,
            headless,
            project_win: None,
            messages: None,
            search_results: None,
            notes_window: None,
            search_entries: Rc::default(),
            search_captions: None,
            last_editor: None,
            test_results: None,
            test_run: None,
            problems: None,
            build_diags: Vec::new(),
            problems_dirty: true,
            marks: HashMap::new(),
            win_no: 0,
            tree_dirty: false,
            layout_state: Default::default(),
            last_error: None,
            lsp: None,
            lsp_toml: None,
            words_cache: None,
            lsp_state: LspState::default(),
            disk_checked: None,
            last_test: None,
            test_counts: None,
            bp_track: HashMap::new(),
            last_search: Default::default(),
            quick_preview: false,
            search: None,
            notes_task: None,
        }
    }
}
