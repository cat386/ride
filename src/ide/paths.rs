//! Сравнение путей и разбор путей из вывода cargo.

use std::path::{Path, PathBuf};

use crate::model::Project;

/// Один и тот же файл (с учётом относительных путей и регистра в Windows).
pub fn same_file(a: &Path, b: &Path) -> bool {
    if a.as_os_str().is_empty() || b.as_os_str().is_empty() {
        return false;
    }
    file_key(a) == file_key(b)
}

pub(super) fn file_key(path: &Path) -> PathBuf {
    let absolute = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    if cfg!(windows) {
        PathBuf::from(absolute.to_string_lossy().to_lowercase())
    } else {
        absolute
    }
}

/// Файл проекта RIDE в каталоге (`.ride/project.yaml`), если он есть.
pub(crate) fn find_project_file(dir: &Path) -> Option<PathBuf> {
    Some(Project::file_in(dir)).filter(|f| f.is_file())
}

/// Путь из сообщения cargo → абсолютный.
pub(crate) fn resolve(dir: &Path, f: &str) -> PathBuf {
    let p = PathBuf::from(f);
    if p.is_absolute() {
        p
    } else {
        dir.join(p)
    }
}
