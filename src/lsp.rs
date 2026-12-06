//! Клиент Language Server Protocol (rust-analyzer для `.rs`, crates-lsp для `Cargo.toml`).
//!
//! Сервер — отдельный процесс; обмен — JSON-RPC 2.0 через stdin/stdout,
//! каждое сообщение предваряется заголовком `Content-Length: N\r\n\r\n`.
//! Чтение идёт в фоновом потоке, разобранные сообщения приходят в
//! основной поток через канал: среда забирает их в простое
//! ([`LspClient::poll`]) — интерфейс не ждёт сервер никогда.
//!
//! Что поддержано: синхронизация документов (`didOpen` / `didChange`
//! целиком / `didSave` / `didClose`), диагностика (`publishDiagnostics`),
//! дополнение (`textDocument/completion`), переход к определению
//! (`textDocument/definition`), поиск ссылок (`textDocument/references`),
//! ход индексации (`$/progress`).
//!
//! Позиции: LSP считает столбцы в единицах UTF-16, редактор — в символах.
//! Клиент предлагает серверу UTF-32 (= символы; rust-analyzer умеет) и
//! пересчитывает, если сервер выбрал UTF-16.

mod client;
mod parse;
mod types;
mod uri;

pub use client::{LspClient, ReqKind};
pub use parse::{parse_hover, parse_workspace_edit, strip_snippet};
pub use types::*;
pub use uri::*;

#[cfg(test)]
mod tests;
