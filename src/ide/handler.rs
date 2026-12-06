//! Связка [`Ide`] с обработчиком приложения tvision.

use tvision::{AppHandler, Event, Program};

use super::Ide;

impl AppHandler for Ide {
    fn handle_event(&mut self, app: &mut Program, ev: &mut Event) {
        if let Event::Command(m) = ev.clone() {
            if self.command(app, m.command, &m.info) {
                ev.clear();
            }
        }
    }

    fn idle(&mut self, app: &mut Program) {
        Ide::idle(self, app);
    }
}
