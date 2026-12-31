//! Запуск, остановка и перезапуск серверов LSP (rust-analyzer и сервер для
//! `.toml`); строка состояния сервера.

use crate::i18n::tr;
use super::imports::*;
impl Ide {
    // Запуск и остановка
    // ------------------------------------------------------------------

    /// Клиент сервера `srv` (если запущен).
    pub fn client(&self, srv: Srv) -> Option<&LspClient> {
        match srv {
            Srv::Rust => self.lsp.as_ref(),
            Srv::Toml => self.lsp_toml.as_ref(),
        }
    }

    /// Клиент сервера `srv`, если тот запущен.
    pub fn client_mut(&mut self, srv: Srv) -> Option<&mut LspClient> {
        match srv {
            Srv::Rust => self.lsp.as_mut(),
            Srv::Toml => self.lsp_toml.as_mut(),
        }
    }

    /// Поле клиента сервера `srv` (для запуска и остановки).
    pub(in crate::ide::lsp_glue) fn slot(&mut self, srv: Srv) -> &mut Option<LspClient> {
        match srv {
            Srv::Rust => &mut self.lsp,
            Srv::Toml => &mut self.lsp_toml,
        }
    }

    /// Запущен ли хотя бы один сервер.
    pub fn any_lsp(&self) -> bool {
        self.lsp.is_some() || self.lsp_toml.is_some()
    }

    /// Команда запуска сервера (пусто — не запускать).
    pub(in crate::ide::lsp_glue) fn server_command(&self, srv: Srv) -> String {
        match srv {
            Srv::Rust => self.cfg.lsp_command.clone(),
            Srv::Toml => self.cfg.toml_lsp_command.trim().to_string(),
        }
    }

    /// Запустить серверы для открытого проекта (если включены в настройках).
    pub fn lsp_start(&mut self, app: &mut Program) {
        if !self.cfg.lsp_enabled {
            return;
        }
        let Some(dir) = self.base_dir() else { return };
        for srv in Srv::ALL {
            let cmd = self.server_command(srv);
            if self.client(srv).is_some() || cmd.is_empty() {
                continue;
            }
            let ok = match LspClient::start(&cmd, &dir, srv.language()) {
                Ok(c) => {
                    *self.slot(srv) = Some(c);
                    if srv == Srv::Rust {
                        self.lsp_state.status = tr("запуск…", "starting…").into();
                    }
                    self.say_localized(app, crate::ui_variants!("— Сервер {}: {} запускается", "— Server {}: starting {}", srv.title(), cmd));
                    true
                }
                Err(e) => {
                    self.say_localized(app, crate::ui_variants!("Сервер {} недоступен: {}", "Server {} unavailable: {}", srv.title(), e));
                    if srv == Srv::Rust && cmd.starts_with("rust-analyzer") {
                        self.say_localized(app, crate::ui_variants!("  Установите его: rustup component add rust-analyzer (или укажите путь в Настройки → Параметры среды).", "  Run rustup component add rust-analyzer or set its path in Settings."));
                    }
                    if srv == Srv::Toml && cmd.starts_with("crates-lsp") {
                        self.say(
                            app,
                            tr("  Установите его: cargo install --locked crates-lsp (или очистите поле «Сервер Cargo.toml» в Настройки → Параметры среды).", "  Run cargo install --locked crates-lsp or clear the TOML server field in Settings."),
                        );
                    }
                    false
                }
            };
            match srv {
                Srv::Rust => self.lsp_state.failed = !ok,
                Srv::Toml => self.lsp_state.toml_failed = !ok,
            }
        }
        self.show_lsp_status(app);
    }

    /// Остановить серверы и забыть их состояние.
    pub fn lsp_stop(&mut self, app: &mut Program) {
        for c in [self.lsp.take(), self.lsp_toml.take()].into_iter().flatten() {
            c.stop();
        }
        let hint = self.lsp_state.hint.clone();
        hint.borrow_mut().clear();
        let pointer = self.lsp_state.pointer.clone();
        let member_dir = self.lsp_state.member_dir.clone();
        {
            let mut p = pointer.borrow_mut();
            p.pos = None;
            p.generation = p.generation.wrapping_add(1);
        }
        self.lsp_state = LspState { hint, pointer, member_dir, ..LspState::default() };
        for id in Self::windows::<CodeWindow>(app) {
            if let Some(w) = app.find_mut::<CodeWindow>(id) {
                w.editor_mut().hover = None;
            }
        }
        self.apply_diags(app);
        self.show_lsp_status(app);
    }

    /// Перезапустить серверы LSP (команда меню): остановить и, если LSP включён
    /// и проект открыт, запустить заново.
    pub fn lsp_restart(&mut self, app: &mut Program) {
        self.lsp_stop(app);
        if !self.cfg.lsp_enabled {
            self.say_localized(app, crate::ui_variants!("Сервер LSP выключен в параметрах среды.", "LSP is disabled in Settings."));
            return;
        }
        if self.project.is_none() {
            self.say_localized(app, crate::ui_variants!("Сервер LSP работает с открытым проектом.", "LSP requires an open project."));
            return;
        }
        self.lsp_start(app);
    }

    /// Состояние серверов — в заголовке окна сообщений.
    pub(in crate::ide::lsp_glue) fn show_lsp_status(&mut self, app: &mut Program) {
        let rust = match &self.lsp {
            None => None,
            Some(_) if self.lsp_state.status.is_empty() => {
                Some(if self.lsp_state.name.is_empty() { "LSP".to_string() } else { self.lsp_state.name.clone() })
            }
            Some(_) => Some(format!("LSP: {}", self.lsp_state.status)),
        };
        let toml =
            self.lsp_toml
                .as_ref()
                .map(|_| if self.lsp_state.toml_name.is_empty() { "crates-lsp".to_string() } else { self.lsp_state.toml_name.clone() });
        let parts: Vec<String> = rust.into_iter().chain(toml).collect();
        let title = if parts.is_empty() { tr("Сообщения", "Messages").to_string() } else { crate::ui_format!("Сообщения — {}", "Messages — {}", parts.join(" · ")) };
        if Self::alive(app, self.messages) {
            if let Some(m) = app.find_mut::<MessagesWindow>(self.messages.unwrap()) {
                if m.win.title != title {
                    m.win.title = title;
                }
            }
        }
    }

    // ------------------------------------------------------------------
}
