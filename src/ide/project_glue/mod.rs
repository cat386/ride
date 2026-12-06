//! Создание, открытие, сохранение и закрытие проекта.

mod create;
mod imports;
mod open;
mod save;

use imports::*;

impl Ide {
    /// Каталог открытого проекта.
    pub fn base_dir(&self) -> Option<PathBuf> {
        self.project.as_ref().map(|p| p.dir.clone())
    }
}
