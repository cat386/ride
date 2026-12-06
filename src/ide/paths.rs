//! Сравнение путей и разбор путей из вывода cargo.

use std::path::{Path, PathBuf};

use crate::model::Project;

/// Один и тот же файл (с учётом относительных путей и регистра в Windows).
pub fn same_file(a: &Path, b: &Path) -> bool {
    if a.as_os_str().is_empty() || b.as_os_str().is_empty() {
        return false;
    }
    let ca = a.canonicalize().unwrap_or_else(|_| a.to_path_buf());
    let cb = b.canonicalize().unwrap_or_else(|_| b.to_path_buf());
    if cfg!(windows) {
        ca.to_string_lossy().to_lowercase() == cb.to_string_lossy().to_lowercase()
    } else {
        ca == cb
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
