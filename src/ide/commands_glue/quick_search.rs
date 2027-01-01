//! Источники быстрого поиска. Файлы читаются в фоне, символы приходят
//! от LSP в тот же диалог, в котором набирается запрос.

mod preview;

use crate::i18n::tr;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
        Arc,
    },
    time::{Duration, Instant},
};

use super::{imports::*, search::collect_files};
use crate::{
    dialogs::{self, PickItem, QuickSearch, SearchMode},
    ide::lsp_glue::{Srv, Wait},
    lsp::{LPos, Location, Symbol},
};

const SYMBOL_TIMEOUT: Duration = Duration::from_secs(8);
const QUERY_DELAY: Duration = Duration::from_millis(100);

enum Choice {
    File(PathBuf),
    Symbol(Srv, Location),
    Command(u16),
}

type Rows = Vec<(PickItem, Choice)>;
type SymbolKey = (Srv, i64);

struct Sources {
    dir: Option<PathBuf>,
    document: Option<(Srv, PathBuf, LPos)>,
    choices: [Vec<Choice>; 4],
    file_scan: Option<Receiver<Rows>>,
    cancel_scan: Arc<AtomicBool>,
    file_started: bool,
    doc_started: bool,
    pending_doc: Option<(SymbolKey, Instant)>,
    pending_project: Option<(SymbolKey, Instant)>,
    query: Option<String>,
    query_since: Instant,
    sent_query: Option<String>,
}

impl Sources {
    fn replace(&mut self, view: &mut QuickSearch, mode: SearchMode, rows: Rows, empty: &str, loading: bool) {
        let (items, choices) = rows.into_iter().unzip();
        self.choices[mode.index()] = choices;
        view.set_source(mode, items, empty, loading);
    }

    fn files(&mut self, view: &mut QuickSearch) {
        if view.mode == SearchMode::Files && !self.file_started {
            self.file_started = true;
            if let Some(dir) = self.dir.clone() {
                let (send, receive) = mpsc::channel();
                let cancel = self.cancel_scan.clone();
                let worker = std::thread::Builder::new().name("ride-quick-files".into()).spawn(move || {
                    let mut files = Vec::new();
                    let stop = || cancel.load(Ordering::Relaxed);
                    collect_files(&dir, &mut files, stop);
                    let rows = files
                        .into_iter()
                        .take_while(|_| !stop())
                        .map(|path| {
                            let label = path
                                .strip_prefix(&dir)
                                .unwrap_or(&path)
                                .components()
                                .map(|part| part.as_os_str().to_string_lossy())
                                .collect::<Vec<_>>()
                                .join("/");
                            let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
                            (PickItem::new(label, name), Choice::File(path))
                        })
                        .collect();
                    if !stop() {
                        let _ = send.send(rows);
                    }
                });
                match worker {
                    Ok(_) => self.file_scan = Some(receive),
                    Err(_) => self.replace(view, SearchMode::Files, Vec::new(), tr("Не удалось запустить поиск файлов.", "Couldn't start file search."), false),
                }
            } else {
                self.replace(view, SearchMode::Files, Vec::new(), tr("Откройте проект, чтобы искать файлы.", "Open a project to search for files."), false);
            }
        }
        let Some(scan) = &self.file_scan else { return };
        match scan.try_recv() {
            Ok(rows) => {
                self.file_scan = None;
                self.replace(view, SearchMode::Files, rows, tr("Файлы не найдены.", "No files found."), false);
            }
            Err(TryRecvError::Disconnected) => {
                self.file_scan = None;
                self.replace(view, SearchMode::Files, Vec::new(), tr("Поиск файлов прерван.", "File search interrupted."), false);
            }
            Err(TryRecvError::Empty) => {}
        }
    }

    fn symbols(&mut self, ide: &mut Ide, view: &mut QuickSearch) {
        if view.mode == SearchMode::FileSymbols && !self.doc_started {
            self.doc_started = true;
            let request = self.document.as_ref().and_then(|(srv, path, _)| {
                let client = ide.client_mut(*srv)?;
                Some((*srv, client.document_symbols(path)))
            });
            if let Some(key) = request {
                ide.lsp_state.wait.insert(key, Wait::Symbols);
                self.pending_doc = Some((key, Instant::now()));
            } else {
                self.replace(view, SearchMode::FileSymbols, Vec::new(), tr("Нужен открытый файл с сервером LSP.", "Open a file with an active language server."), false);
            }
        }

        let query = view.query(SearchMode::ProjectSymbols).trim().to_owned();
        if self.query.as_ref() != Some(&query) {
            self.query = Some(query.clone());
            self.query_since = Instant::now();
            if let Some((key, _)) = self.pending_project.take() {
                ide.cancel_quick_symbols(key);
            }
            self.sent_query = None;
        }
        if view.mode == SearchMode::ProjectSymbols
            && self.sent_query.as_ref() != Some(&query)
            && (query.is_empty() || view.accept_when_ready || self.query_since.elapsed() >= QUERY_DELAY)
        {
            self.sent_query = Some(query.clone());
            if query.is_empty() {
                self.replace(view, SearchMode::ProjectSymbols, Vec::new(), tr("Введите имя символа проекта.", "Enter a project symbol name."), false);
            } else if let Some(client) = ide.lsp.as_mut() {
                let key = (Srv::Rust, client.workspace_symbols(&query));
                ide.lsp_state.wait.insert(key, Wait::Symbols);
                self.pending_project = Some((key, Instant::now()));
                self.replace(view, SearchMode::ProjectSymbols, Vec::new(), tr("Поиск символов…", "Searching for symbols…"), true);
            } else {
                self.replace(view, SearchMode::ProjectSymbols, Vec::new(), tr("Сервер Rust LSP недоступен.", "The Rust language server is unavailable."), false);
            }
        }

        for (key, result) in std::mem::take(&mut ide.lsp_state.symbol_replies) {
            let mode = if self.pending_doc.is_some_and(|(id, _)| id == key) {
                self.pending_doc = None;
                SearchMode::FileSymbols
            } else if self.pending_project.is_some_and(|(id, _)| id == key) {
                self.pending_project = None;
                SearchMode::ProjectSymbols
            } else {
                continue;
            };
            match result {
                Ok(items) if mode == SearchMode::FileSymbols => {
                    let parents = items.iter().map(|item| item.parent).collect();
                    let active = self.document.as_ref().and_then(|(_, _, pos)| symbol_at(&items, *pos));
                    let (rows, choices) = items.into_iter().map(|item| {
                        let row = format!("{:<7} {}   :{}", item.kind, item.name, item.location.range.start.line + 1);
                        (PickItem::new(row, item.name), Choice::Symbol(key.0, item.location))
                    }).unzip();
                    self.choices[mode.index()] = choices;
                    view.set_outline(rows, parents, active);
                }
                Ok(items) => {
                    let rows = symbol_rows(key.0, items, self.dir.as_deref());
                    self.replace(view, mode, rows, tr("Символы не найдены.", "No symbols found."), false);
                }
                Err(error) => self.replace(view, mode, Vec::new(), &crate::ui_format!("Ошибка LSP: {error}", "LSP error: {error}"), false),
            }
        }

        for mode in [SearchMode::FileSymbols, SearchMode::ProjectSymbols] {
            let pending = if mode == SearchMode::FileSymbols { &mut self.pending_doc } else { &mut self.pending_project };
            if pending.is_some_and(|(key, since)| since.elapsed() >= SYMBOL_TIMEOUT || ide.client(key.0).is_none()) {
                let (key, _) = pending.take().unwrap();
                ide.cancel_quick_symbols(key);
                self.replace(view, mode, Vec::new(), tr("Нет ответа от сервера LSP.", "No response from the language server."), false);
            }
        }
    }
}

fn symbol_at(items: &[Symbol], pos: LPos) -> Option<usize> {
    let mut depths = Vec::with_capacity(items.len());
    let mut containing = None;
    let mut preceding = None;
    for (i, item) in items.iter().enumerate() {
        let depth = item.parent.map_or(0, |parent| depths[parent] + 1);
        depths.push(depth);
        let start = item.location.range.start;
        let body = item.body.unwrap_or(item.location.range);
        if body.start <= pos && pos < body.end {
            let key = (depth, start, i);
            containing = containing.max(Some(key));
        }
        if start <= pos {
            preceding = preceding.max(Some((start, i)));
        }
    }
    containing.map(|(_, _, i)| i).or_else(|| preceding.map(|(_, i)| i))
}

fn symbol_rows(srv: Srv, items: Vec<Symbol>, dir: Option<&Path>) -> Rows {
    items
        .into_iter()
        .map(|s| {
            let path = dir.and_then(|base| s.location.path.strip_prefix(base).ok()).unwrap_or(&s.location.path);
            let container = if s.container.is_empty() { String::new() } else { format!(" — {}", s.container) };
            let row = format!("{:<7} {}{}   {}:{}", s.kind, s.name, container, path.display(), s.location.range.start.line + 1);
            (PickItem::new(row, s.name), Choice::Symbol(srv, s.location))
        })
        .collect()
}

impl Drop for Sources {
    fn drop(&mut self) {
        self.cancel_scan.store(true, Ordering::Relaxed);
    }
}

impl Ide {
    fn cancel_quick_symbols(&mut self, key: SymbolKey) {
        self.lsp_state.wait.remove(&key);
        if let Some(client) = self.client_mut(key.0) {
            client.cancel_symbol_request(key.1);
        }
    }

    pub(in crate::ide) fn quick_search(&mut self, app: &mut Program, mode: SearchMode) {
        let editor_id = Self::current_window(app);
        let editor = editor_id.and_then(|id| app.find::<CodeWindow>(id));
        let word = editor.map(|w| w.editor().word_at_cursor().0).unwrap_or_default();
        let document = editor.and_then(|w| {
            let path = w.path();
            let srv = Srv::for_path(&path)?;
            let pos = self.lsp_pos(app, srv, editor_id?, w.editor().fe.editor.cursor());
            Some((srv, path, pos))
        });
        let from = editor.map(|w| {
            let at = w.editor().fe.editor.cursor();
            (w.path(), at.line + 1, at.col + 1)
        });
        self.sync_docs(app, true);
        let mut sources = Sources {
            dir: self.base_dir(),
            document,
            choices: Default::default(),
            file_scan: None,
            cancel_scan: Arc::default(),
            file_started: false,
            doc_started: false,
            pending_doc: None,
            pending_project: None,
            query: None,
            query_since: Instant::now(),
            sent_query: None,
        };
        let area = app.desktop().group.vs.extent();
        let mut view = QuickSearch::new(area, mode, &word, self.quick_preview);
        let commands = tvision::CommandPalette::collect(app)
            .into_iter()
            .filter(|cmd| cmd.command != cm::COMMAND_PALETTE)
            .map(|cmd| {
                let row = format!("{}   {}   {}", cmd.title, cmd.category, cmd.key);
                (PickItem::new(row, cmd.title), Choice::Command(cmd.command))
            })
            .collect();
        sources.replace(&mut view, SearchMode::Commands, commands, tr("Команды не найдены.", "No commands found."), false);
        sources.files(&mut view);
        sources.symbols(self, &mut view);

        let mut preview = preview::Preview::default();
        let mut deferred = Vec::new();
        let (command, view) = app.exec_dialog_idle(dialogs::flat(view), |app, id| {
            self.poll_lsp_events(app, Some(&mut deferred));
            let view = app.find_mut::<QuickSearch>(id)?;
            sources.files(view);
            sources.symbols(self, view);
            let selected = view.selected();
            let accept = view.accept_when_ready && selected.is_some();
            let choice = selected.filter(|_| view.previews_selection()).and_then(|index| sources.choices[view.mode.index()].get(index));
            preview.sync(app, id, choice);
            accept.then_some(cm::OK)
        });
        self.quick_preview = view.preview_enabled;
        drop(preview);
        for (key, _) in [sources.pending_doc.take(), sources.pending_project.take()].into_iter().flatten() {
            self.cancel_quick_symbols(key);
        }
        sources.cancel_scan.store(true, Ordering::Relaxed);
        self.lsp_state.symbol_replies.clear();
        for (srv, event) in deferred {
            if self.client(srv).is_some() {
                self.lsp_event(app, srv, event);
            }
        }
        app.put_event(Event::Broadcast(Message::new(CM_REFRESH)));
        if command != cm::OK {
            return;
        }
        let Some(choice) = view.selected().and_then(|index| sources.choices[view.mode.index()].get(index)) else { return };
        match choice {
            Choice::File(path) => {
                self.open_file(app, path, None);
            }
            Choice::Command(command) => app.put_event(Event::command_event(*command)),
            Choice::Symbol(srv, location) => {
                if let Some(from) = from {
                    self.lsp_state.nav.push(from);
                }
                self.open_location(app, *srv, location);
            }
        }
    }
}
