//! Список пометок в комментариях файлов проекта.

use crate::i18n::tr;
use std::{
    borrow::Cow,
    collections::BTreeMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
        Arc,
    },
};

use super::imports::*;
use crate::{
    comments::{self, Kind},
    fileio::FileWalk,
    highlight::{highlight_line, Lang, State},
    ide::paths::file_key,
    toolwins::NotesWindow,
};

struct Note {
    line: usize,
    column: usize,
    kind: Kind,
    snippet: String,
}

fn notes_in(text: &str, lang: Lang, stop: impl Fn() -> bool) -> Vec<Note> {
    let mut notes = Vec::new();
    let mut state = State::Normal;
    for (line, row) in text.lines().enumerate().take_while(|_| !stop()) {
        let chars: Vec<_> = row.chars().collect();
        let before = state;
        let classes = highlight_line(&chars, &mut state, lang);
        for span in comments::spans(&chars, &classes, lang, before) {
            let comment = &chars[span.clone()];
            for (offset, kind) in comments::markers(comment) {
                let snippet: String = comment.iter().collect();
                notes.push(Note { line: line + 1, column: span.start + offset.start + 1, kind, snippet: snippet.trim().to_owned() });
            }
        }
    }
    notes
}

pub(in crate::ide) struct NotesTask {
    window: tvision::ViewId,
    receive: Receiver<Vec<(PathBuf, Note)>>,
    cancelled: Arc<AtomicBool>,
}

impl Drop for NotesTask {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

fn collect(root: &Path, buffers: Vec<(PathBuf, String)>, cancelled: &AtomicBool) -> Vec<(PathBuf, Note)> {
    let stop = || cancelled.load(Ordering::Relaxed);
    let mut paths = Vec::new();
    FileWalk { skip_dirs: &[".git", ".ride", "target"], ignore_extension_case: true, ..FileWalk::new(comments::EXTENSIONS) }
        .collect_until(root, &mut paths, stop);
    if stop() {
        return Vec::new();
    }
    let mut files: BTreeMap<_, _> = paths.into_iter().map(|path| (file_key(&path), (path, None))).collect();
    let key_root = file_key(root);
    for (path, text) in buffers {
        let key = file_key(&path);
        if let Some((_, buffer)) = files.get_mut(&key) {
            *buffer = Some(text);
        } else if key.starts_with(&key_root) {
            files.insert(key, (path, Some(text)));
        }
    }
    let mut results = Vec::new();
    for (path, buffer) in files.into_values() {
        if stop() {
            break;
        }
        let bytes;
        let text = if let Some(text) = buffer {
            Cow::Owned(text)
        } else {
            let Ok(file) = std::fs::read(&path) else { continue };
            bytes = file;
            // Используем то же декодирование и те же столбцы, что и при открытии файла.
            let body = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
            String::from_utf8_lossy(body)
        };
        let lang = Lang::from_path(&path);
        results.extend(notes_in(&text, lang, stop).into_iter().map(|note| (path.clone(), note)));
    }
    results
}

impl Ide {
    pub(super) fn project_notes(&mut self, app: &mut Program) {
        let Some(project) = &self.project else { return };
        let root = project.dir.clone();
        let window = self.notes_window.filter(|id| app.find::<NotesWindow>(*id).is_some()).unwrap_or_else(|| {
            let id = dialogs::insert(app, NotesWindow::new(self.result_bounds(app)));
            self.notes_window = Some(id);
            id
        });
        app.focus(window);
        let buffers = Self::windows::<CodeWindow>(app)
            .into_iter()
            .filter_map(|id| app.find::<CodeWindow>(id))
            .filter_map(|window| {
                let path = window.path();
                (Lang::from_path(&path) != Lang::Plain).then(|| (path, window.editor().fe.editor.text()))
            })
            .collect();
        let (send, receive) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let stop = cancelled.clone();
        let proxy = app.event_proxy();
        let worker = std::thread::Builder::new().name("ride-project-notes".into()).spawn(move || {
            let notes = collect(&root, buffers, &stop);
            if !stop.load(Ordering::Relaxed) && send.send(notes).is_ok() {
                let _ = proxy.send(Event::command_event(CM_PROJECT_NOTES_READY));
            }
        });
        self.notes_task = match worker {
            Ok(_) => Some(NotesTask { window, receive, cancelled }),
            Err(error) => {
                if let Some(view) = app.find_mut::<NotesWindow>(window) {
                    view.set_status(&crate::ui_format!("Не удалось прочитать пометки проекта: {error}", "Couldn't read project markers: {error}"));
                }
                None
            }
        };
    }

    pub(in crate::ide) fn poll_project_notes(&mut self, app: &mut Program) {
        if app.modal_top().is_some() {
            return;
        }
        let Some(task) = &self.notes_task else { return };
        let id = task.window;
        if app.find::<NotesWindow>(id).is_none() {
            self.notes_task = None;
            return;
        }
        let result = task.receive.try_recv();
        if matches!(result, Err(TryRecvError::Empty)) {
            return;
        }
        self.notes_task = None;
        let (Some(project), Some(window)) = (&self.project, app.find_mut::<NotesWindow>(id)) else { return };
        let Ok(notes) = result else {
            window.set_status(tr("Не удалось прочитать пометки проекта", "Couldn't read project markers"));
            app.request_redraw();
            return;
        };
        let (labels, locations) = notes
            .into_iter()
            .map(|(path, note)| {
                let label = path.strip_prefix(&project.dir).unwrap_or(&path).display();
                let text = format!("{}  {label}:{}:{}  {}", note.kind.label(), note.line, note.column, note.snippet);
                (text, (path, note.line, note.column))
            })
            .unzip();
        window.set_results(labels, locations);
        app.put_event(Event::Broadcast(Message::new(CM_REFRESH)));
        app.request_redraw();
    }

    pub(super) fn goto_project_note(&mut self, app: &mut Program, list: tvision::ViewId) {
        let Some((path, line, column)) = self
            .notes_window
            .and_then(|id| app.find::<NotesWindow>(id))
            .filter(|window| window.list_id == list)
            .and_then(NotesWindow::selected)
            .cloned()
        else {
            return;
        };
        self.open_file(app, &path, Some((line, column)));
    }
}
