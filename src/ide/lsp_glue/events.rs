//! Обработка сообщений сервера LSP: ответы на запросы, диагностики, прогресс
//! и ошибки.

use super::imports::*;
impl Ide {
    /// Обработать событие сервера `srv`.
    pub(in crate::ide) fn lsp_event(&mut self, app: &mut Program, srv: Srv, e: LspEvent) {
        match e {
            LspEvent::Ready { name } => {
                let name = if name.is_empty() { self.server_command(srv) } else { name };
                match srv {
                    Srv::Rust => {
                        self.lsp_state.name = name.clone();
                        self.lsp_state.status.clear();
                    }
                    Srv::Toml => self.lsp_state.toml_name = name.clone(),
                }
                self.say(app, &crate::ui_format!("— Сервер {} готов: {}", "— Server {} ready: {}", srv.title(), name));
                self.show_lsp_status(app);
            }
            LspEvent::Diagnostics { path, items } => {
                // crates-lsp присылает диагностику, когда узнал версии, — время обновить и подсказки.
                if srv == Srv::Toml {
                    self.lsp_state.inlay_want.insert(path.clone());
                }
                self.lsp_state.diags.insert(path, items);
                self.lsp_state.diags_dirty = true;
            }
            // Ход индексации — только у rust-analyzer.
            LspEvent::Progress { .. } if srv == Srv::Toml => {}
            LspEvent::Progress { title, percent, done } => {
                self.lsp_state.status = if done {
                    String::new()
                } else {
                    match percent {
                        Some(p) => format!("{} {}%", title, p),
                        None => title,
                    }
                };
                self.show_lsp_status(app);
            }
            LspEvent::Message(m) => self.say(app, &format!("{}: {}", srv.title(), m)),
            LspEvent::Error { id, message } => {
                // Отменённые сервером запросы (текст изменился) — не ошибка для пользователя.
                if let Some(w) = self.lsp_state.wait.remove(&(srv, id)) {
                    if matches!(w, Wait::Symbols) {
                        self.lsp_state.symbol_replies.push(((srv, id), Err(message)));
                    } else if !matches!(w, Wait::Completion { .. } | Wait::Hover { .. } | Wait::Folds { .. }) && !message.contains("content modified") {
                        self.say(app, &format!("{}: {}", srv.title(), message));
                    }
                }
            }
            LspEvent::Hover { id, text, markdown } => {
                if let Some(Wait::Hover { key }) = self.lsp_state.wait.remove(&(srv, id)) {
                    if self.lsp_state.hover_key.as_ref() == Some(&key) && self.lsp_state.pointer.borrow().generation == key.generation {
                        self.refresh_hover(app, &key, Some((text, markdown)));
                    }
                }
            }
            LspEvent::Completion { id, items, incomplete } => {
                if let Some(Wait::Completion { win, at, quiet }) = self.lsp_state.wait.remove(&(srv, id)) {
                    self.show_completion(app, srv, win, at, items, incomplete, quiet);
                }
            }
            LspEvent::CompletionResolved { id, edits } => {
                if let Some(Wait::Resolve { win }) = self.lsp_state.wait.remove(&(srv, id)) {
                    self.apply_completion_edits(app, srv, win, &edits);
                }
            }
            LspEvent::Locations { id, items } => match self.lsp_state.wait.remove(&(srv, id)) {
                Some(Wait::Definition { from }) => self.show_definition(app, srv, from, items),
                Some(Wait::References { word }) => self.show_references(app, srv, &word, items),
                _ => {}
            },
            LspEvent::FoldingRanges { id, ranges } => {
                if let Some(Wait::Folds { win, path, revision }) = self.lsp_state.wait.remove(&(srv, id)) {
                    if let Some(window) = app.find_mut::<CodeWindow>(win) {
                        if window.path() == path && window.editor().fe.editor.revision() == revision {
                            window.apply_folding_ranges(ranges);
                            app.request_redraw();
                        }
                    }
                }
            }
            LspEvent::InlayHints { id, items } => {
                if let Some(Wait::Hints { path }) = self.lsp_state.wait.remove(&(srv, id)) {
                    self.lsp_state.inlay.insert(path, items);
                    self.lsp_state.inlay_dirty = true;
                }
            }
            LspEvent::CodeActions { id, items } => {
                if let Some(Wait::Actions) = self.lsp_state.wait.remove(&(srv, id)) {
                    self.show_code_actions(app, srv, items);
                }
            }
            LspEvent::Symbols { id, items } => {
                if let Some(Wait::Symbols) = self.lsp_state.wait.remove(&(srv, id)) {
                    self.lsp_state.symbol_replies.push(((srv, id), Ok(items)));
                }
            }
            LspEvent::Rename { id, edits } => {
                if let Some(Wait::Rename { from, to }) = self.lsp_state.wait.remove(&(srv, id)) {
                    self.apply_rename(app, srv, &from, &to, edits);
                }
            }
            LspEvent::Signature { id, text } => {
                if let Some(Wait::Signature { win, line, open }) = self.lsp_state.wait.remove(&(srv, id)) {
                    self.show_signature(win, line, open, text);
                }
            }
            // Сервер узнал новое (версии с crates.io) — подсказки заново для всех его файлов.
            LspEvent::RefreshHints => {
                let docs: Vec<PathBuf> = self.client(srv).map(|c| c.open_docs()).unwrap_or_default();
                self.lsp_state.inlay_want.extend(docs);
            }
            LspEvent::Exited => {
                let tail = self.client(srv).map(|c| c.stderr_tail.lock().map(|t| t.clone()).unwrap_or_default()).unwrap_or_default();
                self.say(app, &crate::ui_format!("Сервер {} завершил работу. Поиск → Перезапустить сервер LSP — запустить снова.", "Server {} exited. Use Code → LSP servers → Restart servers to restart it.", srv.title()));
                for l in tail.iter().rev().take(3).rev() {
                    self.say(app, &format!("  {}", l));
                }
                if let Some(c) = self.slot(srv).take() {
                    c.stop();
                }
                // Забыть всё, что относилось к этому серверу; второй работает дальше.
                let st = &mut self.lsp_state;
                st.diags.retain(|p, _| Srv::for_path(p) != Some(srv));
                st.docs.retain(|p, _| Srv::for_path(p) != Some(srv));
                st.wait.retain(|(s, _), _| *s != srv);
                st.inlay.retain(|p, _| Srv::for_path(p) != Some(srv));
                st.inlay_want.retain(|p| Srv::for_path(p) != Some(srv));
                st.diags_dirty = true;
                st.inlay_dirty = true;
                match srv {
                    Srv::Rust => {
                        st.status.clear();
                        st.name.clear();
                        st.failed = true;
                    }
                    Srv::Toml => {
                        st.toml_name.clear();
                        st.toml_failed = true;
                    }
                }
                self.show_lsp_status(app);
            }
        }
    }
}
