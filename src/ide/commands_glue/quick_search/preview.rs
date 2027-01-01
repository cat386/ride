use super::*;
use crate::dialogs::PREVIEW_LINES;
use std::{
    fs,
    io::{BufRead, BufReader, Read},
};
use tvision::ViewId;

#[derive(Clone, PartialEq, Eq)]
struct Target {
    path: PathBuf,
    line: Option<usize>,
}

impl Target {
    fn first(&self) -> usize {
        self.line.map_or(0, |line| line.saturating_sub(2))
    }

    fn row(&self, line: usize, text: &str, tab_width: usize) -> String {
        let marker = if self.line == Some(line) { '›' } else { ' ' };
        let mut text: String = text.chars().take(240).collect();
        text = text.replace('\t', &" ".repeat(tab_width));
        format!("{marker} {:>4}  {}", line + 1, crate::dap::safe_text(&text))
    }

    fn buffer(&self, app: &Program) -> Option<Vec<String>> {
        let view = app
            .desktop()
            .group
            .children
            .iter()
            .filter_map(|child| child.as_any().downcast_ref::<CodeWindow>())
            .find(|window| {
                let path = window.path();
                path == self.path || crate::ide::same_file(&path, &self.path)
            })?;
        let editor = &view.editor().fe.editor;
        let first = self.first().min(editor.line_count().saturating_sub(1));
        Some(
            (first..editor.line_count())
                .take(PREVIEW_LINES)
                .map(|line| {
                    self.row(line, &editor.line(line), editor.tab_width())
                })
                .collect(),
        )
    }

    fn disk(&self, cancel: &AtomicBool) -> Option<Vec<String>> {
        if !fs::metadata(&self.path).ok()?.is_file() {
            return None;
        }
        let mut input = BufReader::new(fs::File::open(&self.path).ok()?);
        let first = self.first();
        for _ in 0..first {
            if cancel.load(Ordering::Relaxed)
                || input.skip_until(b'\n').ok()? == 0
            {
                return None;
            }
        }
        let mut lines = Vec::new();
        for line in first..first + PREVIEW_LINES {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let mut bytes = Vec::new();
            if input.by_ref().take(4096).read_until(b'\n', &mut bytes).ok()?
                == 0
            {
                break;
            }
            if bytes.contains(&0) {
                return None;
            }
            if !bytes.ends_with(b"\n") {
                input.skip_until(b'\n').ok()?;
            }
            let text = String::from_utf8_lossy(&bytes);
            lines.push(self.row(line, text.trim_end_matches(['\r', '\n']), 4));
        }
        Some(lines)
    }
}

struct ReadRequest {
    receiver: Receiver<Option<Vec<String>>>,
    cancel: Arc<AtomicBool>,
}

impl Drop for ReadRequest {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub(super) struct Preview {
    target: Option<Target>,
    pending: Option<ReadRequest>,
    loaded: bool,
}

impl Preview {
    pub(super) fn sync(
        &mut self,
        app: &mut Program,
        id: ViewId,
        choice: Option<&Choice>,
    ) {
        let target = match choice {
            Some(Choice::File(path)) => {
                Some(Target { path: path.clone(), line: None })
            }
            Some(Choice::Symbol(_, location)) => Some(Target {
                path: location.path.clone(),
                line: Some(location.range.start.line),
            }),
            _ => None,
        };
        if target != self.target {
            self.target = target;
            self.loaded = false;
            if let Some(request) = &self.pending {
                request.cancel.store(true, Ordering::Relaxed);
            }
            let text = if self.target.is_some() {
                tr("Загрузка…", "Loading…")
            } else {
                tr("Нет выбранного результата", "No result selected")
            };
            Self::show(app, id, text, Vec::new());
            if let Some(lines) =
                self.target.as_ref().and_then(|target| target.buffer(app))
            {
                self.finish(app, id, Some(lines));
            }
        } else if self.target.is_none() {
            Self::show(
                app,
                id,
                tr("Нет выбранного результата", "No result selected"),
                Vec::new(),
            );
        }

        if let Some(request) = &self.pending {
            let reply = match request.receiver.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Disconnected) => None,
                Err(TryRecvError::Empty) => return,
            };
            if !request.cancel.load(Ordering::Relaxed) {
                self.finish(app, id, reply);
            }
            self.pending = None;
        }
        if let Some(target) = self.target.clone().filter(|_| !self.loaded) {
            let (send, receiver) = mpsc::channel();
            let cancel = Arc::new(AtomicBool::new(false));
            let worker_cancel = cancel.clone();
            let worker = std::thread::Builder::new()
                .name("ride-quick-preview".into())
                .spawn(move || {
                    let _ = send.send(target.disk(&worker_cancel));
                });
            if worker.is_ok() {
                self.pending = Some(ReadRequest { receiver, cancel });
            } else {
                self.finish(app, id, None);
            }
        }
    }

    fn finish(
        &mut self,
        app: &mut Program,
        id: ViewId,
        result: Option<Vec<String>>,
    ) {
        self.loaded = true;
        match result {
            Some(lines) if !lines.is_empty() => {
                Self::show(app, id, tr("Предпросмотр", "Preview"), lines)
            }
            Some(_) => {
                Self::show(app, id, tr("Пустой файл", "Empty file"), Vec::new())
            }
            None => Self::show(
                app,
                id,
                tr("Предпросмотр недоступен", "Preview unavailable"),
                Vec::new(),
            ),
        }
    }

    fn show(
        app: &mut Program,
        id: ViewId,
        heading: &str,
        mut lines: Vec<String>,
    ) {
        lines.insert(0, format!("─ {heading} ─"));
        if app
            .find_mut::<QuickSearch>(id)
            .is_some_and(|view| view.set_preview(lines))
        {
            app.request_redraw();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use tvision::{kb, platform::HeadlessBackend, Rect};

    #[test]
    fn quick_search_preview_discards_a_late_reply_at_80x24() {
        let mut backend = HeadlessBackend::new(80, 24);
        backend.esc_budget = 0;
        let mut app = Program::new(Box::new(backend), None, None);
        let dialog = QuickSearch::new(
            Rect::new(0, 0, 80, 24),
            SearchMode::Files,
            "",
            true,
        );
        let cancel = Arc::new(AtomicBool::new(false));
        let (send, receiver) = mpsc::channel();
        send.send(Some(vec!["STALE_PREVIEW_TOKEN".into()])).unwrap();
        let mut preview = Preview {
            target: Some(Target { path: "old-selection".into(), line: None }),
            pending: Some(ReadRequest { receiver, cancel: cancel.clone() }),
            loaded: false,
        };
        let choice = Choice::File(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"),
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        let (command, _) = app.exec_dialog_idle(dialog, |app, id| {
            preview.sync(app, id, Some(&choice));
            app.redraw();
            let screen = app.screen_text();
            assert!(!screen.contains("STALE_PREVIEW_TOKEN"), "{screen}");
            assert!(cancel.load(Ordering::Relaxed));
            if screen.contains("ride-ide") {
                app.put_event(Event::KeyDown(kb::key(tvision::Key::Esc)));
            }
            assert!(Instant::now() < deadline, "{screen}");
            None
        });
        assert_eq!(command, cm::CANCEL);
    }
}
