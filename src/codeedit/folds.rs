use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
        Arc,
    },
    time::{Duration, Instant},
};

use tvision::Editor;

use crate::{
    comments,
    highlight::{highlight_line, Class, Lang, State},
    model::FoldAnchor,
};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Block {
    start: usize,
    end: usize,
}

impl Block {
    fn hides(self, line: usize) -> bool {
        self.start < line && line <= self.end
    }

    fn anchor(self, editor: &Editor) -> FoldAnchor {
        (
            editor.line(self.start).trim().into(),
            editor.line(self.end).trim().into(),
        )
    }
}

const BACKGROUND_LINES: usize = 2_000;
const EDIT_DELAY: Duration = Duration::from_millis(120);

struct ScanJob {
    result: Receiver<Vec<Block>>,
    cancel: Arc<AtomicBool>,
}

impl Drop for ScanJob {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub(super) struct Folds {
    revision: Option<(u64, Lang)>,
    scan_due: Option<Instant>,
    scan_job: Option<ScanJob>,
    local: Vec<Block>,
    server: Vec<Block>,
    blocks: Vec<Block>,
    closed: BTreeMap<usize, FoldAnchor>,
    waiting: BTreeSet<FoldAnchor>,
    hidden: Vec<Block>,
    // Include ranges that arrive later for this same text revision.
    pub(super) close_new: bool,
    pub dirty: bool,
}

impl Folds {
    pub fn ensure(&mut self, editor: &Editor, lang: Lang) {
        let revision = (editor.revision(), lang);
        if self.revision == Some(revision) {
            return;
        }
        self.revision = Some(revision);
        self.close_new = false;
        self.scan_job = None;
        self.scan_due = None;
        self.local.clear();
        if matches!(lang, Lang::Rust | Lang::Json | Lang::Toml) {
            if editor.line_count() < BACKGROUND_LINES {
                self.local = scan(
                    (0..editor.line_count()).map(|line| editor.line(line)),
                    lang,
                    || false,
                );
            } else {
                self.scan_due = Some(Instant::now() + EDIT_DELAY);
            }
        }
        self.server.clear();
        self.waiting.extend(std::mem::take(&mut self.closed).into_values());
        self.rebuild(editor);
    }

    pub fn poll(&mut self, editor: &Editor, lang: Lang) -> bool {
        self.ensure(editor, lang);
        if let Some(job) = &self.scan_job {
            match job.result.try_recv() {
                Ok(blocks) => {
                    self.scan_job = None;
                    self.local = blocks;
                    self.rebuild(editor);
                    return true;
                }
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => self.scan_job = None,
            }
        }
        if self.scan_due.is_some_and(|due| Instant::now() >= due) {
            self.scan_due = None;
            let text = editor.text();
            let (send, result) = mpsc::channel();
            let cancel = Arc::new(AtomicBool::new(false));
            let worker_cancel = cancel.clone();
            if std::thread::Builder::new()
                .name("ride-folding".into())
                .spawn(move || {
                    let blocks = scan(text.split('\n'), lang, || {
                        worker_cancel.load(Ordering::Relaxed)
                    });
                    let _ = send.send(blocks);
                })
                .is_ok()
            {
                self.scan_job = Some(ScanJob { result, cancel });
            }
        }
        false
    }

    pub fn set_server(&mut self, editor: &Editor, ranges: Vec<(usize, usize)>) {
        self.server = ranges
            .into_iter()
            .filter(|&(start, end)| start < end && end < editor.line_count())
            .map(|(start, end)| Block { start, end })
            .collect();
        // For the same header prefer the server's range. Preserve a fold toggled
        // while this response was in flight, since its text revision is the same.
        let previous = std::mem::take(&mut self.closed);
        self.rebuild(editor);
        for start in previous.into_keys() {
            if let Some(block) = self.block(start) {
                self.closed.insert(start, block.anchor(editor));
            }
        }
        self.update_hidden();
    }

    fn rebuild(&mut self, editor: &Editor) {
        self.blocks.clear();
        self.blocks.extend_from_slice(&self.server);
        self.blocks.extend_from_slice(&self.local);
        self.blocks.sort_by_key(|b| b.start);
        self.blocks.dedup_by_key(|b| b.start);
        self.restore_waiting(editor);
        if self.close_new {
            self.close_known(editor);
        }
        self.update_hidden();
    }

    fn restore_waiting(&mut self, editor: &Editor) {
        if self.waiting.is_empty() {
            return;
        }
        let mut matches = BTreeMap::new();
        for block in &self.blocks {
            let key = block.anchor(editor);
            if self.waiting.contains(&key) {
                matches
                    .entry(key)
                    .and_modify(|entry| *entry = None)
                    .or_insert(Some(block.start));
            }
        }
        for (anchor, index) in matches {
            if let Some(index) = index {
                self.waiting.remove(&anchor);
                self.closed.insert(index, anchor);
            }
        }
    }

    pub fn restore(&mut self, editor: &Editor, anchors: Vec<FoldAnchor>) {
        self.waiting.extend(anchors);
        self.restore_waiting(editor);
        self.update_hidden();
    }

    pub fn saved(&self) -> Vec<FoldAnchor> {
        self.closed
            .values()
            .chain(&self.waiting)
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    fn update_hidden(&mut self) {
        self.hidden.clear();
        for &start in self.closed.keys() {
            let Ok(index) =
                self.blocks.binary_search_by_key(&start, |b| b.start)
            else {
                continue;
            };
            let block = self.blocks[index];
            if let Some(last) =
                self.hidden.last_mut().filter(|last| last.hides(start))
            {
                last.end = last.end.max(block.end);
            } else {
                self.hidden.push(block);
            }
        }
    }

    fn block(&self, line: usize) -> Option<Block> {
        self.blocks
            .binary_search_by_key(&line, |b| b.start)
            .ok()
            .map(|i| self.blocks[i])
    }

    pub fn mark(&self, line: usize) -> Option<char> {
        self.block(line).map(|_| {
            if self.closed.contains_key(&line) {
                '+'
            } else {
                '−'
            }
        })
    }

    pub fn header(&self, line: usize) -> usize {
        let i = self.hidden.partition_point(|b| b.start < line);
        self.hidden[..i]
            .last()
            .filter(|b| b.hides(line))
            .map_or(line, |b| b.start)
    }

    pub fn next(&self, line: usize) -> usize {
        match self.hidden.binary_search_by_key(&line, |b| b.start) {
            Ok(i) => self.hidden[i].end + 1,
            Err(_) => line + 1,
        }
    }

    fn close_known(&mut self, editor: &Editor) -> bool {
        let previous = self.closed.len();
        for block in &self.blocks {
            self.closed
                .entry(block.start)
                .or_insert_with(|| block.anchor(editor));
        }
        let changed = self.closed.len() != previous;
        self.dirty |= changed;
        changed
    }

    pub fn set_all(&mut self, editor: &Editor, close: bool) -> bool {
        self.close_new = close;
        let changed = if close {
            self.close_known(editor)
        } else {
            let changed = !self.closed.is_empty() || !self.waiting.is_empty();
            self.closed.clear();
            self.waiting.clear();
            changed
        };
        self.dirty |= changed;
        if changed {
            self.update_hidden();
        }
        changed
    }

    pub fn toggle(
        &mut self,
        editor: &Editor,
        line: usize,
        nearest: bool,
    ) -> bool {
        let block = self.block(line).or_else(|| {
            nearest
                .then(|| {
                    self.blocks.iter().rev().find(|b| b.hides(line)).copied()
                })
                .flatten()
        });
        let Some(block) = block else { return false };
        self.close_new = false;
        if self.closed.remove(&block.start).is_none() {
            let anchor = block.anchor(editor);
            self.waiting.remove(&anchor);
            self.closed.insert(block.start, anchor);
        }
        self.dirty = true;
        self.update_hidden();
        true
    }

    pub fn reveal(&mut self, line: usize) {
        if self.header(line) == line {
            return;
        }
        self.close_new = false;
        let blocks = &self.blocks;
        self.closed.retain(|&start, _| {
            blocks
                .binary_search_by_key(&start, |b| b.start)
                .is_ok_and(|i| !blocks[i].hides(line))
        });
        self.dirty = true;
        self.update_hidden();
    }
}

fn scan<S: AsRef<str>>(
    lines: impl Iterator<Item = S>,
    lang: Lang,
    cancelled: impl Fn() -> bool,
) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut stack = Vec::new();
    let mut state = State::Normal;
    let mut block_comment = None;
    let mut line_comments = None;
    let mut line_count = 0;
    for (line, text) in lines.enumerate() {
        if cancelled() {
            return Vec::new();
        }
        line_count = line + 1;
        let text = text.as_ref();
        let chars: Vec<_> = text.chars().collect();
        let before = state;
        let classes = highlight_line(&chars, &mut state, lang);
        if lang == Lang::Rust {
            let comment_line = !matches!(before, State::Block(_))
                && text.trim_start().starts_with("//")
                && classes
                    .iter()
                    .zip(&chars)
                    .find(|(_, c)| !c.is_whitespace())
                    .is_some_and(|(class, _)| *class == Class::Comment);
            if comment_line {
                line_comments.get_or_insert(line);
            } else if let Some(start) =
                line_comments.take().filter(|&start| start + 1 < line)
            {
                blocks.push(Block { start, end: line - 1 });
            }
            for span in comments::spans(&chars, &classes, lang, before) {
                if chars[span.clone()].starts_with(&['/', '*']) {
                    block_comment.get_or_insert(line);
                }
                if chars[span.clone()].ends_with(&['*', '/'])
                    && (span.end < chars.len()
                        || !matches!(state, State::Block(_)))
                {
                    if let Some(start) =
                        block_comment.take().filter(|&start| start < line)
                    {
                        blocks.push(Block { start, end: line });
                    }
                }
            }
        }
        for (col, (&ch, class)) in chars.iter().zip(classes).enumerate() {
            if matches!(class, Class::Str | Class::Comment) {
                continue;
            }
            match ch {
                '{' => stack.push((line, '}')),
                '[' => stack.push((line, ']')),
                '(' => stack.push((line, ')')),
                '}' | ']' | ')'
                    if stack.last().is_some_and(|&(_, close)| close == ch) =>
                {
                    let (start, _) = stack.pop().unwrap();
                    // Keep a line containing the next declaration/branch visible.
                    let end = if chars[col + 1..].iter().all(|c| {
                        c.is_whitespace()
                            || matches!(c, ';' | ',' | ')' | ']' | '}')
                    }) {
                        line
                    } else {
                        line.saturating_sub(1)
                    };
                    if start < end {
                        blocks.push(Block { start, end });
                    }
                }
                _ => {}
            }
        }
    }
    if let Some(start) = line_comments.filter(|&start| start + 1 < line_count) {
        blocks.push(Block { start, end: line_count - 1 });
    }
    blocks.sort_by_key(|b| (b.start, std::cmp::Reverse(b.end)));
    blocks
}
