//! Дерево проекта и сообщения.

use super::imports::*;

impl Ide {
    /// Создать окна «Проект» и «Сообщения», если их нет (закрыты или ещё не
    /// открывались).
    pub fn ensure_tools(&mut self, app: &mut Program) {
        let l = self.layout(app);
        if !Self::alive(app, self.project_win) {
            let mut w = ProjectWindow::new(l[0]);
            w.set_project(self.project.as_ref());
            self.project_win = Some(dialogs::insert(app, w));
        }
        if !Self::alive(app, self.messages) {
            self.messages = Some(dialogs::insert(app, MessagesWindow::new(l[1])));
        }
    }

    /// Расставить окна «Проект» и «Сообщения» по раскладке по умолчанию.
    pub(in crate::ide) fn apply_layout(&mut self, app: &mut Program) {
        self.ensure_tools(app);
        if Self::is_compact(app) {
            self.fill_compact_desktop(app);
            return;
        }
        let l = self.layout(app);
        let set = |app: &mut Program, id: Option<ViewId>, r: Rect| {
            if let Some(id) = id {
                if let Some(v) = app.group.view_mut(id) {
                    v.change_bounds(r);
                }
            }
        };
        set(app, self.project_win, l[0]);
        set(app, self.messages, l[1]);
    }
}
