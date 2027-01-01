//! Переключатель открытых окон (Окно → Открытые окна, Alt+W).

use crate::i18n::tr;
use super::imports::*;
use crate::toolwins::{BuildWindow, DebugWindow, NotesWindow, SearchResultsWindow, TestResultsWindow};

/// Строка списка открытых файлов.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenFile {
    pub id: ViewId,
    /// Имя файла («Без имени» у нового файла).
    pub name: String,
    /// Путь от корня проекта; для файлов вне проекта — полный.
    pub path: String,
    /// Есть несохранённые правки.
    pub modified: bool,
}

impl OpenFile {
    /// Строка списка окон: имя, путь от корня проекта и отметка изменений.
    fn new(id: ViewId, path: &Path, base: Option<&Path>, modified: bool) -> Self {
        let (name, shown) = if path.as_os_str().is_empty() {
            (tr("Без имени", "Untitled").to_string(), String::new())
        } else {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string());
            let shown = base.and_then(|b| path.strip_prefix(b).ok()).unwrap_or(path);
            // Сборка по частям выравнивает разделители (`src/a.rs` на Windows).
            (name, shown.components().collect::<PathBuf>().display().to_string())
        };
        OpenFile { id, name, path: shown, modified }
    }
}

/// Отметка правок ставится в начале строки, чтобы оставаться видимой при обрезке списка.
pub fn open_file_rows(files: &[OpenFile]) -> Vec<String> {
    let name_w = files.iter().map(|f| f.name.chars().count()).max().unwrap_or(0);
    files
        .iter()
        .map(|f| {
            let mark = if f.modified { "*" } else { " " };
            let row = format!("{mark} {:<name_w$}  {}", f.name, f.path);
            row.trim_end().to_string()
        })
        .collect()
}

impl Ide {
    pub(in crate::ide) fn remember_editor(&mut self, app: &Program) {
        if let Some(id) = Self::current_window(app).filter(|id| app.find::<CodeWindow>(*id).is_some()) {
            self.last_editor = Some(id);
        }
    }

    pub(in crate::ide) fn focus_editor(&mut self, app: &mut Program) {
        let id = self.last_editor.filter(|id| app.find::<CodeWindow>(*id).is_some()).or_else(|| Self::windows::<CodeWindow>(app).last().copied());
        if let Some(id) = id {
            app.focus(id);
            self.last_editor = Some(id);
        }
    }

    /// Открытые файлы — как окна лежат на рабочем столе (верхнее первым),
    /// текущее окно в начале. Окна инструментов в список не попадают.
    pub fn open_files(&self, app: &Program) -> Vec<OpenFile> {
        self.switcher_rows(app, false)
    }

    fn switcher_rows(&self, app: &Program, include_tools: bool) -> Vec<OpenFile> {
        let base = self.base_dir();
        let mut files: Vec<OpenFile> = app
            .desktop()
            .group
            .children
            .iter()
            .rev()
            .filter_map(|c| {
                let id = c.vs().id;
                if let Some(w) = c.as_any().downcast_ref::<CodeWindow>() {
                    Some(OpenFile::new(id, &w.path(), base.as_deref(), w.editor().fe.editor.modified))
                } else if include_tools {
                    c.as_any()
                        .downcast_ref::<SearchResultsWindow>()
                        .map(|w| &w.win.title)
                        .or_else(|| c.as_any().downcast_ref::<NotesWindow>().map(|w| &w.win.title))
                        .or_else(|| c.as_any().downcast_ref::<BuildWindow>().map(|w| &w.win.title))
                        .or_else(|| c.as_any().downcast_ref::<TestResultsWindow>().map(|w| &w.win.title))
                        .or_else(|| c.as_any().downcast_ref::<DebugWindow>().map(|w| &w.win.title))
                        .map(|title| OpenFile { id, name: title.clone(), path: String::new(), modified: false })
                } else {
                    None
                }
            })
            .collect();
        if let Some(i) = Self::current_window(app).and_then(|cur| files.iter().position(|f| f.id == cur)) {
            let current = files.remove(i);
            files.insert(0, current);
        }
        files
    }

    /// Сразу выбрать предыдущее окно, если текущее есть в списке.
    pub(in crate::ide) fn goto_open_window(&mut self, app: &mut Program) {
        let files = self.switcher_rows(app, true);
        if files.is_empty() {
            Self::info_box(app, tr("\x03Открытых файлов нет.", "\x03No open windows."));
            return;
        }
        let current_listed = Self::current_window(app) == Some(files[0].id);
        let selected = if current_listed && files.len() > 1 { 1 } else { 0 };
        if let Some(i) = dialogs::choose_indexed(app, tr("Открытые окна", "Open Windows"), open_file_rows(&files), selected) {
            app.focus(files[i].id);
        }
    }
}

#[cfg(test)]
mod tests;
