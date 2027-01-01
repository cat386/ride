//! Учебный сервер LSP для тестов RIDE.
//!
//! Говорит на том же протоколе, что rust-analyzer (JSON-RPC через
//! stdin/stdout, заголовок Content-Length), но «понимает» код очень
//! просто — этого достаточно, чтобы проверить клиент и среду:
//! * диагностика: слово `ОШИБКА` в строке — ошибка, `warn_me` — предупреждение;
//!   для документов не на Rust сообщение начинается с `[languageId]`
//!   (так тесты видят, какому серверу какой файл достался);
//! * дополнение: всегда `push_str` (сниппет с textEdit), `len`, `capacity`;
//! * определение: строка `fn <слово>` в любом открытом документе;
//! * ссылки: все вхождения слова целиком во всех открытых документах;
//! * дополнение вне «.» (набор имени): неполный список (`isIncomplete`) —
//!   `helper` и `HashMap` с номером запроса в подробностях; у `HashMap` есть
//!   `data`, а `use std::collections::HashMap;` приходит только в ответ на
//!   `completionItem/resolve` (как flyimport у rust-analyzer);
//! * подсказки в тексте: в конце каждой строки с `= "` — `✓ fake N`, где N —
//!   номер запроса подсказок (строки со словом `old` — `❌` и версия
//!   частями надписи, как у crates-lsp);
//! * после `didSave` сервер сам просит клиента обновить подсказки
//!   (`workspace/inlayHint/refresh`);
//! * быстрые исправления для строки со словом `ОШИБКА`: «Заменить ОШИБКА на
//!   ок» (`changes`, предпочтительное), «Удалить строку» (`documentChanges`)
//!   и действие с одной лишь командой (клиент должен его отбросить).
//!
//! * символы документа: каждая `fn имя` — функция (иерархия: вложенные в
//!   `mod имя {` — дети модуля); символы проекта — `fn`, где имя содержит запрос;
//! * переименование: все вхождения слова целиком во всех открытых документах;
//! * подсказка сигнатуры: слово перед открытой скобкой и строка `fn слово(…)`
//!   в любом документе; активный параметр — по числу запятых до курсора.
//!
//! Перед ответом на initialize сервер сам спрашивает клиента
//! (`workspace/configuration`, `window/workDoneProgress/create`) и
//! сообщает ход «индексации» — клиент обязан это пережить.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};

use ride::json::{self, Json};

/// Прочитать сообщение LSP из stdin (`None` — поток закрыт).
fn read<R: BufRead>(r: &mut R) -> Option<Json> {
    let mut len = 0usize;
    loop {
        let mut l = String::new();
        if r.read_line(&mut l).ok()? == 0 {
            return None;
        }
        let t = l.trim_end();
        if t.is_empty() {
            break;
        }
        if let Some(v) = t.strip_prefix("Content-Length:") {
            len = v.trim().parse().ok()?;
        }
    }
    let mut b = vec![0; len];
    r.read_exact(&mut b).ok()?;
    json::parse(&String::from_utf8_lossy(&b)).ok()
}

/// Отправить сообщение в stdout с заголовком `Content-Length`.
fn send(m: Json) {
    let body = m.to_compact();
    let mut out = std::io::stdout().lock();
    let _ = write!(out, "Content-Length: {}\r\n\r\n{}", body.len(), body);
    let _ = out.flush();
}

/// Ответить на запрос `id`.
fn reply(id: &Json, result: Json) {
    send(Json::obj(vec![("jsonrpc", Json::s("2.0")), ("id", id.clone()), ("result", result)]));
}

/// Отправить уведомление клиенту.
fn notify(method: &str, params: Json) {
    send(Json::obj(vec![("jsonrpc", Json::s("2.0")), ("method", Json::s(method)), ("params", params)]));
}

/// Позиция LSP.
fn pos(line: usize, col: usize) -> Json {
    Json::obj(vec![("line", Json::i(line as i64)), ("character", Json::i(col as i64))])
}

/// Диапазон в одной строке: столбцы `a..b`.
fn range(line: usize, a: usize, b: usize) -> Json {
    Json::obj(vec![("start", pos(line, a)), ("end", pos(line, b))])
}

/// Символ имени.
fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Слово в позиции (столбцы — в символах: сервер выбирает utf-32).
fn word_at(text: &str, line: usize, col: usize) -> String {
    let l: Vec<char> = text.lines().nth(line).unwrap_or("").chars().collect();
    let mut a = col.min(l.len());
    while a > 0 && is_ident(l[a - 1]) {
        a -= 1;
    }
    let mut b = col.min(l.len());
    while b < l.len() && is_ident(l[b]) {
        b += 1;
    }
    l[a..b].iter().collect()
}

/// Все вхождения слова целиком: (строка, столбец).
fn occurrences(text: &str, word: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let w: Vec<char> = word.chars().collect();
    if w.is_empty() {
        return out;
    }
    for (li, line) in text.lines().enumerate() {
        let c: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i + w.len() <= c.len() {
            if c[i..i + w.len()] == w[..] && (i == 0 || !is_ident(c[i - 1])) && (i + w.len() == c.len() || !is_ident(c[i + w.len()])) {
                out.push((li, i));
                i += w.len();
            } else {
                i += 1;
            }
        }
    }
    out
}

/// Отправить диагностику документа (первая версия).
fn publish(uri: &str, text: &str, lang: &str) {
    publish_revision(uri, text, lang, 0);
}

/// Отправить диагностику: «ОШИБКА» — ошибка, «warn_me» — предупреждение;
/// `revision` отличает повторные публикации после сохранения.
fn publish_revision(uri: &str, text: &str, lang: &str, revision: usize) {
    let mut diags = Vec::new();
    let tag = if lang == "rust" { String::new() } else { format!("[{}] ", lang) };
    for (word, sev, msg) in [("ОШИБКА", 1, "найдена ОШИБКА"), ("warn_me", 2, "предупреждение warn_me")] {
        let msg = format!("{}{}", tag, msg);
        for (l, c) in occurrences(text, word) {
            diags.push(Json::obj(vec![
                ("range", range(l, c, c + word.chars().count())),
                ("severity", Json::i(sev)),
                ("code", Json::s("E9999")),
                ("source", Json::s("fake")),
                ("message", Json::s(&msg)),
            ]));
        }
    }
    if text.contains("diagnostic-hover-fixture") {
        diags.clear();
        if revision < 2 {
            let long = (0..20).map(|n| format!("detail {n}\n")).collect::<String>();
            for (line, start, end, sev, code, message) in [
                (4, 3, 7, 2, Json::i(42), format!("**warning** revision {revision}\n{long}")),
                (4, 4, 6, 1, Json::s("E0001"), "`error` overlaps".into()),
                (5, 0, 4, 2, Json::s("WSPACE"), "space warning".into()),
                (0, 20, 20, 1, Json::s("EEOL"), "end of line".into()),
                (3, 0, 0, 1, Json::s("EEMPTY"), "empty line".into()),
            ] {
                diags.push(Json::obj(vec![
                    ("range", range(line, start, end)),
                    ("severity", Json::i(sev)),
                    ("code", code),
                    ("source", Json::s("fixture")),
                    ("message", Json::s(&message)),
                ]));
            }
        }
    }
    notify("textDocument/publishDiagnostics", Json::obj(vec![("uri", Json::s(uri)), ("diagnostics", Json::Arr(diags))]));
}

/// Поддельный сервер LSP для тестов: отвечает на запросы предсказуемо
/// (дополнение, переходы, подсказки, исправления, переименование). С флагом
/// `--stall-stdin` не читает вход — для проверки зависшего сервера.
fn main() {
    if std::env::args().any(|arg| arg == "--stall-stdin") {
        std::thread::sleep(std::time::Duration::from_secs(5));
        return;
    }
    let mut docs: HashMap<String, String> = HashMap::new();
    let mut langs: HashMap<String, String> = HashMap::new();
    let mut r = BufReader::new(std::io::stdin().lock());
    let mut saves: HashMap<String, usize> = HashMap::new();
    let mut next = 1000;
    let mut hint_no = 0;
    let mut compl_no = 0;
    while let Some(m) = read(&mut r) {
        let method = m.str("method");
        let id = m.get("id").cloned();
        let p = m.get("params").cloned().unwrap_or(Json::Null);
        let doc_uri = p.get("textDocument").map(|t| t.str("uri")).unwrap_or_default();
        let at = p.get("position").map(|x| (x.int("line", 0) as usize, x.int("character", 0) as usize)).unwrap_or((0, 0));
        match method.as_str() {
            "initialize" => {
                // Вопросы к клиенту до ответа: клиент должен на них ответить.
                for (meth, params) in [
                    ("workspace/configuration", json::parse(r#"{"items":[{"section":"rust-analyzer"}]}"#).unwrap()),
                    ("window/workDoneProgress/create", json::parse(r#"{"token":"idx"}"#).unwrap()),
                ] {
                    next += 1;
                    send(Json::obj(vec![("jsonrpc", Json::s("2.0")), ("id", Json::i(next)), ("method", Json::s(meth)), ("params", params)]));
                }
                notify("$/progress", json::parse(r#"{"token":"idx","value":{"kind":"begin","title":"Indexing","percentage":0}}"#).unwrap());
                notify("$/progress", json::parse(r#"{"token":"idx","value":{"kind":"end"}}"#).unwrap());
                let offered = p.get("capabilities").and_then(|c| c.get("general")).map(|g| g.strings("positionEncodings")).unwrap_or_default();
                let enc = if offered.iter().any(|e| e == "utf-32") { "utf-32" } else { "utf-16" };
                let caps = json::parse(&format!(
                    r#"{{"positionEncoding":"{}","textDocumentSync":1,"completionProvider":{{"triggerCharacters":[".",":"]}},"hoverProvider":true,"definitionProvider":true,"referencesProvider":true,"inlayHintProvider":true,"foldingRangeProvider":true,"documentSymbolProvider":true,"workspaceSymbolProvider":true,"renameProvider":true,"signatureHelpProvider":{{"triggerCharacters":["(",","]}},"codeActionProvider":{{"codeActionKinds":["quickfix"]}}}}"#,
                    enc
                ))
                .unwrap();
                reply(
                    id.as_ref().unwrap(),
                    Json::obj(vec![
                        ("capabilities", caps),
                        ("serverInfo", Json::obj(vec![("name", Json::s("fake-lsp")), ("version", Json::s("1.0"))])),
                    ]),
                );
            }
            "textDocument/didOpen" => {
                let t = p.get("textDocument").cloned().unwrap_or(Json::Null);
                docs.insert(t.str("uri"), t.str("text"));
                langs.insert(t.str("uri"), t.str("languageId"));
                publish(&t.str("uri"), &t.str("text"), &t.str("languageId"));
            }
            "textDocument/didChange" => {
                let text = p.arr("contentChanges").last().map(|c| c.str("text")).unwrap_or_default();
                docs.insert(doc_uri.clone(), text.clone());
                publish(&doc_uri, &text, langs.get(&doc_uri).map(|s| s.as_str()).unwrap_or("rust"));
            }
            "textDocument/didSave" => {
                next += 1;
                send(Json::obj(vec![("jsonrpc", Json::s("2.0")), ("id", Json::i(next)), ("method", Json::s("workspace/inlayHint/refresh"))]));
                let revision = saves.entry(doc_uri.clone()).or_default();
                *revision += 1;
                publish_revision(
                    &doc_uri,
                    docs.get(&doc_uri).map(String::as_str).unwrap_or(""),
                    langs.get(&doc_uri).map(String::as_str).unwrap_or("rust"),
                    *revision,
                );
            }
            "textDocument/didClose" => {
                docs.remove(&doc_uri);
                langs.remove(&doc_uri);
            }
            "textDocument/completion" => {
                let text = docs.get(&doc_uri).cloned().unwrap_or_default();
                // Только левая часть слова (до курсора) — её заменяет textEdit.
                let l: Vec<char> = text.lines().nth(at.0).unwrap_or("").chars().collect();
                let mut a = at.1.min(l.len());
                while a > 0 && is_ident(l[a - 1]) {
                    a -= 1;
                }
                compl_no += 1;
                // Не после «.» — имена из области видимости, список неполный.
                if a == 0 || l[a - 1] != '.' {
                    let items = Json::Arr(vec![
                        Json::obj(vec![
                            ("label", Json::s("helper")),
                            ("kind", Json::i(3)),
                            ("detail", Json::s(&format!("fn() -> i32 #{}", compl_no))),
                            ("textEdit", Json::obj(vec![("range", range(at.0, a, at.1)), ("newText", Json::s("helper"))])),
                        ]),
                        Json::obj(vec![
                            ("label", Json::s("HashMap")),
                            ("kind", Json::i(22)),
                            ("labelDetails", Json::obj(vec![("description", Json::s(&format!("std::collections #{}", compl_no)))])),
                            ("textEdit", Json::obj(vec![("range", range(at.0, a, at.1)), ("newText", Json::s("HashMap"))])),
                            ("data", Json::obj(vec![("import", Json::s("std::collections::HashMap"))])),
                        ]),
                    ]);
                    reply(id.as_ref().unwrap(), Json::obj(vec![("isIncomplete", Json::Bool(true)), ("items", items)]));
                    continue;
                }
                let items = Json::Arr(vec![
                    Json::obj(vec![
                        ("label", Json::s("push_str(…)")),
                        ("filterText", Json::s("push_str")),
                        ("kind", Json::i(2)),
                        ("detail", Json::s("fn(&mut self, &str)")),
                        ("insertTextFormat", Json::i(2)),
                        ("sortText", Json::s("1")),
                        ("textEdit", Json::obj(vec![("range", range(at.0, a, at.1)), ("newText", Json::s("push_str(${1:s})$0"))])),
                    ]),
                    Json::obj(vec![("label", Json::s("len")), ("kind", Json::i(2)), ("insertText", Json::s("len()")), ("sortText", Json::s("2"))]),
                    Json::obj(vec![("label", Json::s("capacity")), ("kind", Json::i(2)), ("sortText", Json::s("3"))]),
                ]);
                reply(id.as_ref().unwrap(), Json::obj(vec![("isIncomplete", Json::Bool(false)), ("items", items)]));
            }
            "completionItem/resolve" => {
                // Вариант с data.import — тот же вариант с `use` в начале файла.
                let mut item = p.clone();
                if let (Some(imp), Json::Obj(fields)) = (p.get("data").map(|d| d.str("import")), &mut item) {
                    let edit = Json::obj(vec![("range", range(0, 0, 0)), ("newText", Json::s(&format!("use {};\n", imp)))]);
                    fields.push(("additionalTextEdits".into(), Json::Arr(vec![edit])));
                }
                reply(id.as_ref().unwrap(), item);
            }
            "textDocument/hover" => {
                std::thread::sleep(std::time::Duration::from_millis(150));
                let word = word_at(docs.get(&doc_uri).map(String::as_str).unwrap_or(""), at.0, at.1);
                let result = if word == "helper" {
                    Json::obj(vec![(
                        "contents",
                        Json::obj(vec![("kind", Json::s("plaintext")), ("value", Json::s("fn helper() -> i32\nHelper documentation"))]),
                    )])
                } else if word == "main" {
                    let text = format!(
                        "# Main\n\n**Entry** *point* `main` [docs](https://example.org)\n\n```rust\nfn main()\n```\n\n{}",
                        (0..25).map(|n| format!("- item {n}\n")).collect::<String>()
                    );
                    Json::obj(vec![("contents", Json::obj(vec![("kind", Json::s("markdown")), ("value", Json::s(&text))]))])
                } else {
                    Json::Null
                };
                if let Some(id) = &id {
                    reply(id, result);
                }
            }
            "textDocument/definition" => {
                let text = docs.get(&doc_uri).cloned().unwrap_or_default();
                let w = word_at(&text, at.0, at.1);
                let mut res = Json::Null;
                for (uri, t) in &docs {
                    for (l, c) in occurrences(t, &w) {
                        let line = t.lines().nth(l).unwrap_or("");
                        let before: String = line.chars().take(c).collect();
                        if before.trim_end().ends_with("fn") {
                            res = Json::obj(vec![("uri", Json::s(uri)), ("range", range(l, c, c + w.chars().count()))]);
                        }
                    }
                }
                reply(id.as_ref().unwrap(), res);
            }
            "textDocument/references" => {
                let text = docs.get(&doc_uri).cloned().unwrap_or_default();
                let w = word_at(&text, at.0, at.1);
                let mut v = Vec::new();
                let mut uris: Vec<&String> = docs.keys().collect();
                uris.sort();
                for uri in uris {
                    for (l, c) in occurrences(&docs[uri], &w) {
                        v.push(Json::obj(vec![("uri", Json::s(uri)), ("range", range(l, c, c + w.chars().count()))]));
                    }
                }
                reply(id.as_ref().unwrap(), Json::Arr(v));
            }
            "textDocument/inlayHint" => {
                hint_no += 1;
                let text = docs.get(&doc_uri).cloned().unwrap_or_default();
                let mut v = Vec::new();
                for (li, line) in text.lines().enumerate() {
                    if !line.contains("= \"") {
                        continue;
                    }
                    let end = pos(li, line.chars().count());
                    let label = if line.contains("old") {
                        Json::Arr(vec![Json::obj(vec![("value", Json::s("❌ "))]), Json::obj(vec![("value", Json::s("9.9.9"))])])
                    } else {
                        Json::s(&format!("✓ fake {}", hint_no))
                    };
                    v.push(Json::obj(vec![("position", end), ("label", label), ("paddingLeft", Json::Bool(true))]));
                }
                reply(id.as_ref().unwrap(), Json::Arr(v));
            }
            "textDocument/codeAction" => {
                let text = docs.get(&doc_uri).cloned().unwrap_or_default();
                let line_no = p.get("range").and_then(|r| r.get("start")).map(|s| s.int("line", 0) as usize).unwrap_or(0);
                let line = text.lines().nth(line_no).unwrap_or("");
                let mut v = Vec::new();
                if let Some((_, c)) = occurrences(line, "ОШИБКА").first() {
                    let fix = Json::obj(vec![(
                        doc_uri.as_str(),
                        Json::Arr(vec![Json::obj(vec![("range", range(line_no, *c, c + 6)), ("newText", Json::s("ок"))])]),
                    )]);
                    let del = Json::obj(vec![
                        ("textDocument", Json::obj(vec![("uri", Json::s(&doc_uri)), ("version", Json::Null)])),
                        (
                            "edits",
                            Json::Arr(vec![Json::obj(vec![
                                ("range", Json::obj(vec![("start", pos(line_no, 0)), ("end", pos(line_no + 1, 0))])),
                                ("newText", Json::s("")),
                            ])]),
                        ),
                    ]);
                    v.push(Json::obj(vec![
                        ("title", Json::s("Только команда")),
                        ("command", Json::obj(vec![("title", Json::s("x")), ("command", Json::s("fake.x"))])),
                    ]));
                    v.push(Json::obj(vec![
                        ("title", Json::s("Удалить строку")),
                        ("kind", Json::s("refactor")),
                        ("edit", Json::obj(vec![("documentChanges", Json::Arr(vec![del]))])),
                    ]));
                    v.push(Json::obj(vec![
                        ("title", Json::s("Заменить ОШИБКА на ок")),
                        ("kind", Json::s("quickfix")),
                        ("isPreferred", Json::Bool(true)),
                        ("edit", Json::obj(vec![("changes", fix)])),
                    ]));
                }
                reply(id.as_ref().unwrap(), Json::Arr(v));
            }
            "textDocument/foldingRange" => {
                let text = docs.get(&doc_uri).map_or("", String::as_str);
                let mut start = None;
                let mut ranges = Vec::new();
                for (line, text) in text.lines().enumerate() {
                    match text.trim() {
                        "// LSP fold start" => start = Some(line),
                        "// LSP fold end" => {
                            if let Some(first) = start.take() {
                                ranges.push(Json::obj(vec![
                                    ("startLine", Json::i(first as i64)),
                                    ("endLine", Json::i(line as i64)),
                                ]));
                            }
                        }
                        _ => {}
                    }
                }
                reply(id.as_ref().unwrap(), Json::Arr(ranges));
            }
            "textDocument/documentSymbol" => {
                let text = docs.get(&doc_uri).cloned().unwrap_or_default();
                // Иерархия: функции верхнего уровня и модули с функциями внутри.
                let mut top: Vec<Json> = Vec::new();
                let mut module: Option<(String, usize, Vec<Json>)> = None;
                let lines: Vec<_> = text.lines().collect();
                for (li, line) in lines.iter().enumerate() {
                    let t = line.trim_start();
                    let col = line.chars().count() - t.chars().count();
                    let end = if t.contains('{') && !t.contains('}') {
                        lines.iter().enumerate().skip(li + 1).find(|(_, next)| {
                            let trimmed = next.trim_start();
                            trimmed.starts_with('}') && next.len() - trimmed.len() == col
                        }).map_or(li, |(end, _)| end)
                    } else {
                        li
                    };
                    let item = |name: &str, kind: i64, start: usize, children: Vec<Json>| {
                        let r = range(li, start, start + name.chars().count());
                        let body = Json::obj(vec![("start", pos(li, col)), ("end", pos(end, lines[end].chars().count()))]);
                        Json::obj(vec![
                            ("name", Json::s(name)),
                            ("kind", Json::i(kind)),
                            ("range", body),
                            ("selectionRange", r),
                            ("children", Json::Arr(children)),
                        ])
                    };
                    if let Some(rest) = t.strip_prefix("mod ") {
                        let name: String = rest.chars().take_while(|c| is_ident(*c)).collect();
                        module = Some((name, li, Vec::new()));
                    } else if let Some(rest) = t.strip_prefix("fn ") {
                        let name: String = rest.chars().take_while(|c| is_ident(*c)).collect();
                        let f = item(&name, 12, col + 3, vec![]);
                        match &mut module {
                            Some((_, _, kids)) if col > 0 => kids.push(f),
                            _ => top.push(f),
                        }
                    } else if t.starts_with('}') && col == 0 {
                        if let Some((name, at, kids)) = module.take() {
                            let r = range(at, 4, 4 + name.chars().count());
                            let body = Json::obj(vec![("start", pos(at, 0)), ("end", pos(li, 1))]);
                            top.push(Json::obj(vec![
                                ("name", Json::s(&name)),
                                ("kind", Json::i(2)),
                                ("range", body),
                                ("selectionRange", r),
                                ("children", Json::Arr(kids)),
                            ]));
                        }
                    }
                }
                reply(id.as_ref().unwrap(), Json::Arr(top));
            }
            "workspace/symbol" => {
                let q = p.str("query").to_lowercase();
                let mut v = Vec::new();
                let mut uris: Vec<&String> = docs.keys().collect();
                uris.sort();
                for uri in uris {
                    for (li, line) in docs[uri].lines().enumerate() {
                        let t = line.trim_start();
                        if let Some(rest) = t.strip_prefix("fn ") {
                            let name: String = rest.chars().take_while(|c| is_ident(*c)).collect();
                            if name.to_lowercase().contains(&q) {
                                let col = line.chars().count() - t.chars().count() + 3;
                                let loc = Json::obj(vec![("uri", Json::s(uri)), ("range", range(li, col, col + name.chars().count()))]);
                                v.push(Json::obj(vec![
                                    ("name", Json::s(&name)),
                                    ("kind", Json::i(12)),
                                    ("location", loc),
                                    ("containerName", Json::s("demo")),
                                ]));
                            }
                        }
                    }
                }
                reply(id.as_ref().unwrap(), Json::Arr(v));
            }
            "textDocument/rename" => {
                let text = docs.get(&doc_uri).cloned().unwrap_or_default();
                let w = word_at(&text, at.0, at.1);
                let new = p.str("newName");
                let mut changes = Vec::new();
                for (uri, t) in &docs {
                    let edits: Vec<Json> = occurrences(t, &w)
                        .into_iter()
                        .map(|(l, c)| Json::obj(vec![("range", range(l, c, c + w.chars().count())), ("newText", Json::s(&new))]))
                        .collect();
                    if !edits.is_empty() {
                        changes.push((uri.as_str(), Json::Arr(edits)));
                    }
                }
                let result = if changes.is_empty() { Json::Null } else { Json::obj(vec![("changes", Json::obj(changes))]) };
                reply(id.as_ref().unwrap(), result);
            }
            "textDocument/signatureHelp" => {
                let text = docs.get(&doc_uri).cloned().unwrap_or_default();
                let l: Vec<char> = text.lines().nth(at.0).unwrap_or("").chars().collect();
                let upto = at.1.min(l.len());
                let open = (0..upto).rev().find(|&i| l[i] == '(');
                let mut result = Json::Null;
                if let Some(o) = open {
                    let name = word_at(&text, at.0, o);
                    let commas = l[o..upto].iter().filter(|c| **c == ',').count();
                    for t in docs.values() {
                        for line in t.lines() {
                            let s = line.trim();
                            if let Some(rest) = s.strip_prefix(&format!("fn {name}(")) {
                                let params: Vec<&str> =
                                    rest.split(')').next().unwrap_or("").split(',').map(str::trim).filter(|x| !x.is_empty()).collect();
                                let label = format!("fn {}({})", name, params.join(", "));
                                let ps: Vec<Json> = params.iter().map(|x| Json::obj(vec![("label", Json::s(x))])).collect();
                                let sig = Json::obj(vec![("label", Json::s(&label)), ("parameters", Json::Arr(ps))]);
                                result = Json::obj(vec![
                                    ("signatures", Json::Arr(vec![sig])),
                                    ("activeSignature", Json::i(0)),
                                    ("activeParameter", Json::i(commas as i64)),
                                ]);
                            }
                        }
                    }
                }
                reply(id.as_ref().unwrap(), result);
            }
            "shutdown" => reply(id.as_ref().unwrap(), Json::Null),
            "exit" => return,
            _ => {
                // Неизвестный запрос — пустой ответ; ответы клиента на наши вопросы — пропускаем.
                if let (Some(id), false) = (&id, method.is_empty()) {
                    reply(id, Json::Null);
                }
            }
        }
    }
}
