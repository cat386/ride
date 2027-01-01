//! Разбор ответов и уведомлений сервера в данные среды.

use std::path::{Path, PathBuf};

use crate::json::Json;

use super::{symbol_kind, uri_to_path, CodeAction, CompletionItem, Diagnostic, InlayHint, LPos, LRange, Location, Severity, Symbol, TextEdit};

/// Позиция LSP из `{line, character}` (отрицательные — 0).
fn parse_pos(j: &Json) -> LPos {
    LPos { line: j.int("line", 0).max(0) as usize, col: j.int("character", 0).max(0) as usize }
}

/// Диапазон LSP из `{start, end}`.
fn parse_range(j: &Json) -> LRange {
    LRange { start: parse_pos(j.get("start").unwrap_or(&Json::Null)), end: parse_pos(j.get("end").unwrap_or(&Json::Null)) }
}

/// Позиция в JSON для запроса.
pub(super) fn pos_json(p: LPos) -> Json {
    Json::obj(vec![("line", Json::i(p.line as i64)), ("character", Json::i(p.col as i64))])
}

/// Диапазон в JSON для запроса.
pub(super) fn range_json(r: LRange) -> Json {
    Json::obj(vec![("start", pos_json(r.start)), ("end", pos_json(r.end))])
}

/// Развернуть сниппет LSP в обычный текст: `foo(${1:x}, $2)$0` → `foo(x, )`.
pub fn strip_snippet(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            // `\$`, `\}`, `\\` — экранированный символ попадает в текст как есть.
            '\\' if i + 1 < c.len() => {
                out.push(c[i + 1]);
                i += 2;
            }
            // `$1`, `$0` — пустые места для курсора: в тексте их нет.
            '$' if i + 1 < c.len() && c[i + 1].is_ascii_digit() => {
                i += 1;
                while i < c.len() && c[i].is_ascii_digit() {
                    i += 1;
                }
            }
            '$' if i + 1 < c.len() && c[i + 1] == '{' => {
                // ${N:текст} или ${N|a,b|}
                let mut j = i + 2;
                while j < c.len() && c[j].is_ascii_digit() {
                    j += 1;
                }
                // Конец `${…}` ищется с учётом вложенных `${…}` внутри заполнителя.
                let mut depth = 1;
                let start = j;
                let mut k = j;
                while k < c.len() && depth > 0 {
                    if c[k] == '{' {
                        depth += 1;
                    } else if c[k] == '}' {
                        depth -= 1;
                    }
                    k += 1;
                }
                let inner: String = c[start..k.saturating_sub(1).max(start)].iter().collect();
                // `${N:текст}` — текст по умолчанию (сам может содержать сниппеты);
                // `${N|a,b|}` — выбор, берётся первый вариант.
                if let Some(t) = inner.strip_prefix(':') {
                    out.push_str(&strip_snippet(t));
                } else if let Some(t) = inner.strip_prefix('|') {
                    out.push_str(t.trim_end_matches('|').split(',').next().unwrap_or(""));
                }
                i = k;
            }
            ch => {
                out.push(ch);
                i += 1;
            }
        }
    }
    out
}

/// Варианты дополнения из ответа: массив или `CompletionList` с `items`.
pub(super) fn parse_completion(result: &Json) -> Vec<CompletionItem> {
    let items: &[Json] = match result {
        Json::Arr(a) => a,
        Json::Obj(_) => result.arr("items"),
        _ => &[],
    };
    let mut v: Vec<CompletionItem> = items
        .iter()
        .map(|it| {
            let label = it.str("label");
            let snippet = it.int("insertTextFormat", 1) == 2;
            let (raw, range) = match it.get("textEdit") {
                Some(te) => {
                    // TextEdit {range, newText} или InsertReplaceEdit {insert, replace, newText}.
                    let r = te.get("range").or_else(|| te.get("replace")).or_else(|| te.get("insert")).map(parse_range);
                    (te.str("newText"), r)
                }
                None => (Some(it.str("insertText")).filter(|s| !s.is_empty()).unwrap_or_else(|| label.clone()), None),
            };
            let insert = if snippet { strip_snippet(&raw) } else { raw };
            let detail = Some(it.str("detail"))
                .filter(|s| !s.is_empty())
                .or_else(|| it.get("labelDetails").map(|d| format!("{}{}", d.str("detail"), d.str("description"))))
                .unwrap_or_default();
            CompletionItem {
                edits: parse_text_edits(it.arr("additionalTextEdits")),
                resolve: it.get("data").map(|_| it.clone()),
                filter: Some(it.str("filterText")).filter(|s| !s.is_empty()).unwrap_or_else(|| label.clone()),
                sort: Some(it.str("sortText")).filter(|s| !s.is_empty()).unwrap_or_else(|| label.clone()),
                label,
                detail,
                kind: it.int("kind", 0),
                insert,
                range,
            }
        })
        .collect();
    v.sort_by(|a, b| a.sort.cmp(&b.sort));
    v
}

/// Места из ответа на definition/references: `Location`, `LocationLink` или
/// их массив.
pub(super) fn parse_locations(result: &Json) -> Vec<Location> {
    let one = |j: &Json| -> Option<Location> {
        // Location {uri, range} или LocationLink {targetUri, targetSelectionRange}.
        let uri = Some(j.str("uri")).filter(|s| !s.is_empty()).or_else(|| Some(j.str("targetUri")).filter(|s| !s.is_empty()))?;
        let range = j.get("range").or_else(|| j.get("targetSelectionRange")).or_else(|| j.get("targetRange")).map(parse_range).unwrap_or_default();
        Some(Location { path: uri_to_path(&uri), range })
    };
    match result {
        Json::Arr(a) => a.iter().filter_map(one).collect(),
        Json::Obj(_) => one(result).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// Подсказки в тексте: надпись — строка или части `{value}`.
pub(super) fn parse_inlay_hints(result: &Json) -> Vec<InlayHint> {
    let Json::Arr(a) = result else { return Vec::new() };
    a.iter()
        .map(|h| {
            let label = match h.get("label") {
                Some(Json::Str(s)) => s.clone(),
                Some(Json::Arr(parts)) => parts.iter().map(|p| p.str("value")).collect(),
                _ => String::new(),
            };
            InlayHint { pos: parse_pos(h.get("position").unwrap_or(&Json::Null)), label: label.trim().to_string() }
        })
        .filter(|h| !h.label.is_empty())
        .collect()
}

/// Список `TextEdit`.
pub(super) fn parse_text_edits(list: &[Json]) -> Vec<TextEdit> {
    list.iter().map(|t| TextEdit { range: parse_range(t.get("range").unwrap_or(&Json::Null)), text: t.str("newText") }).collect()
}

/// Правки `WorkspaceEdit`: `changes` {uri: [TextEdit]} или `documentChanges`
/// (TextDocumentEdit; создание, переименование и удаление файлов пропускаются).
pub fn parse_workspace_edit(e: &Json) -> Vec<(PathBuf, Vec<TextEdit>)> {
    let edits = |list: &[Json]| -> Vec<TextEdit> {
        list.iter().map(|t| TextEdit { range: parse_range(t.get("range").unwrap_or(&Json::Null)), text: t.str("newText") }).collect()
    };
    let mut out: Vec<(PathBuf, Vec<TextEdit>)> = Vec::new();
    if let Some(Json::Obj(ch)) = e.get("changes") {
        for (uri, list) in ch {
            if let Json::Arr(l) = list {
                out.push((uri_to_path(uri), edits(l)));
            }
        }
    }
    for dc in e.arr("documentChanges") {
        if let Some(td) = dc.get("textDocument") {
            out.push((uri_to_path(&td.str("uri")), edits(dc.arr("edits"))));
        }
    }
    out.retain(|(_, e)| !e.is_empty());
    out
}

/// Символы: иерархия `DocumentSymbol` (вложенные — с путём родителей в
/// `container`) или плоский `SymbolInformation` (с `location`). Для иерархии
/// путь файла берётся из запроса — в ответе его нет.
pub(super) fn parse_symbols(result: &Json, file: Option<&Path>) -> Vec<Symbol> {
    /// Обойти иерархию символов документа, собирая полные имена `внешний::внутренний`.
    fn walk(list: &[Json], file: &Path, container: &str, parent: Option<usize>, out: &mut Vec<Symbol>) {
        for s in list {
            let name = s.str("name");
            let kind = symbol_kind(s.int("kind", 0));
            let body = s.get("range").map(parse_range);
            let range = s.get("selectionRange").map(parse_range).or(body).unwrap_or_default();
            let index = out.len();
            out.push(Symbol { name: name.clone(), kind, container: container.to_string(), location: Location { path: file.to_path_buf(), range }, body, parent });
            let inner = if container.is_empty() { name } else { format!("{container}::{name}") };
            walk(s.arr("children"), file, &inner, Some(index), out);
        }
    }
    let Json::Arr(a) = result else { return Vec::new() };
    let mut out = Vec::new();
    for s in a {
        if let Some(loc) = s.get("location") {
            let path = uri_to_path(&loc.str("uri"));
            let range = loc.get("range").map(parse_range).unwrap_or_default();
            out.push(Symbol {
                name: s.str("name"),
                kind: symbol_kind(s.int("kind", 0)),
                container: s.str("containerName"),
                location: Location { path, range },
                body: None,
                parent: None,
            });
        } else if let Some(f) = file {
            walk(std::slice::from_ref(s), f, "", None, &mut out);
        }
    }
    out
}

/// Подпись активной сигнатуры; активный параметр — в «‹›». Параметр задан
/// строкой (ищется в подписи) или парой смещений `[начало, конец]` (UTF-16).
pub(super) fn parse_signature(result: &Json) -> String {
    let sigs = result.arr("signatures");
    let Some(sig) = sigs.get(result.int("activeSignature", 0).max(0) as usize).or(sigs.first()) else { return String::new() };
    let label = sig.str("label");
    let active = sig.get("activeParameter").and_then(|p| p.as_i64()).or_else(|| result.get("activeParameter").and_then(|p| p.as_i64()));
    let Some(param) = active.and_then(|i| sig.arr("parameters").get(i.max(0) as usize)) else { return label };
    let to_byte = |u: i64| {
        let mut units = 0i64;
        for (b, c) in label.char_indices() {
            if units >= u {
                return b;
            }
            units += c.len_utf16() as i64;
        }
        label.len()
    };
    let span = match param.get("label") {
        Some(Json::Str(s)) => label.find(s.as_str()).map(|a| (a, a + s.len())),
        Some(Json::Arr(ab)) if ab.len() == 2 => Some((to_byte(ab[0].as_i64().unwrap_or(0)), to_byte(ab[1].as_i64().unwrap_or(0)))),
        _ => None,
    };
    match span {
        Some((a, b)) if a < b && b <= label.len() => format!("{}‹{}›{}", &label[..a], &label[a..b], &label[b..]),
        _ => label,
    }
}

/// Быстрые исправления: `CodeAction` с `edit`; голые `Command` и действия
/// только с командой отбрасываются (выполнять команды сервера среда не умеет).
pub(super) fn parse_code_actions(result: &Json) -> Vec<CodeAction> {
    let Json::Arr(a) = result else { return Vec::new() };
    let mut v: Vec<CodeAction> = a
        .iter()
        .filter_map(|c| {
            let edits = parse_workspace_edit(c.get("edit")?);
            (!edits.is_empty()).then(|| CodeAction { title: c.str("title"), kind: c.str("kind"), preferred: c.bool("isPreferred", false), edits })
        })
        .collect();
    // Предпочтительные — первыми, затем исправления, затем остальное.
    v.sort_by_key(|c| (!c.preferred, !c.kind.starts_with("quickfix")));
    v
}

/// Диагностика файла из уведомления `publishDiagnostics`.
pub(super) fn parse_diagnostics(params: &Json) -> (PathBuf, Vec<Diagnostic>) {
    let path = uri_to_path(&params.str("uri"));
    let items = params
        .arr("diagnostics")
        .iter()
        .map(|d| Diagnostic {
            range: parse_range(d.get("range").unwrap_or(&Json::Null)),
            severity: match d.int("severity", 1) {
                1 => Severity::Error,
                2 => Severity::Warning,
                3 => Severity::Info,
                _ => Severity::Hint,
            },
            message: d.str("message"),
            code: match d.get("code") {
                Some(Json::Str(s)) => s.clone(),
                Some(Json::Num(n)) => format!("{}", *n as i64),
                _ => String::new(),
            },
            source: d.str("source"),
        })
        .collect();
    (path, items)
}

/// Hover contents: MarkupContent, MarkedString or MarkedString[].
pub fn parse_hover(result: &Json) -> (String, bool) {
    // MarkedString без kind по протоколу содержит Markdown; объект language/value
    // означает код. Явный plaintext всегда сохраняется без интерпретации.
    fn legacy(j: &Json) -> String {
        match j {
            Json::Str(s) => s.clone(),
            Json::Arr(a) => a.iter().map(legacy).filter(|s| !s.trim().is_empty()).collect::<Vec<_>>().join("\n\n"),
            Json::Obj(_) if j.get("language").is_some() => {
                let value = j.str("value");
                let longest = value.split(|c| c != '`').map(str::len).max().unwrap_or(0);
                let fence = "`".repeat((longest + 1).max(3));
                format!("{fence}\n{value}\n{fence}")
            }
            Json::Obj(_) => j.str("value"),
            _ => String::new(),
        }
    }
    let contents = result.get("contents").unwrap_or(&Json::Null);
    (legacy(contents), contents.str("kind") != "plaintext")
}
