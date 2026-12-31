//! Работа LSP в простое среды: опрос серверов, синхронизация документов
//! и перезапуск серверов при переходе к другому пакету workspace.

use super::imports::*;
impl Ide {
    /// Работа LSP в простое: принять сообщения серверов, отправить изменённые
    /// документы, запросить подсказки и обновить пометки диагностик.
    pub fn lsp_idle(&mut self, app: &mut Program) {
        self.lsp_follow_workspace_member(app);
        self.hover_idle(app);
        if !self.any_lsp() {
            if self.lsp_state.diags_dirty {
                self.apply_diags(app);
            }
            return;
        }
        self.poll_lsp_events(app, None);
        self.take_accepted_completions(app);
        self.sync_docs(app, false);
        self.request_hints(app);
        if self.lsp_state.diags_dirty {
            self.apply_diags(app);
        }
        if self.lsp_state.inlay_dirty {
            self.apply_hints(app);
        }
        self.update_diag_hint(app);
    }

    pub(in crate::ide) fn poll_lsp_events(&mut self, app: &mut Program, mut deferred: Option<&mut Vec<(Srv, LspEvent)>>) {
        for srv in Srv::ALL {
            let Some(c) = self.client_mut(srv) else { continue };
            let events = c.poll();
            for e in events {
                // Эти ответы могут открыть другое окно или переставить фокус.
                if let Some(queue) = deferred.as_deref_mut() {
                    if matches!(
                        e,
                        LspEvent::Hover { .. }
                            | LspEvent::Completion { .. }
                            | LspEvent::CompletionResolved { .. }
                            | LspEvent::Locations { .. }
                            | LspEvent::CodeActions { .. }
                            | LspEvent::Rename { .. }
                    ) {
                        queue.push((srv, e));
                        continue;
                    }
                }
                self.lsp_event(app, srv, e);
                if self.client(srv).is_none() {
                    break;
                }
            }
        }
    }

    /// В workspace с несколькими участниками перезапускает LSP при смене
    /// каталога пакета верхнего редактора.
    pub(in crate::ide::lsp_glue) fn lsp_follow_workspace_member(&mut self, app: &mut Program) {
        let Some(root) = self.base_dir() else { return };
        let layout = crate::model::cargo_layout(&root);
        if layout.members.len() < 2 {
            if self.lsp_state.member_dir.is_some() {
                self.lsp_state.member_dir = None;
            }
            return;
        }
        let path = Self::current_window(app).and_then(|id| app.find::<CodeWindow>(id)).map(|w| w.path()).filter(|p| !p.as_os_str().is_empty());
        let Some(path) = path else { return };
        let member = layout.member_dir_for_file(&root, &path);
        if self.lsp_state.member_dir.as_ref() == Some(&member) {
            return;
        }
        self.lsp_state.member_dir = Some(member.clone());
        if !self.any_lsp() {
            return;
        }
        self.say(app, &crate::ui_format!("— LSP: открыт пакет {}, перезапуск серверов…", "— LSP: opened package {}, restarting servers…", member.display()));
        self.lsp_restart(app);
    }
}
