//! Работа с файлами.
//!
//! * [`write_atomic`] — сохранение через временный файл в том же каталоге:
//!   исходный файл заменяется только после успешной записи и синхронизации
//!   нового;
//! * [`FileWalk`] — сбор файлов каталога с нужными расширениями.

use crate::i18n::tr;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_FILE: AtomicU64 = AtomicU64::new(0);

struct TempFile(PathBuf);

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Запись каталога — подкаталог? Тип берётся из самой записи (на Windows он
/// приходит вместе со списком, без отдельного обращения к диску на каждый
/// файл); символическая ссылка проверяется по цели, как `Path::is_dir`.
pub(crate) fn entry_is_dir(entry: &fs::DirEntry) -> bool {
    match entry.file_type() {
        Ok(t) if !t.is_symlink() => t.is_dir(),
        _ => entry.path().is_dir(),
    }
}

/// Записать файл атомарно: во временный файл рядом, затем переименование
/// поверх старого. Запись через символическую ссылку меняет файл, на который
/// она указывает.
pub(crate) fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    write_atomic_inner(path, text, None)
}

/// Сверить исходный текст непосредственно перед установкой подготовленного файла.
pub(crate) fn write_atomic_if_unchanged(path: &Path, text: &str, original: &str) -> io::Result<()> {
    write_atomic_inner(path, text, Some(original))
}

fn write_atomic_inner(path: &Path, text: &str, original: Option<&str>) -> io::Result<()> {
    // Сохраняем поведение записи через символическую ссылку.
    let target = if path.is_symlink() { fs::canonicalize(path)? } else { path.to_path_buf() };
    let parent = target.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let name = target.file_name().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, tr("нет имени файла", "missing file name")))?;
    let (temp, mut file) = loop {
        let mut temp_name = name.to_os_string();
        temp_name.push(format!(".{}.{}.tmp", std::process::id(), NEXT_FILE.fetch_add(1, Ordering::Relaxed)));
        let temp = parent.join(temp_name);
        match OpenOptions::new().write(true).create_new(true).open(&temp) {
            Ok(file) => break (TempFile(temp), file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    if let Ok(metadata) = fs::metadata(&target) {
        if metadata.permissions().readonly() {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, tr("файл доступен только для чтения", "file is read-only")));
        }
        file.set_permissions(metadata.permissions())?;
    }
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    if let Some(original) = original {
        if fs::read(&target)? != original.as_bytes() {
            return Err(io::Error::other(tr("файл изменился после предпросмотра, замена пропущена", "file changed after preview; replacement skipped")));
        }
    }
    fs::rename(&temp.0, target)
}

/// Обход каталога: какие файлы собирать и что пропускать.
pub(crate) struct FileWalk<'a> {
    /// Расширения нужных файлов.
    pub exts: &'a [&'a str],
    /// Сопоставлять расширения без учёта регистра ASCII.
    pub ignore_extension_case: bool,
    /// Имена каталогов, в которые не заходить.
    pub skip_dirs: &'a [&'a str],
    /// Не заходить в скрытые каталоги (имя начинается с точки).
    pub skip_hidden_dirs: bool,
    /// Пропускать скрытые файлы.
    pub skip_hidden_files: bool,
    /// Обходить по алфавиту (иначе — в порядке файловой системы).
    pub sorted: bool,
    /// Глубина вложенности: 0 — только сам каталог.
    pub max_depth: usize,
    /// Сколько файлов может быть в списке (вместе с уже собранными).
    pub max_files: usize,
}

impl<'a> FileWalk<'a> {
    /// Все файлы с расширениями `exts`, по алфавиту, без ограничений.
    pub(crate) const fn new(exts: &'a [&'a str]) -> Self {
        FileWalk {
            exts,
            ignore_extension_case: false,
            skip_dirs: &[],
            skip_hidden_dirs: false,
            skip_hidden_files: false,
            sorted: true,
            max_depth: usize::MAX,
            max_files: usize::MAX,
        }
    }

    /// Добавить в `out` файлы каталога `dir` и его подкаталогов.
    pub(crate) fn collect(&self, dir: &Path, out: &mut Vec<PathBuf>) {
        self.collect_until(dir, out, || false);
    }

    /// Прервать обход между записями каталога, если `stop` вернёт true.
    pub(crate) fn collect_until(&self, dir: &Path, out: &mut Vec<PathBuf>, stop: impl Fn() -> bool) {
        self.walk(dir, out, 0, &stop);
    }

    /// Обойти каталог (не глубже `max_depth`), собирая файлы с нужными
    /// расширениями; пропускает каталоги из `skip_dirs` и, если задано, скрытые;
    /// останавливается на `max_files`.
    fn walk(&self, dir: &Path, out: &mut Vec<PathBuf>, depth: usize, stop: &impl Fn() -> bool) {
        if depth > self.max_depth || stop() {
            return;
        }
        let Ok(rd) = fs::read_dir(dir) else { return };
        let mut v = Vec::new();
        for e in rd.flatten() {
            if stop() {
                return;
            }
            v.push((e.path(), entry_is_dir(&e)));
        }
        if self.sorted {
            v.sort();
        }
        for (p, is_dir) in v {
            if out.len() >= self.max_files || stop() {
                return;
            }
            let name = p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let hidden = name.starts_with('.');
            if is_dir {
                if !(self.skip_hidden_dirs && hidden) && !self.skip_dirs.contains(&name.as_str()) {
                    self.walk(&p, out, depth + 1, stop);
                }
            } else if !(self.skip_hidden_files && hidden)
                && p.extension()
                    .is_some_and(|ext| self.exts.iter().any(|e| if self.ignore_extension_case { ext.eq_ignore_ascii_case(e) } else { ext == *e }))
            {
                out.push(p);
            }
        }
    }
}

#[cfg(test)]
mod tests;
