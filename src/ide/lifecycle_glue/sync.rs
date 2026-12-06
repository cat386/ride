//! Синхронизация дерева проекта.

use super::imports::*;

impl Ide {
    /// Перестроить дерево проекта, если проект менялся (`tree_dirty`).
    pub(in crate::ide) fn sync_windows(&mut self, app: &mut Program) {
        if self.tree_dirty {
            self.tree_dirty = false;
            if let Some(id) = self.project_win {
                let p = self.project.clone();
                if let Some(w) = app.find_mut::<ProjectWindow>(id) {
                    w.set_project(p.as_ref());
                }
            }
        }
    }
}
