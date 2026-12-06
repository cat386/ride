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
//! дополнение (`completion`, `completionItem/resolve`), переход к
//! определению (`definition`), поиск ссылок (`references`), всплывающие
//! подсказки (`hover`), подсказки в тексте (`inlayHint`), быстрые
//! исправления (`codeAction`), переименование (`rename`), символы файла и
//! проекта (`documentSymbol`, `workspace/symbol`), подсказка сигнатуры
//! (`signatureHelp`), настройки (`workspace/configuration`) и ход
//! индексации (`$/progress`).
//!
//! Позиции: LSP считает столбцы в единицах UTF-16, редактор — в символах.
//! Клиент предлагает серверу UTF-32 (= символы; rust-analyzer умеет) и
//! пересчитывает, если сервер выбрал UTF-16.

mod client;
mod parse;
mod types;
mod uri;

pub use client::LspClient;
pub use parse::{parse_hover, strip_snippet};
pub use types::*;
pub use uri::*;

#[cfg(test)]
mod tests;
