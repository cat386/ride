//! Поиск текста по файлам проекта.

use super::imports::*;
use crate::fileio::FileWalk;
use crate::textsearch::{self, SearchOptions};
use tvision::View;

/// Найденное в одном файле: путь, текст (из редактора, если файл открыт) и
/// совпадения — (номер строки с 0, столбец в символах с 0, строка).
struct FileHits {
    path: PathBuf,
    text: String,
    open: Option<tvision::ViewId>,
    hits: Vec<(usize, usize, String)>,
}

impl Ide {
    /// Файлы проекта по маске с совпадениями; открытые в редакторе ищутся
    /// в их текущем (возможно, несохранённом) тексте.
    fn search_project(&self, app: &Program, dir: &Path, o: &SearchOptions) -> Vec<FileHits> {
        let mut files = Vec::new();
        collect_files(dir, &mut files);
        let mut out = Vec::new();
        for f in files {
            let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if !textsearch::mask_matches(&o.mask, &name) {
                continue;
            }
            let open = Self::windows::<CodeWindow>(app)
                .into_iter()
                .find(|&id| app.find::<CodeWindow>(id).is_some_and(|w| crate::ide::same_file(&w.path(), &f)));
            let text = match open.and_then(|id| app.find::<CodeWindow>(id)) {
                Some(w) => w.editor().fe.editor.text(),
                None => match std::fs::read_to_string(&f) {
                    Ok(t) => t,
                    Err(_) => continue,
                },
            };
            let hits: Vec<(usize, usize, String)> = text
                .lines()
                .enumerate()
                .flat_map(|(i, line)| {
                    textsearch::find_in_line(line, o).into_iter().map(move |(a, _)| (i, line[..a].chars().count(), line.to_string()))
                })
                .collect();
            if !hits.is_empty() {
                out.push(FileHits { path: f, text, open, hits });
            }
        }
        out
    }

    /// Найденное — в окно сообщений (Enter или F8 — к месту).
    fn show_hits(&mut self, app: &mut Program, dir: &Path, found: &[FileHits], o: &SearchOptions, title: &str) {
        self.msgs(app).clear();
        let mut how = Vec::new();
        if o.case {
            how.push("с учётом регистра".to_string());
        }
        if o.whole {
            how.push("целые слова".to_string());
        }
        if !o.mask.is_empty() {
            how.push(o.mask.clone());
        }
        let how = if how.is_empty() { String::new() } else { format!(" ({})", how.join(", ")) };
        self.say(app, &format!("— {title} «{}»{how}", o.text));
        for f in found {
            let rel = f.path.strip_prefix(dir).unwrap_or(&f.path).display().to_string();
            for (line, col, text) in &f.hits {
                self.msgs(app).push(MsgEntry {
                    text: format!("{}:{}:{}: {}", rel, line + 1, col + 1, text.trim()),
                    kind: MsgKind::Found,
                    loc: Some((rel.clone(), line + 1, col + 1)),
                });
            }
        }
        let n: usize = found.iter().map(|f| f.hits.len()).sum();
        self.say(app, &format!("— Найдено: {n} в файлах: {}", found.len()));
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
        let found = self.search_project(app, &dir, &o);
        self.show_hits(app, &dir, &found, &o, "Поиск");
        if let Some(id) = self.messages {
            app.focus(id);
        }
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
        // Сначала показать все найденные места — пользователь видит, что именно
        // заменится, до вопроса.
        let found = self.search_project(app, &dir, &o);
        self.show_hits(app, &dir, &found, &o, "Замена");
        if let Some(id) = self.messages {
            app.focus(id);
        }
        let n: usize = found.iter().map(|f| f.hits.len()).sum();
        if n == 0 {
            return;
        }
        let question = format!(
            "Заменить вхождений: {n} в файлах: {} на «{}»?\n\nОткрытые файлы меняются в редакторе (Ctrl+Z отменит), остальные записываются на диск.",
            found.len(),
            o.replace
        );
        let flags = tvision::mf::CONFIRMATION | tvision::mf::YES_BUTTON | tvision::mf::NO_BUTTON;
        if dialogs::message_box_rect(app, tvision::Rect::new(0, 0, 64, 12), &question, flags, true) != cm::YES {
            return self.say(app, "— Замена отменена.");
        }
        // Открытые файлы меняются в редакторе (правку можно отменить Ctrl+Z,
        // сохранение — за пользователем), закрытые — атомарной записью на диск.
        let (mut in_editor, mut on_disk, mut replaced, mut errors) = (0, 0, 0, Vec::new());
        for f in &found {
            let (text, count) = textsearch::replace_in_text(&f.text, &o);
            match f.open {
                Some(id) => {
                    let Some(w) = app.find_mut::<CodeWindow>(id) else {
                        errors.push(format!("{}: окно закрыто, замена пропущена", f.path.display()));
                        continue;
                    };
                    if !crate::ide::same_file(&w.path(), &f.path) || w.editor().fe.editor.text() != f.text {
                        errors.push(format!("{}: документ изменился после предпросмотра, замена пропущена", f.path.display()));
                        continue;
                    }
                    w.editor_mut().replace_text(&text);
                    in_editor += 1;
                    replaced += count;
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
        self.say(app, &format!("— Заменено: {replaced}; файлов в редакторе: {in_editor} (не сохранены — Shift+F2), на диске: {on_disk}."));
    }
}

/// Текстовые файлы проекта для поиска и перехода: без `target` и скрытых
/// каталогов, не глубже 8 уровней.
pub(in crate::ide) fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    FileWalk { skip_dirs: &["target"], skip_hidden_dirs: true, max_depth: 8, ..FileWalk::new(&["rs", "toml", "md", "txt", "yaml", "yml", "json"]) }
        .collect(dir, out);
}

impl Ide {
    /// Перейти к файлу проекта: список с фильтром по набору (имя файла
    /// важнее пути), Enter — открыть в редакторе.
    pub(in crate::ide::commands_glue) fn goto_file(&mut self, app: &mut Program) {
        let Some(dir) = self.base_dir() else { return };
        let mut files = Vec::new();
        collect_files(&dir, &mut files);
        let items: Vec<dialogs::PickItem> = files
            .iter()
            .map(|f| {
                let rel = f.strip_prefix(&dir).unwrap_or(f).display().to_string();
                let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                dialogs::PickItem::new(rel, name)
            })
            .collect();
        let Some(i) = dialogs::quick_pick(app, "Перейти к файлу", items, "") else { return };
        if let Some(id) = self.open_file(app, &files[i], None) {
            app.focus(id);
        }
    }
}
