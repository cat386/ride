//! «О программе», справка и параметры среды.

use tvision::{cm, mf, HelpWindow, Program, Rect};

use super::*;
use crate::codeedit::CodeWindow;
use crate::dialogs;

impl Ide {
    /// Окно «О RIDE»: версия и возможности среды.
    pub(super) fn about(app: &mut Program) {
        let text = format!(
            "\x03RIDE {}\n\n\x03Консольная среда разработки на Rust\n\x03(tvision-rs)\n\n\x03Редактор • LSP • сборка cargo\n\x03тесты • отладка • Git",
            env!("CARGO_PKG_VERSION")
        );
        // Заголовок «О RIDE», как у пункта меню, а не общий «Информация».
        let mut d = dialogs::build_message_box(Rect::new(0, 0, 58, 13), &text, mf::INFORMATION | mf::OK_BUTTON);
        d.win.title = "О RIDE".into();
        dialogs::exec(app, d);
    }

    /// Открыть справку на теме контекста `ctx` (нет такой темы — на содержании).
    pub(super) fn show_help(&mut self, app: &mut Program, ctx: u16) {
        let ctx = if self.help.topic_for_context(ctx).is_some() { ctx } else { 0 };
        let mut w = HelpWindow::new(self.help.clone(), ctx);
        let s = app.desktop().group.vs.size;
        let r = Rect::new(0, 0, (s.x - 4).min(76), (s.y - 2).min(22));
        w.win.group.change_bounds(r);
        dialogs::insert(app, w);
    }

    /// Диалог «Параметры среды»: применить настройки к открытым редакторам,
    /// перезапустить LSP при смене серверов и сохранить `ride.json`.
    pub(super) fn options(&mut self, app: &mut Program) {
        let (cmd, d) = dialogs::exec(app, dialogs::options_dialog(&self.cfg));
        if cmd != cm::OK {
            return;
        }
        let before = (self.cfg.lsp_enabled, self.cfg.lsp_command.clone(), self.cfg.toml_lsp_command.clone());
        dialogs::read_options(&mut self.cfg, &d.get_data());
        for id in Self::windows::<CodeWindow>(app) {
            if let Some(w) = app.find_mut::<CodeWindow>(id) {
                self.editor_cfg(w.editor_mut());
            }
        }
        app.put_event(tvision::Event::Broadcast(tvision::Message::new(crate::cmds::CM_REFRESH)));
        if before != (self.cfg.lsp_enabled, self.cfg.lsp_command.clone(), self.cfg.toml_lsp_command.clone()) {
            if self.cfg.lsp_enabled && self.project.is_some() {
                self.lsp_restart(app);
            } else {
                self.lsp_stop(app);
            }
        }
        app.palette = self.cfg.palette();
        if !self.headless {
            self.cfg.save();
        }
    }
}
