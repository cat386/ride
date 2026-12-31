//! Поиск текста по файлам проекта.

use crate::i18n::tr;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;

use super::imports::*;
use crate::fileio::FileWalk;
use crate::ide::paths::file_key;
use crate::textsearch::{self, SearchOptions};
use crate::toolwins::SearchResultsWindow;
use tvision::View;

struct Replacement {
    path: PathBuf,
    text: String,
    open: Option<tvision::ViewId>,
}

struct SearchResult {
    messages: Vec<MsgEntry>,
    shown: Vec<String>,
    found: Vec<Replacement>,
    matches: usize,
    matching_files: usize,
}

pub(in crate::ide) struct SearchTask {
    dir: PathBuf,
    options: SearchOptions,
    replace: bool,
    receive: Receiver<SearchResult>,
    cancelled: Arc<AtomicBool>,
}

impl Drop for SearchTask {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

fn search_heading(o: &SearchOptions, replace: bool) -> String {
    let mut how = Vec::new();
    if o.case {
        how.push(tr("с учётом регистра", "match case"));
    }
    if o.whole {
        how.push(tr("целые слова", "whole words"));
    }
    if !o.mask.is_empty() {
        how.push(&o.mask);
    }
    let how = if how.is_empty() { String::new() } else { format!(" ({})", how.join(", ")) };
    let title = if replace { tr("Замена", "Replace") } else { tr("Поиск", "Search") };
    format!("— {title} «{}»{how}", o.text)
}

fn search_summary(matches: usize, matching_files: usize) -> String {
    crate::ui_format!("— Найдено: {matches} в файлах: {matching_files}", "— Found: {matches} in {matching_files} files")
}

fn search_project(dir: &Path, o: &SearchOptions, replace: bool, snapshots: Vec<Replacement>, cancelled: &AtomicBool) -> Option<SearchResult> {
    let stop = || cancelled.load(Ordering::Relaxed);
    let mut files = Vec::new();
    search_files().collect_until(dir, &mut files, stop);
    let mut buffers = HashMap::new();
    // Снапшоты открытых редакторов обязательны для поиска замены: содержимое
    // на диске может устареть до сохранения и не совпадать с видимым текстом.
    for snapshot in snapshots {
        if stop() {
            return None;
        }
        buffers.entry(file_key(&snapshot.path)).or_insert(snapshot);
    }
    let mut messages = vec![MsgEntry { text: search_heading(o, replace), kind: MsgKind::Info, loc: None }];
    let mut found = Vec::new();
    let (mut matches, mut matching_files) = (0, 0);
    for path in files {
        if stop() {
            return None;
        }
        let name = path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
        if !textsearch::mask_matches(&o.mask, &name) {
            continue;
        }
        let snapshot = if buffers.is_empty() { None } else { buffers.get(&file_key(&path)) };
        let (text, open) = match snapshot {
            Some(snapshot) => (Cow::Borrowed(snapshot.text.as_str()), snapshot.open),
            None => match std::fs::read_to_string(&path) {
                Ok(text) => (Cow::Owned(text), None),
                Err(_) => continue,
            },
        };
        let rel = path.strip_prefix(dir).unwrap_or(&path).display().to_string();
        let before = matches;
        for (line, text) in text.lines().enumerate() {
            if stop() {
                return None;
            }
            for (col, _) in textsearch::find_in_line(text, o) {
                if stop() {
                    return None;
                }
                let col = text[..col].chars().count() + 1;
                let loc = Some((rel.clone(), line + 1, col));
                if !replace && matches == before {
                    messages.push(MsgEntry { text: rel.clone(), kind: MsgKind::Found, loc: loc.clone() });
                }
                let text =
                    if replace { format!("{}:{}:{col}: {}", rel, line + 1, text.trim()) } else { format!("  {}:{col}  {}", line + 1, text.trim()) };
                messages.push(MsgEntry { text, kind: MsgKind::Found, loc });
                matches += 1;
            }
        }
        if matches != before {
            matching_files += 1;
            if replace {
                found.push(Replacement { path, text: text.into_owned(), open });
            }
        }
    }
    messages.push(MsgEntry { text: search_summary(matches, matching_files), kind: MsgKind::Info, loc: None });
    let shown = messages.iter().take_while(|_| !stop()).map(|entry| if replace { entry.display_text() } else { entry.text.clone() }).collect();
    (!stop()).then_some(SearchResult { messages, shown, found, matches, matching_files })
}

impl Ide {
    fn start_file_search(&mut self, app: &mut Program, dir: PathBuf, options: SearchOptions, replace: bool) {
        let snapshots = Self::windows::<CodeWindow>(app)
            .into_iter()
            .filter_map(|id| app.find::<CodeWindow>(id).map(|w| (id, w)))
            .filter_map(|(id, w)| {
                let path = w.path();
                (!path.as_os_str().is_empty()).then(|| Replacement { path, text: w.editor().fe.editor.text(), open: Some(id) })
            })
            .collect();
        let (send, receive) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let stop = cancelled.clone();
        let (root, query) = (dir.clone(), options.clone());
        let proxy = app.event_proxy();
        let language = tvision::locale::language();
        let worker = std::thread::Builder::new().name("ride-file-search".into()).spawn(move || {
            tvision::locale::set_language(language);
            if let Some(result) = search_project(&root, &query, replace, snapshots, &stop) {
                if send.send(result).is_ok() {
                    let _ = proxy.send(Event::command_event(CM_SEARCH_READY));
                }
            }
        });
        match worker {
            Ok(_) => {
                self.search = Some(SearchTask { dir, options, replace, receive, cancelled });
                app.enable_command(CM_CANCEL_SEARCH);
                if replace {
                    self.msgs(app).clear();
                } else {
                    self.search_entries = Default::default();
                self.search_captions = None;
                    self.show_search_status(app, tr("Поиск в файлах…", "Searching files…"));
                }
                self.say_localized(app, crate::ui_variants!("— Поиск в файлах… Код → Остановить поиск", "— Searching files… Code → Stop search"));
            }
            Err(e) => self.say_localized(app, crate::ui_variants!("Не удалось запустить поиск: {e}", "Couldn't start search: {e}")),
        }
    }

    pub(super) fn cancel_file_search(&mut self, app: &mut Program) {
        if let Some(task) = self.search.take() {
            if !task.replace {
                self.show_search_status(app, tr("Поиск остановлен.", "Search stopped."));
            }
            self.say_localized(app, crate::ui_variants!("— Поиск остановлен.", "— Search stopped."));
        }
    }

    fn show_search_status(&self, app: &mut Program, text: &str) {
        if let Some(window) = self.search_results.and_then(|id| app.find_mut::<SearchResultsWindow>(id)) {
            window.set_results(self.search_entries.clone(), vec![text.into()]);
            app.request_redraw();
        }
    }

    pub(in crate::ide) fn poll_search(&mut self, app: &mut Program) {
        let Some(task) = &self.search else { return };
        let result = match task.receive.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                if !task.replace {
                    self.show_search_status(app, tr("Фоновый поиск прерван.", "Background search interrupted."));
                }
                self.search = None;
                self.say_localized(app, crate::ui_variants!("— Фоновый поиск прерван.", "— Background search interrupted."));
                return;
            }
        };
        let task = self.search.take().unwrap();
        if self.base_dir().as_ref() != Some(&task.dir) {
            return;
        }
        if !task.replace {
            self.search_entries = result.messages.into();
            self.search_captions = Some((task.options.clone(), result.matches, result.matching_files));
            let id = self.ensure_search_results(app);
            if let Some(window) = app.find_mut::<SearchResultsWindow>(id) {
                window.set_results(self.search_entries.clone(), result.shown);
            }
            self.relabel_search_results(app);
            app.notify(
                tvision::ToastLevel::Info,
                tr("Поиск", "Search"),
                &crate::ui_format!("Совпадений: {} · Ctrl+Alt+4 — результаты", "Matches: {} · Ctrl+Alt+4 — results", result.matches),
            );
            app.request_redraw();
            return;
        }
        self.msgs(app).append_prepared(result.messages, result.shown);
        app.request_redraw();
        if !result.found.is_empty() {
            if let Some(id) = self.messages {
                app.focus(id);
            }
            self.confirm_replace(app, &task.options, result.found, result.matches);
        }
    }

    fn ensure_search_results(&mut self, app: &mut Program) -> tvision::ViewId {
        if let Some(id) = self.search_results.filter(|id| Self::alive(app, Some(*id))) {
            return id;
        }
        let current = Self::current_window(app);
        let id = dialogs::insert(app, SearchResultsWindow::new(self.result_bounds(app)));
        self.search_results = Some(id);
        if let Some(current) = current {
            app.focus(current);
        }
        id
    }

    pub(super) fn show_search_results(&mut self, app: &mut Program) {
        if self.project.is_none() {
            return;
        }
        let existing = Self::alive(app, self.search_results);
        let id = self.ensure_search_results(app);
        if !existing {
            let shown = if self.search_entries.is_empty() {
                let message = if self.search.as_ref().is_some_and(|task| !task.replace) {
                    tr("Поиск в файлах…", "Searching files…")
                } else {
                    tr("Запустите «Найти в файлах» из меню «Код».", "Choose Find in Files from the Code menu.")
                };
                vec![message.into()]
            } else {
                self.search_entries.iter().map(|entry| entry.text.clone()).collect()
            };
            if let Some(window) = app.find_mut::<SearchResultsWindow>(id) {
                window.set_results(self.search_entries.clone(), shown);
            }
        }
        self.relabel_search_results(app);
        app.focus(id);
    }

    pub(in crate::ide) fn relabel_search_results(&self, app: &mut Program) {
        let Some(window) = self.search_results.and_then(|id| app.find_mut::<SearchResultsWindow>(id)) else { return };
        let captions = self.search_captions.as_ref().map(|(options, matches, files)| {
            (search_heading(options, false), search_summary(*matches, *files))
        });
        window.relabel_results(captions);
    }

    pub(super) fn goto_search_result(&mut self, app: &mut Program, list: tvision::ViewId) {
        let Some(dir) = self.base_dir() else { return };
        let Some((file, line, col)) = self
            .search_results
            .and_then(|id| app.find::<SearchResultsWindow>(id))
            .filter(|window| window.list_id == list)
            .and_then(SearchResultsWindow::selected)
            .cloned()
        else {
            return;
        };
        self.open_file(app, &dir.join(file), Some((line, col)));
    }

    /// Код → Найти в файлах: текст, маска файлов, регистр, целые слова.
    pub(in crate::ide::commands_glue) fn find_in_files(&mut self, app: &mut Program) {
        let Some(dir) = self.base_dir() else { return };
        let (cmd, d) = dialogs::exec(app, dialogs::search_files_dialog(&self.last_search, false));
        if cmd != cm::OK {
            return;
        }
        let o = SearchOptions { replace: self.last_search.replace.clone(), ..dialogs::read_search_options(&d.get_data(), false) };
        if o.text.is_empty() {
            return;
        }
        self.last_search = o.clone();
        self.start_file_search(app, dir, o, false);
    }

    /// Код → Заменить в файлах: найденное — в сообщениях (предпросмотр),
    /// после подтверждения открытые файлы меняются в редакторе (Ctrl+Z),
    /// остальные — на диске.
    pub(in crate::ide::commands_glue) fn replace_in_files(&mut self, app: &mut Program) {
        let Some(dir) = self.base_dir() else { return };
        let (cmd, d) = dialogs::exec(app, dialogs::search_files_dialog(&self.last_search, true));
        if cmd != cm::OK {
            return;
        }
        let o = dialogs::read_search_options(&d.get_data(), true);
        if o.text.is_empty() {
            return;
        }
        self.last_search = o.clone();
        self.start_file_search(app, dir, o, true);
    }

    fn confirm_replace(&mut self, app: &mut Program, o: &SearchOptions, found: Vec<Replacement>, n: usize) {
        let question = crate::ui_format!(
            "Заменить вхождений: {n} в файлах: {} на «{}»?\n\nОткрытые файлы меняются в редакторе (Ctrl+Z отменит), остальные записываются на диск.", "Replace {n} matches in {} files with “{}”?\n\nOpen files are changed in the editor (Ctrl+Z to undo). Other files are saved to disk.",
            found.len(),
            o.replace
        );
        let flags = tvision::mf::CONFIRMATION | tvision::mf::YES_BUTTON | tvision::mf::NO_BUTTON;
        let mut dialog = dialogs::build_message_box(tvision::Rect::new(0, 0, 64, 12), &question, flags);
        // Фоновый поиск может закончиться, пока пользователь печатает.
        // Enter по умолчанию отменяет замену.
        let mut no = None;
        for view in &mut dialog.win.group.children {
            if let Some(button) = view.as_any_mut().downcast_mut::<tvision::Button>() {
                let cancel = button.command == cm::NO;
                button.am_default = cancel;
                button.flags = if cancel { tvision::bf::DEFAULT } else { tvision::bf::NORMAL };
                if cancel {
                    no = Some(button.vs.id);
                }
            }
        }
        if let Some(id) = no {
            dialog.select(id);
        }
        if dialogs::exec(app, dialog).0 != cm::YES {
            return self.say_localized(app, crate::ui_variants!("— Замена отменена.", "— Replacement canceled."));
        }
        // Открытые файлы меняются в редакторе (правку можно отменить Ctrl+Z,
        // сохранение — за пользователем), закрытые — атомарной записью на диск.
        let open_now: HashSet<_> = Self::windows::<CodeWindow>(app)
            .into_iter()
            .filter_map(|id| app.find::<CodeWindow>(id).map(CodeWindow::path))
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| file_key(&p))
            .collect();
        let (mut in_editor, mut on_disk, mut replaced, mut errors) = (0, 0, 0, Vec::new());
        for f in &found {
            let (text, count) = textsearch::replace_in_text(&f.text, o);
            match f.open {
                Some(id) => {
                    let Some(w) = app.find_mut::<CodeWindow>(id) else {
                        errors.push(crate::ui_format!("{}: окно закрыто, замена пропущена", "{}: window closed; replacement skipped", f.path.display()));
                        continue;
                    };
                    if !crate::ide::same_file(&w.path(), &f.path) || w.editor().fe.editor.text() != f.text {
                        errors.push(crate::ui_format!("{}: документ изменился после предпросмотра, замена пропущена", "{}: document changed after preview; replacement skipped", f.path.display()));
                        continue;
                    }
                    w.editor_mut().replace_text(&text);
                    in_editor += 1;
                    replaced += count;
                }
                None if !open_now.is_empty() && open_now.contains(&file_key(&f.path)) => {
                    errors.push(crate::ui_format!("{}: файл открыт после запуска поиска, замена пропущена", "{}: file opened after search began; replacement skipped", f.path.display()));
                }
                None => match crate::fileio::write_atomic_if_unchanged(&f.path, &text, &f.text) {
                    Ok(()) => {
                        on_disk += 1;
                        replaced += count;
                    }
                    Err(e) => errors.push(format!("{}: {e}", f.path.display())),
                },
            }
        }
        for e in &errors {
            self.say(app, e);
        }
        // Текст правился не из события: CM_REFRESH обновит полосы прокрутки,
        // индикаторы и доступность команд.
        app.put_event(Event::Broadcast(Message::new(CM_REFRESH)));
        self.say_localized(app, crate::ui_variants!("— Заменено: {replaced}; файлов в редакторе: {in_editor} (не сохранены — Shift+F2), на диске: {on_disk}.", "— Replaced: {replaced}; {in_editor} files in editors (unsaved — Shift+F2), {on_disk} on disk."));
    }
}

/// Текстовые файлы проекта для поиска и перехода: без `target` и скрытых
/// каталогов, не глубже 8 уровней.
pub(super) fn collect_files(dir: &Path, out: &mut Vec<PathBuf>, stop: impl Fn() -> bool) {
    search_files().collect_until(dir, out, stop);
}

fn search_files() -> FileWalk<'static> {
    FileWalk { skip_dirs: &["target"], skip_hidden_dirs: true, max_depth: 8, ..FileWalk::new(&["rs", "toml", "md", "txt", "yaml", "yml", "json"]) }
}
