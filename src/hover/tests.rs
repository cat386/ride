use super::*;
use crate::{json, lsp::parse_hover};
use tvision::platform::HeadlessBackend;

/// Проверяет входные форматы текста для Popup: MarkupContent, массив
/// MarkedString, строку и пустые ответы. Вызывает парсер из модуля lsp,
/// а не реализует разбор JSON в модуле наведения.
#[test]
fn hover_contents_variants() {
    for (input, expected) in [
        (r#"{"contents":{"kind":"markdown","value":"fn foo()\nDocs"}}"#, "fn foo()\nDocs"),
        (r#"{"contents":[{"language":"rust","value":"fn foo()"},"Docs"]}"#, "```\nfn foo()\n```\n\nDocs"),
        (r#"{"contents":"Docs"}"#, "Docs"),
        ("null", ""),
        (r#"{"contents":[]}"#, ""),
    ] {
        assert_eq!(parse_hover(&json::parse(input).unwrap()).0, expected);
    }
}

/// Формат MarkupContent обязателен к сохранению; legacy-строки — Markdown,
/// а language/value — буквальный код, включая обратные кавычки внутри него.
#[test]
fn hover_preserves_format_and_legacy_code() {
    let (text, md) = parse_hover(&json::parse(r#"{"contents":{"kind":"plaintext","value":"**literal**\n```"}}"#).unwrap());
    assert!(!md);
    assert_eq!(text, "**literal**\n```");
    let (text, md) = parse_hover(&json::parse(r#"{"contents":{"language":"rust","value":"let s = \"```\";"}}"#).unwrap());
    assert!(md);
    let rows = markdown::render(&text, md, 60);
    let visible: String = rows.iter().flatten().map(|(c, _)| c).collect();
    assert_eq!(visible, "let s = \"```\";");
    assert!(parse_hover(&json::parse(r#"{"contents":"**legacy**"}"#).unwrap()).1);
}

/// Проверяет попадание в табуляцию, вторую ячейку широкого символа, пробел,
/// конец и пустые строки, затем перевод координат при прокрутке.
/// Изменяет только созданный тестом редактор.
#[test]
fn hover_symbol_hit_test_handles_tabs_unicode_and_scroll() {
    let mut ed = CodeEditor::new(Rect::new(0, 0, 30, 8), None, None, None, std::path::Path::new(""));
    ed.fe.editor.insert_text("\t变量 foo\n\nbar", false);
    ed.fe.editor.set_tab_width(6);
    let tab = 6;
    assert_eq!(symbol_at(&ed, Point::new(0, 0)), None);
    assert_eq!(symbol_at(&ed, Point::new(tab + 1, 0)), Some(Pos::new(0, 1)));
    assert_eq!(symbol_at(&ed, Point::new(tab + 4, 0)), None);
    assert_eq!(symbol_at(&ed, Point::new(25, 0)), None);
    assert_eq!(symbol_at(&ed, Point::new(0, 1)), None);
    assert_eq!(symbol_at(&ed, Point::new(0, 5)), None);
    ed.fe.editor.vs.size.x = tab + 5;
    assert_eq!(symbol_at(&ed, Point::new(0, 1)), Some(Pos::new(0, 4)));
    ed.fe.editor.delta = Point::new(0, 2);
    assert_eq!(symbol_at(&ed, Point::new(1, 0)), Some(Pos::new(2, 1)));
}

/// Проверяет рамку у правого нижнего края малого редактора, длинный текст
/// с широкими символами и отсутствие управляющих символов в результате.
/// Затем подаёт клавишу через HeadlessBackend: старый Popup должен
/// перестать выдавать строки после смены поколения.
#[test]
fn hover_popup_fits_and_hides_on_input() {
    let shared = SharedPointer::default();
    let popup = Popup {
        pointer: shared.clone(),
        generation: 0,
        at: Point::new(19, 5),
        markdown: false,
        diagnostics: String::new(),
        text: format!("\x1b[31m{}\n{}", "变量".repeat(30), "docs\n".repeat(30)),
    };
    let rows = popup.rows(Point::new(20, 6));
    assert!(!rows.is_empty());
    for (y, x, line, _) in rows {
        assert!((0..6).contains(&y));
        assert!(x >= 0);
        assert!(!line.chars().any(char::is_control));
        assert!(x as usize + line.chars().map(|c| tvision::text::char_width(c).max(1)).sum::<usize>() <= 20);
    }
    let mut backend = HeadlessBackend::new(20, 6);
    backend.push_key(KeyEvent::new(Key::Char('a'), Mods::NONE));
    let mut backend = HoverBackend::new(Box::new(backend), shared);
    assert!(matches!(backend.read(Duration::ZERO), Some(RawEvent::Key(_))));
    assert!(popup.rows(Point::new(20, 6)).is_empty());
}

/// Проверяет передачу сырых событий без подмены: первое движение меняет
/// позицию, повтор той же точки сохраняет поколение, а Resize сбрасывает
/// наведение. Используется только очередь тестового терминала.
#[test]
fn hover_backend_tracks_motion_without_changing_events() {
    let pointer = SharedPointer::default();
    let event = RawEvent::Mouse { pos: Point::new(8, 9), buttons: 0, mods: Mods::NONE, wheel: 0 };
    let mut backend = HeadlessBackend::new(20, 20);
    backend.input.push_back(event.clone());
    backend.input.push_back(event.clone());
    backend.input.push_back(RawEvent::Resize(Point::new(40, 20)));
    let mut backend = HoverBackend::new(Box::new(backend), pointer.clone());
    assert_eq!(backend.read(Duration::ZERO), Some(event.clone()));
    let generation = pointer.borrow().generation;
    assert_eq!(pointer.borrow().pos, Some(Point::new(8, 9)));
    assert_eq!(backend.read(Duration::ZERO), Some(event));
    assert_eq!(pointer.borrow().generation, generation);
    backend.read(Duration::ZERO);
    assert!(pointer.borrow().pos.is_none());
    assert_ne!(pointer.borrow().generation, generation);
}
/// Длинный текст сохраняется целиком: колесо прокручивает строки только
/// подсказки, крайние положения ограничены, выход запускает задержку скрытия.
#[test]
fn scroll_is_consumed_and_long_popup_delays_exit() {
    let pointer = SharedPointer::default();
    let mut ed = CodeEditor::new(Rect::new(0, 0, 30, 8), None, None, None, std::path::Path::new(""));
    ed.fe.editor.insert_text("helper", false);
    pointer.borrow_mut().pos = Some(Point::new(2, 0));
    activate(&pointer, &ed, Pos::new(0, 2), Point::new(2, 0));
    let popup = Popup {
        pointer: pointer.clone(),
        generation: 0,
        at: Point::new(2, 0),
        markdown: false,
        diagnostics: String::new(),
        text: (0..20).map(|n| format!("line {n}\n")).collect(),
    };
    let size = Point::new(30, 8);
    let first = popup.rows(size);
    // До первого входа действует запас времени даже для длинной подсказки.
    {
        let mut p = pointer.borrow_mut();
        assert!(p.motion(Point::new(31, 9)));
        assert!(p.active.as_ref().unwrap().leaving.is_some());
        p.active.as_mut().unwrap().leaving = None;
    }
    let inside = Point::new(first[1].1 + 1, first[1].0);
    let mut raw = HeadlessBackend::new(30, 8);
    for (pos, wheel) in [(inside, 1), (inside, 127), (inside, -127), (Point::new(31, 9), 0)] {
        raw.input.push_back(RawEvent::Mouse { pos, buttons: 0, mods: Mods::NONE, wheel });
    }
    let mut backend = HoverBackend::new(Box::new(raw), pointer.clone());
    assert!(backend.read(Duration::ZERO).is_none());
    assert!(popup.rows(size)[1].2.contains("line 3"));
    assert!(backend.read(Duration::ZERO).is_none());
    let bottom = popup.rows(size);
    assert!(bottom[6].2.contains("line 19"));
    assert!(bottom[6].2.ends_with('█'));
    assert!(first[1].2.ends_with('█'));
    assert!(backend.read(Duration::ZERO).is_none());
    assert_eq!(popup.rows(size), first);
    assert_eq!(ed.fe.editor.delta, Point::new(0, 0));
    backend.read(Duration::ZERO);
    assert!(!popup.rows(size).is_empty());
    pointer.borrow_mut().active.as_mut().unwrap().leaving = Some(Instant::now() - Duration::from_millis(301));
    pointer.borrow_mut().expire();
    assert!(popup.rows(size).is_empty());
}

/// Короткая подсказка удерживается над всем именем и в рамке. Переход
/// через промежуток допускает 300 мс, возврат отменяет скрытие.
#[test]
fn source_and_popup_allow_delayed_transition() {
    let pointer = SharedPointer::default();
    let mut ed = CodeEditor::new(Rect::new(0, 0, 30, 8), None, None, None, std::path::Path::new(""));
    ed.fe.editor.insert_text("helper", false);
    pointer.borrow_mut().pos = Some(Point::new(2, 0));
    activate(&pointer, &ed, Pos::new(0, 2), Point::new(2, 0));
    let popup =
        Popup { pointer: pointer.clone(), generation: 0, at: Point::new(2, 0), markdown: false, diagnostics: String::new(), text: "docs".into() };
    let rows = popup.rows(Point::new(30, 8));
    let inside = Point::new(rows[1].1 + 1, rows[1].0);
    let mut p = pointer.borrow_mut();
    assert!(p.motion(Point::new(5, 0)));
    assert!(p.active.as_ref().unwrap().leaving.is_none());
    assert!(p.motion(Point::new(20, 0)));
    assert!(p.active.as_ref().unwrap().leaving.is_some());
    assert!(p.motion(inside));
    assert!(p.active.as_ref().unwrap().leaving.is_none());
    assert!(p.motion(Point::new(5, 0)));
    assert!(p.active.as_ref().unwrap().leaving.is_none());
    assert!(p.motion(Point::new(20, 0)));
    p.active.as_mut().unwrap().leaving = Some(Instant::now() - Duration::from_millis(301));
    p.expire();
    assert!(p.active.is_none());
    assert_ne!(p.generation, 0);
}
fn diag(start: (usize, usize), end: (usize, usize), severity: Severity, message: &str) -> LspDiagnostic {
    LspDiagnostic {
        range: crate::lsp::LRange { start: crate::lsp::LPos { line: start.0, col: start.1 }, end: crate::lsp::LPos { line: end.0, col: end.1 } },
        severity,
        message: message.into(),
        code: "E7".into(),
        source: "test".into(),
    }
}
/// UTF-16, табуляция, широкие символы, пустые диапазоны и исключённый конец
/// используют одни координаты для подсветки, попадания мыши и области удержания.
#[test]
fn diagnostics_hit_whitespace_unicode_eol_and_multiline() {
    let mut ed = CodeEditor::new(Rect::new(0, 0, 40, 8), None, None, None, std::path::Path::new(""));
    ed.fe.editor.insert_text("\t😀 x\n\nend", false);
    ed.fe.editor.set_tab_width(6);
    let tab = 6;
    for d in [
        diag((0, 0), (0, 1), Severity::Warning, "tab"),
        diag((0, 1), (0, 3), Severity::Error, "emoji"),
        diag((0, 3), (0, 4), Severity::Warning, "space"),
        diag((0, 5), (0, 5), Severity::Error, "eol"),
        diag((1, 0), (1, 0), Severity::Error, "empty"),
    ] {
        ed.hover_diags.push(Diagnostic::new(&ed, &d, Encoding::Utf16));
    }
    for (point, message) in [
        (Point::new(2, 0), "tab"),
        (Point::new(tab + 1, 0), "emoji"),
        (Point::new(tab + 2, 0), "space"),
        (Point::new(tab + 4, 0), "eol"),
        (Point::new(0, 1), "empty"),
    ] {
        let at = position_at(&ed, point).unwrap();
        assert!(diagnostic_text(&ed, at).ends_with(message));
        let pointer = SharedPointer::default();
        pointer.borrow_mut().pos = Some(point);
        activate(&pointer, &ed, at, point);
        assert!(pointer.borrow().active.as_ref().unwrap().source.iter().any(|r| r.contains(point)));
    }
    assert!(position_at(&ed, Point::new(tab + 5, 0)).is_none());
    let multi = Diagnostic::new(&ed, &diag((0, 3), (2, 0), Severity::Error, "multi"), Encoding::Utf16);
    assert_eq!(multi.spans.len(), 2);
    assert!(!multi.contains(Pos::new(2, 0)), "конечная строка не включена");
    ed.hover_diags = vec![multi];
    let pointer = SharedPointer::default();
    pointer.borrow_mut().pos = Some(Point::new(tab + 2, 0));
    activate(&pointer, &ed, Pos::new(0, 2), Point::new(tab + 2, 0));
    assert!(pointer.borrow_mut().motion(Point::new(0, 1)));
    assert!(pointer.borrow().active.as_ref().unwrap().leaving.is_none());
}
/// Диагностики сортируются, сохраняют Markdown буквально и не придают
/// ему стиль, в то время как нижняя часть той же подсказки разбирает Markdown.
#[test]
fn overlapping_diagnostics_are_plaintext_before_markdown() {
    tvision::locale::set_language(tvision::locale::Language::Ru);
    let mut ed = CodeEditor::new(Rect::new(0, 0, 80, 20), None, None, None, std::path::Path::new(""));
    ed.fe.editor.insert_text("name", false);
    for d in [diag((0, 0), (0, 4), Severity::Warning, "**warning**"), diag((0, 1), (0, 3), Severity::Error, "`error`")] {
        ed.hover_diags.push(Diagnostic::new(&ed, &d, Encoding::Utf32));
    }
    let diagnostics = diagnostic_text(&ed, Pos::new(0, 2));
    assert!(diagnostics.starts_with("Ошибка (test · E7)\n`error`"));
    assert!(diagnostics.ends_with("Предупреждение (test · E7)\n**warning**"));
    let popup =
        Popup { pointer: SharedPointer::default(), generation: 0, at: Point::new(0, 0), text: "**hover**".into(), markdown: true, diagnostics };
    let rows = popup.rows(Point::new(80, 20));
    let diagnostic = rows.iter().find(|r| r.2.contains("**warning**")).unwrap();
    assert!(diagnostic.3.iter().all(|s| *s == Style::default()));
    let hover = rows.iter().find(|r| r.2.contains("hover")).unwrap();
    assert!(!hover.2.contains("**"));
    assert!(hover.3.iter().any(|s| *s != Style::default()));
}
