//! Процесс сервера, обмен сообщениями JSON-RPC и запросы клиента.

use crate::i18n::tr;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, sync_channel, Receiver, SyncSender, TrySendError};
use std::time::{Duration, Instant};

use crate::json::{self, Json};

use super::parse::{
    parse_code_actions, parse_completion, parse_diagnostics, parse_hover, parse_inlay_hints, parse_locations, parse_signature, parse_symbols,
    parse_text_edits, parse_workspace_edit, pos_json, range_json,
};
use super::{path_to_uri, Diagnostic, Encoding, LPos, LRange, LspEvent};

/// Что было запрошено (чтобы понять ответ).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReqKind {
    Hover,
    Initialize,
    Completion,
    CompletionResolve,
    Definition,
    References,
    InlayHint,
    FoldingRange,
    CodeAction,
    DocumentSymbol,
    WorkspaceSymbol,
    Rename,
    SignatureHelp,
    Shutdown,
    Other,
}

/// Клиент LSP: процесс сервера и состояние обмена.
pub struct LspClient {
    child: Child,
    writer: SyncSender<String>,
    write_errors: Receiver<String>,
    transport_error: Option<String>,
    transport_failed: bool,
    rx: Receiver<Option<Json>>,
    next_id: i64,
    pending: HashMap<i64, ReqKind>,
    /// Файл запроса символов документа: в ответе-иерархии пути нет.
    symbol_files: HashMap<i64, PathBuf>,
    /// Открытые документы: версия.
    docs: HashMap<PathBuf, i64>,
    /// Кодировка столбцов (`positionEncoding`) из ответа на initialize.
    pub encoding: Encoding,
    /// Сервер ответил на initialize: можно слать запросы.
    pub ready: bool,
    /// Язык документов (`languageId` в `didOpen`): `rust`, `toml`.
    pub language: String,
    /// Сообщения, отправленные до ответа на initialize (сервер их ждёт после).
    queued: Vec<Json>,
    /// Заголовки работ `$/progress` по токенам.
    progress: HashMap<String, String>,
    /// Последние строки stderr сервера (для сообщения об ошибке).
    pub stderr_tail: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    /// Сервер умеет подсказки в тексте (`inlayHintProvider`).
    pub has_inlay_hints: bool,
    pub(crate) has_folding_ranges: bool,
    /// Сервер умеет быстрые исправления (`codeActionProvider`).
    pub has_code_actions: bool,
    /// Сервер умеет всплывающие подсказки (`hoverProvider`).
    pub has_hover: bool,
}

// Один поток владеет stdin: порядок сообщений сохраняется, интерфейс
// не ждёт заполненную трубу. Очередь ограничена, переполнение — ошибка.
pub(super) fn start_writer<W: Write + Send + 'static>(mut stdin: W) -> (SyncSender<String>, Receiver<String>) {
    let (tx, rx) = sync_channel::<String>(256);
    let (errors, error_rx) = channel();
    std::thread::spawn(move || {
        while let Ok(body) = rx.recv() {
            if let Err(e) = write!(stdin, "Content-Length: {}\r\n\r\n{}", body.len(), body).and_then(|_| stdin.flush()) {
                let _ = errors.send(crate::ui_format!("ошибка записи в сервер LSP: {}", "couldn't write to the language server: {}", e));
                break;
            }
        }
    });
    (tx, error_rx)
}

/// Кавычки группируют путь/аргументы; обратные слеши Windows сохраняются.
pub(super) fn command_parts(command: &str) -> Result<Vec<String>, String> {
    let command = command.trim();
    if Path::new(command).is_file() {
        return Ok(vec![command.into()]);
    }
    let mut parts = Vec::new();
    let mut part = String::new();
    let mut quote = None;
    let mut started = false;
    for c in command.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => part.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                started = true;
            }
            None if c.is_whitespace() => {
                if started {
                    parts.push(std::mem::take(&mut part));
                    started = false;
                }
            }
            None => {
                started = true;
                part.push(c);
            }
        }
    }
    if quote.is_some() {
        return Err(tr("незакрытая кавычка в команде сервера LSP", "unclosed quote in language server command").into());
    }
    if started {
        parts.push(part);
    }
    if parts.first().map(|p| p.is_empty()).unwrap_or(true) {
        return Err(tr("не задана программа сервера", "no language server executable configured").into());
    }
    Ok(parts)
}

/// Прочитать одно сообщение LSP: заголовки до пустой строки, затем
/// `Content-Length` байт JSON. `None` — поток закрыт или заголовок неверен.
fn read_message<R: BufRead>(r: &mut R) -> Option<Json> {
    let mut len = None;
    loop {
        let mut line = String::new();
        if r.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let t = line.trim_end();
        if t.is_empty() {
            break;
        }
        if let Some(v) = t.strip_prefix("Content-Length:") {
            len = v.trim().parse::<usize>().ok();
        }
    }
    let mut buf = vec![0u8; len?];
    r.read_exact(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf);
    Some(json::parse(&text).unwrap_or(Json::Null))
}

impl LspClient {
    /// Запустить сервер `command` (например, `rust-analyzer` или
    /// `crates-lsp`) для проекта `root`; `language` — `languageId`
    /// документов, которые ему показываются.
    pub fn start(command: &str, root: &Path, language: &str) -> Result<LspClient, String> {
        // Команда из настроек может содержать аргументы (`rust-analyzer --log-file x`).
        let parts = command_parts(command)?;
        let mut child = Command::new(&parts[0])
            .args(&parts[1..])
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| crate::ui_format!("не удалось запустить «{}»: {}", "couldn't start “{}”: {}", command, e))?;
        let stdin = child.stdin.take().ok_or(tr("нет stdin", "no stdin"))?;
        // Запись идёт отдельным потоком через ограниченную очередь: зависший сервер
        // не останавливает интерфейс, а переполнение очереди становится ошибкой.
        let (writer, write_errors) = start_writer(stdin);
        let stdout = child.stdout.take().ok_or(tr("нет stdout", "no stdout"))?;
        let stderr = child.stderr.take();
        // Поток чтения stdout: каждое сообщение — в канал, `None` — сервер закрыл поток.
        // Интерфейс забирает сообщения в простое через `poll`.
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let mut r = BufReader::new(stdout);
            while let Some(m) = read_message(&mut r) {
                if tx.send(Some(m)).is_err() {
                    return;
                }
            }
            let _ = tx.send(None);
        });
        // stderr читается всегда (иначе сервер может встать на заполненном канале),
        // но хранятся только последние 20 строк — для текста ошибки при падении.
        let tail = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        if let Some(e) = stderr {
            let tail2 = tail.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(e).lines().map_while(Result::ok) {
                    let mut t = tail2.lock().unwrap();
                    t.push(line);
                    if t.len() > 20 {
                        t.remove(0);
                    }
                }
            });
        }
        let mut c = LspClient {
            child,
            writer,
            write_errors,
            transport_error: None,
            transport_failed: false,
            rx,
            next_id: 1,
            pending: HashMap::new(),
            symbol_files: HashMap::new(),
            docs: HashMap::new(),
            encoding: Encoding::Utf16,
            ready: false,
            language: language.to_string(),
            queued: Vec::new(),
            progress: HashMap::new(),
            stderr_tail: tail,
            has_inlay_hints: false,
            has_folding_ranges: false,
            has_code_actions: false,
            has_hover: false,
        };
        let root_uri = path_to_uri(root);
        let name = root.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        // Возможности клиента: что RIDE умеет показывать. Кодировка столбцов —
        // сначала UTF-32 (столбец = символ), если сервер её не знает — UTF-16.
        let caps = json::parse(
            r#"{
            "general": {"positionEncodings": ["utf-32", "utf-16"]},
            "window": {"workDoneProgress": true},
            "textDocument": {
                "synchronization": {"didSave": true, "dynamicRegistration": false},
                "publishDiagnostics": {"relatedInformation": false},
                "completion": {"completionItem": {"snippetSupport": true, "labelDetailsSupport": true,
                    "resolveSupport": {"properties": ["additionalTextEdits", "detail", "documentation"]}}, "contextSupport": true},
                "definition": {"linkSupport": true},
                "references": {},
                "hover": {"contentFormat": ["markdown", "plaintext"]},
                "inlayHint": {"dynamicRegistration": false},
                "foldingRange": {"lineFoldingOnly": true},
                "documentSymbol": {"hierarchicalDocumentSymbolSupport": true},
                "rename": {"prepareSupport": false},
                "signatureHelp": {"signatureInformation": {"parameterInformation": {"labelOffsetSupport": true}}},
                "codeAction": {"codeActionLiteralSupport": {"codeActionKind": {"valueSet":
                    ["", "quickfix", "refactor", "refactor.extract", "refactor.inline", "refactor.rewrite", "source"]}},
                    "isPreferredSupport": true}
            },
            "workspace": {"configuration": true, "workspaceFolders": true, "inlayHint": {"refreshSupport": true}, "symbol": {},
                "workspaceEdit": {"documentChanges": true}}
        }"#,
        )
        .unwrap();
        let params = Json::obj(vec![
            ("processId", Json::i(std::process::id() as i64)),
            ("clientInfo", Json::obj(vec![("name", Json::s("RIDE")), ("version", Json::s(env!("CARGO_PKG_VERSION")))])),
            ("rootUri", Json::s(&root_uri)),
            ("workspaceFolders", Json::Arr(vec![Json::obj(vec![("uri", Json::s(&root_uri)), ("name", Json::s(&name))])])),
            ("capabilities", caps),
        ]);
        // initialize уходит сразу; остальные сообщения ждут в `queued` до ответа,
        // после которого отправляется `initialized` и очередь.
        c.request_now("initialize", params, ReqKind::Initialize);
        Ok(c)
    }

    /// Передать сообщение потоку записи; при переполнении очереди или закрытом
    /// канале запомнить ошибку транспорта и больше ничего не слать.
    fn send(&mut self, msg: &Json) {
        if self.transport_failed || self.transport_error.is_some() {
            return;
        }
        if let Err(e) = self.writer.try_send(msg.to_compact()) {
            self.transport_error = Some(match e {
                TrySendError::Full(_) => tr("сервер LSP не успевает читать сообщения: очередь отправки заполнена", "language server send queue is full").into(),
                TrySendError::Disconnected(_) => tr("канал отправки в сервер LSP закрыт", "language server send channel is closed").into(),
            });
        }
    }

    /// Отправить (или отложить до готовности сервера).
    fn send_or_queue(&mut self, msg: Json) {
        if self.ready {
            self.send(&msg);
        } else {
            self.queued.push(msg);
        }
    }

    /// Отправить запрос сразу, не дожидаясь initialize (нужно для самого initialize).
    fn request_now(&mut self, method: &str, params: Json, kind: ReqKind) -> i64 {
        let id = self.next_id;
        self.next_id += 1;
        self.pending.insert(id, kind);
        let m = Json::obj(vec![("jsonrpc", Json::s("2.0")), ("id", Json::i(id)), ("method", Json::s(method)), ("params", params)]);
        self.send(&m);
        id
    }

    /// Отправить запрос (до готовности сервера — в очередь); результат — номер
    /// запроса, по нему придёт ответ.
    fn request(&mut self, method: &str, params: Json, kind: ReqKind) -> i64 {
        let id = self.next_id;
        self.next_id += 1;
        self.pending.insert(id, kind);
        let m = Json::obj(vec![("jsonrpc", Json::s("2.0")), ("id", Json::i(id)), ("method", Json::s(method)), ("params", params)]);
        self.send_or_queue(m);
        id
    }

    /// Отменить запрошенные символы или убрать запрос из очереди запуска.
    pub(crate) fn cancel_symbol_request(&mut self, id: i64) {
        if matches!(self.pending.get(&id), Some(ReqKind::DocumentSymbol | ReqKind::WorkspaceSymbol)) {
            self.pending.remove(&id);
            self.symbol_files.remove(&id);
            if self.ready {
                self.notify("$/cancelRequest", Json::obj(vec![("id", Json::i(id))]));
            } else {
                self.queued.retain(|message| message.int("id", -1) != id);
            }
        }
    }

    /// Отправить уведомление (без ответа).
    fn notify(&mut self, method: &str, params: Json) {
        let m = Json::obj(vec![("jsonrpc", Json::s("2.0")), ("method", Json::s(method)), ("params", params)]);
        self.send_or_queue(m);
    }

    /// `TextDocumentIdentifier` для файла.
    fn doc_id(p: &Path) -> Json {
        Json::obj(vec![("uri", Json::s(&path_to_uri(p)))])
    }

    /// Открыт ли документ на сервере.
    pub fn is_open(&self, p: &Path) -> bool {
        self.docs.contains_key(p)
    }

    /// Документы, открытые на сервере.
    pub fn open_docs(&self) -> Vec<PathBuf> {
        self.docs.keys().cloned().collect()
    }

    /// Сообщить серверу об открытии документа с текстом `text` (версия 1).
    pub fn did_open(&mut self, p: &Path, text: &str) {
        self.docs.insert(p.to_path_buf(), 1);
        let item = Json::obj(vec![
            ("uri", Json::s(&path_to_uri(p))),
            ("languageId", Json::s(&self.language)),
            ("version", Json::i(1)),
            ("text", Json::s(text)),
        ]);
        self.notify("textDocument/didOpen", Json::obj(vec![("textDocument", item)]));
    }

    /// Новое содержимое документа (полная синхронизация).
    pub fn did_change(&mut self, p: &Path, text: &str) {
        let v = self.docs.get(p).copied().unwrap_or(0) + 1;
        self.docs.insert(p.to_path_buf(), v);
        let id = Json::obj(vec![("uri", Json::s(&path_to_uri(p))), ("version", Json::i(v))]);
        self.notify(
            "textDocument/didChange",
            Json::obj(vec![("textDocument", id), ("contentChanges", Json::Arr(vec![Json::obj(vec![("text", Json::s(text))])]))]),
        );
    }

    /// Сообщить о сохранении документа (`didSave`): rust-analyzer запускает проверку.
    pub fn did_save(&mut self, p: &Path) {
        self.notify("textDocument/didSave", Json::obj(vec![("textDocument", Self::doc_id(p))]));
    }

    /// Сообщить о закрытии документа (`didClose`).
    pub fn did_close(&mut self, p: &Path) {
        self.docs.remove(p);
        self.notify("textDocument/didClose", Json::obj(vec![("textDocument", Self::doc_id(p))]));
    }

    /// Параметры «документ + позиция» для запросов по месту курсора.
    fn pos_params(p: &Path, pos: LPos) -> Vec<(&'static str, Json)> {
        vec![("textDocument", Self::doc_id(p)), ("position", pos_json(pos))]
    }

    /// Запросить подсказку для позиции (`textDocument/hover`); результат — номер запроса.
    pub fn hover(&mut self, p: &Path, pos: LPos) -> i64 {
        self.request("textDocument/hover", Json::obj(Self::pos_params(p, pos)), ReqKind::Hover)
    }

    /// Запросить варианты дополнения; `trigger` — набранный символ (`.`, `:`),
    /// `None` — вызов вручную (Ctrl+Space). Результат — номер запроса.
    pub fn completion(&mut self, p: &Path, pos: LPos, trigger: Option<char>) -> i64 {
        let mut v = Self::pos_params(p, pos);
        v.push((
            "context",
            match trigger {
                Some(c) => Json::obj(vec![("triggerKind", Json::i(2)), ("triggerCharacter", Json::s(&c.to_string()))]),
                None => Json::obj(vec![("triggerKind", Json::i(1))]),
            },
        ));
        self.request("textDocument/completion", Json::obj(v), ReqKind::Completion)
    }

    /// Догрузить вариант дополнения (`completionItem/resolve`) — ради
    /// `additionalTextEdits` (например, `use` для элемента из другого крейта).
    pub fn resolve_completion(&mut self, item: &Json) -> i64 {
        self.request("completionItem/resolve", item.clone(), ReqKind::CompletionResolve)
    }

    /// Перейти к определению (`textDocument/definition`); результат — номер запроса.
    pub fn definition(&mut self, p: &Path, pos: LPos) -> i64 {
        self.request("textDocument/definition", Json::obj(Self::pos_params(p, pos)), ReqKind::Definition)
    }

    /// Найти ссылки вместе с объявлением (`textDocument/references`); результат —
    /// номер запроса.
    pub fn references(&mut self, p: &Path, pos: LPos) -> i64 {
        let mut v = Self::pos_params(p, pos);
        v.push(("context", Json::obj(vec![("includeDeclaration", Json::Bool(true))])));
        self.request("textDocument/references", Json::obj(v), ReqKind::References)
    }

    /// Подсказки в тексте для строк `0..lines` документа.
    pub fn inlay_hints(&mut self, p: &Path, lines: usize) -> i64 {
        let r = LRange { start: LPos::default(), end: LPos { line: lines, col: 0 } };
        self.request("textDocument/inlayHint", Json::obj(vec![("textDocument", Self::doc_id(p)), ("range", range_json(r))]), ReqKind::InlayHint)
    }

    /// Быстрые исправления для диапазона `r` с диагностиками в нём.
    pub fn code_actions(&mut self, p: &Path, r: LRange, diags: &[Diagnostic]) -> i64 {
        let d: Vec<Json> = diags
            .iter()
            .map(|d| {
                let mut v = vec![("range", range_json(d.range)), ("severity", Json::i(d.severity as i64)), ("message", Json::s(&d.message))];
                if !d.code.is_empty() {
                    v.push(("code", Json::s(&d.code)));
                }
                if !d.source.is_empty() {
                    v.push(("source", Json::s(&d.source)));
                }
                Json::obj(v)
            })
            .collect();
        let params = Json::obj(vec![
            ("textDocument", Self::doc_id(p)),
            ("range", range_json(r)),
            ("context", Json::obj(vec![("diagnostics", Json::Arr(d)), ("triggerKind", Json::i(1))])),
        ]);
        self.request("textDocument/codeAction", params, ReqKind::CodeAction)
    }

    /// Символы документа (иерархия или плоский список).
    pub(crate) fn folding_ranges(&mut self, path: &Path) -> i64 {
        self.request("textDocument/foldingRange", Json::obj(vec![("textDocument", Self::doc_id(path))]), ReqKind::FoldingRange)
    }

    pub fn document_symbols(&mut self, p: &Path) -> i64 {
        let id = self.request("textDocument/documentSymbol", Json::obj(vec![("textDocument", Self::doc_id(p))]), ReqKind::DocumentSymbol);
        self.symbol_files.insert(id, p.to_path_buf());
        id
    }

    /// Символы проекта по запросу (`query` — часть имени).
    pub fn workspace_symbols(&mut self, query: &str) -> i64 {
        self.request("workspace/symbol", Json::obj(vec![("query", Json::s(query))]), ReqKind::WorkspaceSymbol)
    }

    /// Переименовать символ в позиции `pos` в `new_name`.
    pub fn rename(&mut self, p: &Path, pos: LPos, new_name: &str) -> i64 {
        let mut v = Self::pos_params(p, pos);
        v.push(("newName", Json::s(new_name)));
        self.request("textDocument/rename", Json::obj(v), ReqKind::Rename)
    }

    /// Подсказка сигнатуры для позиции внутри скобок вызова.
    pub fn signature_help(&mut self, p: &Path, pos: LPos) -> i64 {
        self.request("textDocument/signatureHelp", Json::obj(Self::pos_params(p, pos)), ReqKind::SignatureHelp)
    }

    /// Ответить на запрос сервера.
    fn reply(&mut self, id: &Json, result: Json) {
        let m = Json::obj(vec![("jsonrpc", Json::s("2.0")), ("id", id.clone()), ("result", result)]);
        self.send(&m);
    }

    /// Забрать события от сервера.
    pub fn poll(&mut self) -> Vec<LspEvent> {
        let mut out = Vec::new();
        if self.transport_failed {
            return out;
        }
        if let Some(error) = self.transport_error.take().or_else(|| self.write_errors.try_recv().ok()) {
            self.transport_failed = true;
            self.ready = false;
            self.pending.clear();
            self.queued.clear();
            let _ = self.child.kill();
            out.push(LspEvent::Message(error));
            out.push(LspEvent::Exited);
            return out;
        }
        while let Ok(m) = self.rx.try_recv() {
            let Some(m) = m else {
                out.push(LspEvent::Exited);
                break;
            };
            self.handle(m, &mut out);
        }
        out
    }

    /// Разобрать сообщение сервера: ответить на его запросы к клиенту, принять
    /// уведомления (диагностика, прогресс, сообщения) и ответы на наши запросы.
    fn handle(&mut self, m: Json, out: &mut Vec<LspEvent>) {
        let method = m.str("method");
        let id = m.get("id").cloned();
        // Запрос сервера к клиенту.
        if let (false, Some(id)) = (method.is_empty(), &id) {
            let id = id.clone();
            let result = match method.as_str() {
                // Настройки: по одной «по умолчанию» на каждый запрошенный раздел.
                // rust-analyzer ждёт null; crates-lsp разбирает раздел как
                // объект настроек — пустой значит «по умолчанию».
                "workspace/configuration" => {
                    let dflt = if self.language == "rust" { Json::Null } else { Json::obj(vec![]) };
                    Json::Arr(m.get("params").map(|p| p.arr("items")).unwrap_or(&[]).iter().map(|_| dflt.clone()).collect())
                }
                // Подсказки устарели (crates-lsp получил версии с crates.io).
                "workspace/inlayHint/refresh" => {
                    out.push(LspEvent::RefreshHints);
                    Json::Null
                }
                _ => Json::Null,
            };
            self.reply(&id, result);
            return;
        }
        // Уведомление.
        if !method.is_empty() {
            let params = m.get("params").cloned().unwrap_or(Json::Null);
            match method.as_str() {
                "textDocument/publishDiagnostics" => {
                    let (path, items) = parse_diagnostics(&params);
                    out.push(LspEvent::Diagnostics { path, items });
                }
                "$/progress" => {
                    let token = match params.get("token") {
                        Some(Json::Str(s)) => s.clone(),
                        Some(Json::Num(n)) => n.to_string(),
                        _ => String::new(),
                    };
                    let v = params.get("value").cloned().unwrap_or(Json::Null);
                    match v.str("kind").as_str() {
                        "begin" => {
                            let t = v.str("title");
                            self.progress.insert(token, t.clone());
                            out.push(LspEvent::Progress { title: t, percent: v.get("percentage").and_then(|x| x.as_i64()), done: false });
                        }
                        "report" => {
                            let t = self.progress.get(&token).cloned().unwrap_or_default();
                            let msg = v.str("message");
                            let title = if msg.is_empty() { t } else { format!("{} {}", t, msg) };
                            out.push(LspEvent::Progress { title, percent: v.get("percentage").and_then(|x| x.as_i64()), done: false });
                        }
                        "end" => {
                            let t = self.progress.remove(&token).unwrap_or_default();
                            out.push(LspEvent::Progress { title: t, percent: None, done: self.progress.is_empty() });
                        }
                        _ => {}
                    }
                }
                "window/showMessage" => out.push(LspEvent::Message(params.str("message"))),
                "window/logMessage" if params.int("type", 4) == 1 => out.push(LspEvent::Message(params.str("message"))),
                _ => {}
            }
            return;
        }
        // Ответ на наш запрос.
        let Some(id) = id.and_then(|i| i.as_i64()) else { return };
        let kind = self.pending.remove(&id).unwrap_or(ReqKind::Other);
        if let Some(err) = m.get("error") {
            out.push(LspEvent::Error { id, message: err.str("message") });
            return;
        }
        let result = m.get("result").cloned().unwrap_or(Json::Null);
        match kind {
            ReqKind::Initialize => {
                let caps = result.get("capabilities").cloned().unwrap_or(Json::Null);
                self.encoding = match caps.str("positionEncoding").as_str() {
                    "utf-32" => Encoding::Utf32,
                    "utf-8" => Encoding::Utf8,
                    _ => Encoding::Utf16,
                };
                let has = |k: &str| matches!(caps.get(k), Some(Json::Bool(true)) | Some(Json::Obj(_)));
                self.has_inlay_hints = has("inlayHintProvider");
                self.has_folding_ranges = has("foldingRangeProvider");
                self.has_code_actions = has("codeActionProvider");
                self.has_hover = has("hoverProvider");
                self.ready = true;
                let init = Json::obj(vec![("jsonrpc", Json::s("2.0")), ("method", Json::s("initialized")), ("params", Json::obj(vec![]))]);
                self.send(&init);
                for q in std::mem::take(&mut self.queued) {
                    self.send(&q);
                }
                let name = result.get("serverInfo").map(|s| format!("{} {}", s.str("name"), s.str("version"))).unwrap_or_default();
                out.push(LspEvent::Ready { name: name.trim().to_string() });
            }
            ReqKind::Completion => {
                out.push(LspEvent::Completion { id, items: parse_completion(&result), incomplete: result.bool("isIncomplete", false) })
            }
            ReqKind::Hover => {
                let (text, markdown) = parse_hover(&result);
                out.push(LspEvent::Hover { id, text, markdown });
            }
            ReqKind::CompletionResolve => out.push(LspEvent::CompletionResolved { id, edits: parse_text_edits(result.arr("additionalTextEdits")) }),
            ReqKind::Definition | ReqKind::References => out.push(LspEvent::Locations { id, items: parse_locations(&result) }),
            ReqKind::FoldingRange => {
                let ranges = match &result {
                    Json::Arr(items) => items.iter().filter_map(|item| {
                        let start = usize::try_from(item.get("startLine")?.as_i64()?).ok()?;
                        let end = usize::try_from(item.get("endLine")?.as_i64()?).ok()?;
                        (start < end).then_some((start, end))
                    }).collect(),
                    _ => Vec::new(),
                };
                out.push(LspEvent::FoldingRanges { id, ranges });
            }
            ReqKind::InlayHint => out.push(LspEvent::InlayHints { id, items: parse_inlay_hints(&result) }),
            ReqKind::CodeAction => out.push(LspEvent::CodeActions { id, items: parse_code_actions(&result) }),
            ReqKind::DocumentSymbol => {
                let file = self.symbol_files.remove(&id);
                out.push(LspEvent::Symbols { id, items: parse_symbols(&result, file.as_deref()) })
            }
            ReqKind::WorkspaceSymbol => out.push(LspEvent::Symbols { id, items: parse_symbols(&result, None) }),
            ReqKind::Rename => out.push(LspEvent::Rename { id, edits: parse_workspace_edit(&result) }),
            ReqKind::SignatureHelp => out.push(LspEvent::Signature { id, text: parse_signature(&result) }),
            ReqKind::Shutdown | ReqKind::Other => {}
        }
    }

    /// Вежливо остановить сервер (shutdown → exit), затем — принудительно.
    pub fn stop(mut self) {
        if self.ready {
            let id = self.next_id;
            self.pending.insert(id, ReqKind::Shutdown);
            let m = Json::obj(vec![("jsonrpc", Json::s("2.0")), ("id", Json::i(id)), ("method", Json::s("shutdown")), ("params", Json::Null)]);
            self.send(&m);
            let t0 = Instant::now();
            while t0.elapsed() < Duration::from_millis(500) {
                if let Ok(Some(m)) = self.rx.recv_timeout(Duration::from_millis(50)) {
                    if m.get("id").and_then(|i| i.as_i64()) == Some(id) {
                        break;
                    }
                }
            }
            let e = Json::obj(vec![("jsonrpc", Json::s("2.0")), ("method", Json::s("exit")), ("params", Json::Null)]);
            self.send(&e);
        }
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_millis(500) {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
