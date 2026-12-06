//! Проект и дерево проекта.

use super::imports::*;

impl Ide {
    /// Команды проекта: новый, открыть, недавние, закрыть, зависимости и
    /// действия в дереве проекта (создать, переименовать, удалить, открыть).
    /// `false` — команда не из этой группы.
    pub(in crate::ide::commands_glue) fn command_project(&mut self, app: &mut Program, c: u16, info: &Info) -> bool {
        match c {
            crate::start_page::OPEN_RECENT => {
                if let Info::Str(path) = info {
                    self.open_project(app, Path::new(path));
                }
                true
            }
            CM_NEW_PROJECT => {
                self.new_project(app);
                true
            }
            CM_OPEN_PROJECT => {
                self.choose_project_file(app);
                true
            }
            CM_RECENT => {
                self.recent(app);
                true
            }
            CM_CLOSE_PROJECT => {
                if self.close_project(app) {
                    self.show_start(app);
                }
                true
            }
            CM_DEPENDENCIES => {
                self.dependencies(app);
                true
            }
            CM_TREE_NEW => {
                self.tree_new_file(app);
                true
            }
            CM_TREE_RENAME => {
                self.tree_rename_file(app);
                true
            }
            CM_TREE_DELETE => {
                self.tree_delete_file(app);
                true
            }
            CM_PROJ_OPEN => {
                let data = self.project_win.and_then(|id| app.find::<ProjectWindow>(id)).and_then(|w| w.current_data()).unwrap_or_default();
                self.open_tree_item(app, &data);
                true
            }
            _ => false,
        }
    }

    /// Открыть узел дерева проекта (`file:путь`); узлы каталогов не открываются.
    pub(in crate::ide::commands_glue) fn open_tree_item(&mut self, app: &mut Program, data: &str) {
        if let Some(f) = data.strip_prefix("file:") {
            self.open_file(app, Path::new(f), None);
        }
    }
}
