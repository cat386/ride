//! Стартовая панель.

use super::imports::*;

impl Ide {
    /// Убрать стартовую страницу.
    pub(in crate::ide) fn dismiss_start(&mut self, app: &mut Program) {
        if let Some(id) = self.start_page.take() {
            app.desktop_mut().group.remove(id);
        }
    }

    /// Показать стартовую страницу вместо окон «Проект» и «Сообщения».
    pub(in crate::ide) fn show_start(&mut self, app: &mut Program) {
        self.dismiss_start(app);
        for id in [self.project_win.take(), self.messages.take()].into_iter().flatten() {
            app.desktop_mut().group.remove(id);
        }
        self.start_page = Some(dialogs::insert(app, crate::start_page::StartPage::new(&self.cfg.recent)));
    }
}
