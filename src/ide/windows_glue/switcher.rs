//! Переключатель открытых файлов (Окно → Открытые окна, Alt+W): список
//! окон редакторов кода, Enter — перейти к выбранному.

use super::imports::*;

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
            ("Без имени".to_string(), String::new())
        } else {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string());
            let shown = base.and_then(|b| path.strip_prefix(b).ok()).unwrap_or(path);
            // Сборка по частям выравнивает разделители (`src/a.rs` на Windows).
            (name, shown.components().collect::<PathBuf>().display().to_string())
        };
        OpenFile { id, name, path: shown, modified }
    }
}

/// Строки списка с выровненными столбцами: имя, путь, `*`.
pub fn open_file_rows(files: &[OpenFile]) -> Vec<String> {
    let width = |s: &str| s.chars().count();
    let name_w = files.iter().map(|f| width(&f.name)).max().unwrap_or(0);
    let path_w = files.iter().map(|f| width(&f.path)).max().unwrap_or(0);
    files
        .iter()
        .map(|f| {
            let mark = if f.modified { "*" } else { " " };
            let row = format!("{:<nw$}  {:<pw$}  {mark}", f.name, f.path, nw = name_w, pw = path_w);
            row.trim_end().to_string()
        })
        .collect()
}

impl Ide {
    /// Открытые файлы — как окна лежат на рабочем столе (верхнее первым),
    /// текущее окно в начале. Окна инструментов в список не попадают.
    pub fn open_files(&self, app: &Program) -> Vec<OpenFile> {
        let base = self.base_dir();
        let mut files: Vec<OpenFile> = app
            .desktop()
            .group
            .children
            .iter()
            .rev()
            .filter_map(|c| {
                let id = c.vs().id;
                c.as_any().downcast_ref::<CodeWindow>().map(|w| OpenFile::new(id, &w.path(), base.as_deref(), w.editor().fe.editor.modified))
            })
            .collect();
        if let Some(i) = Self::current_window(app).and_then(|cur| files.iter().position(|f| f.id == cur)) {
            let current = files.remove(i);
            files.insert(0, current);
        }
        files
    }

    /// Окно-список открытых файлов. Сразу выбрано предыдущее окно (вторая
    /// строка), если текущее — файл; иначе — первое.
    pub(in crate::ide) fn goto_open_window(&mut self, app: &mut Program) {
        let files = self.open_files(app);
        if files.is_empty() {
            Self::info_box(app, "\x03Открытых файлов нет.");
            return;
        }
        let current_is_file = Self::current_window(app) == Some(files[0].id);
        let selected = if current_is_file && files.len() > 1 { 1 } else { 0 };
        if let Some(i) = dialogs::choose_indexed(app, "Открытые окна", open_file_rows(&files), selected) {
            app.focus(files[i].id);
        }
    }
}

#[cfg(test)]
mod tests;
