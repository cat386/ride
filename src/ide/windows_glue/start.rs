//! Стартовая панель.

use super::imports::*;

impl Ide {
    pub(in crate::ide) fn dismiss_start(&mut self, app: &mut Program) {
        if let Some(id) = self.start_page.take() {
            app.desktop_mut().group.remove(id);
        }
    }

    pub(in crate::ide) fn show_start(&mut self, app: &mut Program) {
        self.dismiss_start(app);
        for id in [self.project_win.take(), self.messages.take()].into_iter().flatten() {
            app.desktop_mut().group.remove(id);
        }
        self.start_page = Some(dialogs::insert(app, crate::start_page::StartPage::new(&self.cfg.recent)));
    }
}
