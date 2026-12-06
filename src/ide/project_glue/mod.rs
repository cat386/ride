//! Открытие, сохранение, закрытие проекта и генерация кода.

mod create;
mod imports;
mod open;
mod save;

use imports::*;

impl Ide {
    pub fn base_dir(&self) -> Option<PathBuf> {
        self.project.as_ref().map(|p| p.dir.clone())
    }
}
