//! «О программе», справка и параметры среды.

use tvision::{cm, mf, HelpWindow, Program, Rect};

use super::*;
use crate::codeedit::CodeWindow;
use crate::dialogs;
use crate::i18n::tr;

impl Ide {
    /// Окно «О RIDE»: версия и возможности среды.
    pub(super) fn about(app: &mut Program) {
        let text = crate::ui_format!(
            "\x03RIDE {}\n\n\x03Консольная среда разработки на Rust\n\x03(tvision-rs)\n\n\x03Редактор • LSP • сборка cargo\n\x03тесты • отладка • Git",
            "\x03RIDE {}\n\n\x03A terminal IDE for Rust\n\x03(tvision-rs)\n\n\x03Editor • LSP • Cargo builds\n\x03tests • debugging • Git",
            env!("CARGO_PKG_VERSION")
        );
        // Заголовок «О RIDE», как у пункта меню, а не общий «Информация».
        let mut d = dialogs::build_message_box(Rect::new(0, 0, 58, 13), &text, mf::INFORMATION | mf::OK_BUTTON);
        d.win.title = tr("О RIDE", "About RIDE").into();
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

    pub(super) fn reload_language(&mut self, app: &mut Program) {
        tvision::locale::set_language(self.cfg.language);
        if let Some(menu) = app.menu_bar_mut() {
            menu.menu = std::rc::Rc::new(super::menu::menu_bar());
        }
        if let Some(status) = app.status_line_mut() {
            status.defs = super::menu::status_line();
        }
        self.help = super::help::load();
        for child in &mut app.desktop_mut().group.children {
            if let Some(window) = child.as_any_mut().downcast_mut::<HelpWindow>() {
                super::help::relabel(window, &self.help);
            } else if let Some(start) = child.as_any_mut().downcast_mut::<crate::start_page::StartPage>() {
                start.relabel();
            } else {
                crate::toolwins::relabel(child.as_mut(), self.project.is_none());
            }
        }
        self.git.relabel(app);
        self.relabel_search_results(app);
        self.relabel_test_results(app);
        self.refresh_debugger(app);
        self.refresh_build_window(app);
        self.update_commands(app);
        app.request_redraw();
    }

    /// Диалог «Параметры среды»: применить настройки к открытым редакторам,
    /// перезапустить LSP при смене серверов и сохранить `ride.json`.
    pub(super) fn options(&mut self, app: &mut Program) {
        let (cmd, d) = dialogs::exec(app, dialogs::options_dialog(&self.cfg));
        if cmd != cm::OK {
            return;
        }
        let before = (self.cfg.lsp_enabled, self.cfg.lsp_command.clone(), self.cfg.toml_lsp_command.clone());
        let language = self.cfg.language;
        dialogs::read_options(&mut self.cfg, &d.get_data());
        if language != self.cfg.language {
            self.reload_language(app);
        }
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
