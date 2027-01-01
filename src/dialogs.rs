//! Диалоги среды: новый проект, параметры сборки, поиск в файлах,
//! параметры среды, недавние проекты.

use crate::i18n::tr;
use std::path::{Path, PathBuf};

use tvision::*;

use crate::cmds::*;
use crate::json::{self, Json};
use crate::model::{is_crate_name, BuildOptions};

mod pages;
pub use pages::PagedDialog;
mod pick;
pub use pick::{browse_directory, choose_indexed, list_actions};
mod quick;
mod search_switch;
pub(crate) use search_switch::{QuickSearch, SearchMode, PREVIEW_LINES};
pub use quick::{quick_pick, score, PickItem, QuickList};

// ======================================================================
// Окна без тени
// ======================================================================
//
// Окна tvision-rs рождаются с тенью (`sf::SHADOW`); в среде теней нет ни
// у одного окна. Всё, что среда показывает, идёт через эти функции:
// `exec` (модальные диалоги), `insert` (окна на рабочем столе) и свои
// `message_box` / `input_box` вместо библиотечных (те создают диалог внутри).

/// Окно без тени.
pub fn flat<T: View>(mut v: T) -> T {
    v.vs_mut().state &= !sf::SHADOW;
    if v.as_any().is::<Dialog>() && v.vs().help_ctx == 0 {
        v.vs_mut().help_ctx = HC_DIALOG;
    }
    v
}

/// Модальный диалог без тени (вместо `app.exec_dialog`). После него —
/// «пустое» оповещение: диалог, открытый в простое, а не из события, иначе
/// оставил бы устаревшую доступность команд (F2, Alt+← не сработали бы).
pub fn exec<T: View>(app: &mut Program, v: T) -> (u16, T) {
    let result = app.exec_dialog(flat(v));
    app.put_event(Event::Broadcast(Message::new(CM_REFRESH)));
    result
}

/// Окно на рабочий стол без тени (вместо `app.insert_window`).
pub fn insert<T: View>(app: &mut Program, v: T) -> ViewId {
    app.insert_window(flat(v))
}

/// Диалог сообщения без тени (для `ctx.exec` из представлений).
pub fn build_message_box(r: Rect, msg: &str, options: u16) -> Dialog {
    flat(tvision::build_message_box(r, msg, options))
}

/// Окно сообщения 40×9 в центре экрана, без тени.
pub fn message_box(app: &mut Program, msg: &str, options: u16) -> u16 {
    message_box_rect(app, Rect::new(0, 0, 40, 9), msg, options, true)
}

/// Окно сообщения заданного размера, без тени.
pub fn message_box_rect(app: &mut Program, r: Rect, msg: &str, options: u16, centered: bool) -> u16 {
    let mut d = build_message_box(r, msg, options);
    if !centered {
        d.win.group.vs.options &= !of::CENTERED;
    }
    exec(app, d).0
}

/// Выбор из списка (Enter или двойной щелчок — выбрать, Esc — отмена).
/// `Some(номер)` выбранного пункта.
pub fn choose(app: &mut Program, title: &str, items: &[String]) -> Option<usize> {
    let w = (items.iter().map(|s| tvision::text::cstr_width(s)).max().unwrap_or(10) as i32 + 6).clamp(36, 76);
    let h = (items.len() as i32).clamp(3, 14) + 6;
    let mut d = Dialog::centered(w, h, title);
    let mut list = ListBox::new(Rect::new(2, 2, w - 2, h - 4), 1, None);
    list.set_items(items.to_vec());
    let list_id = d.add(list);
    action_cancel(&mut d, h - 3, tr("~В~ыбрать", "~S~elect"));
    d.select(list_id);
    let (cmd, d) = exec(app, d);
    if cmd != cm::OK {
        return None;
    }
    d.win.group.find::<ListBox>(list_id).map(|l| l.focused).filter(|&i| i < items.len())
}

/// Окно ввода строки без тени (как `tvision::input_box`). `action` — надпись
/// кнопки действия: глагол («~Н~айти», «Со~х~ранить»), а не «OK».
/// `Some(текст)` — при подтверждении.
pub fn input_box(app: &mut Program, title: &str, label: &str, initial: &str, limit: usize, action: &str) -> Option<String> {
    input_box_with(app, title, label, initial, limit, action, None)
}

/// [`input_box`] с подсказками при наборе (например, [`path_completions`]).
pub fn input_box_with(
    app: &mut Program,
    title: &str,
    label: &str,
    initial: &str,
    limit: usize,
    action: &str,
    completer: Option<Completer>,
) -> Option<String> {
    let label_w = tvision::text::cstr_width(label) as i32;
    let w = (label_w + 30).clamp(30, 70);
    let mut d = Dialog::centered(w, 8, title);
    let mut line = InputLine::new(Rect::new(4 + label_w, 2, w - 3, 3), limit);
    if let Some(f) = completer {
        line = line.with_completer(f);
    }
    let il = d.add(line);
    d.add(Label::new(Rect::new(2, 2, 3 + label_w, 3), label, Some(il)));
    action_cancel(&mut d, 5, action);
    d.select(il);
    if let Some(v) = d.win.group.find_mut::<InputLine>(il) {
        v.set_text(initial);
    }
    let (cmd, d) = exec(app, d);
    if cmd != cm::OK {
        return None;
    }
    d.win.group.find::<InputLine>(il).map(|v| v.text())
}

/// Подсказки путей при наборе: имена в каталоге набранного пути, которые
/// начинаются с его последней части (без учёта регистра); каталоги — первыми
/// и с разделителем на конце. Без разделителя в тексте — ничего (это может
/// быть команда из PATH, например `git` или `rust-analyzer`).
pub fn path_completions(text: &str) -> Vec<String> {
    let Some(cut) = text.rfind(['/', '\\']) else { return Vec::new() };
    let (dir, prefix) = text.split_at(cut + 1);
    let sep = &text[cut..cut + 1];
    let low = prefix.to_lowercase();
    let Ok(rd) = std::fs::read_dir(if dir.is_empty() { "." } else { dir }) else { return Vec::new() };
    let mut v: Vec<(bool, String)> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.to_lowercase().starts_with(&low).then(|| (e.path().is_dir(), name))
        })
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase())));
    v.into_iter().take(64).map(|(is_dir, name)| format!("{dir}{name}{}", if is_dir { sep } else { "" })).collect()
}

/// Строка «метка + поле ввода» (+ кнопка списка). Возвращает id поля.
pub fn field(d: &mut Dialog, x: i32, y: i32, label: &str, text: &str, w: i32, combo: Option<&[&str]>) -> ViewId {
    field_with(d, x, y, label, text, w, combo, None)
}

/// Поле пути: [`field`] с подсказками по файловой системе.
pub fn path_field(d: &mut Dialog, x: i32, y: i32, label: &str, text: &str, w: i32) -> ViewId {
    field_with(d, x, y, label, text, w, None, Some(Box::new(path_completions)))
}

/// Поле ввода с подписью слева: необязательный список вариантов (кнопка ↓)
/// и дополнение по Tab (`completer`). Результат — номер поля.
#[allow(clippy::too_many_arguments)]
fn field_with(d: &mut Dialog, x: i32, y: i32, label: &str, text: &str, w: i32, combo: Option<&[&str]>, completer: Option<Completer>) -> ViewId {
    let iw = if combo.is_some() { w - 3 } else { w };
    let mut il = InputLine::new(Rect::new(x, y, x + iw, y + 1), 512);
    if let Some(f) = completer {
        il = il.with_completer(f);
    }
    il.set_text(text);
    let id = d.add(il);
    if let Some(items) = combo {
        d.add(Combo::new(Rect::new(x + iw, y, x + w, y + 1), id, cbx::NO_TRANSFER, items));
    }
    d.add(Label::new(Rect::new(2, y, x, y + 1), label, Some(id)));
    id
}

/// Кнопки «действие» (по умолчанию, `cm::OK`) и «Отмена» по центру строки `y`.
pub fn action_cancel(d: &mut Dialog, y: i32, action: &str) {
    let w = d.win.group.vs.size.x;
    d.add(Button::new(Rect::new(w / 2 - 14, y, w / 2, y + 2), action, cm::OK, bf::DEFAULT));
    d.add(Button::new(Rect::new(w / 2 + 1, y, w / 2 + 12, y + 2), tr("Отмена", "Cancel"), cm::CANCEL, bf::NORMAL));
}

/// Данные диалога как список значений полей (по порядку добавления).
fn strs(v: &Value) -> Vec<Value> {
    v.as_list().map(|l| l.to_vec()).unwrap_or_default()
}

/// Строковое значение поля `i` (нет поля или не строка — пусто).
fn s_at(v: &[Value], i: usize) -> String {
    v.get(i).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

// ======================================================================
// Новый проект
// ======================================================================

/// Параметры нового проекта.
#[derive(Debug)]
pub struct NewProject {
    /// Имя пакета (и каталога проекта).
    pub name: String,
    /// Каталог, в котором создаётся каталог проекта.
    pub parent: PathBuf,
}

/// Диалог «Новый проект».
pub fn new_project_dialog(cfg: &Config, name: &str) -> Dialog {
    let mut d = Dialog::centered(72, 12, tr("Новый проект", "New Project"));
    d.win.group.vs.help_ctx = HC_DIALOG;
    let first = field(&mut d, 16, 2, tr("~И~мя", "~N~ame"), name, 30, None);
    path_field(&mut d, 16, 4, tr("~К~аталог", "~D~irectory"), &cfg.default_parent().display().to_string(), 54);
    d.add(StaticText::new(Rect::new(3, 6, 70, 8), tr("Будет создан каталог «Каталог/Имя» с Cargo.toml и src/main.rs.", "Creates Directory/Name with Cargo.toml and src/main.rs.")));
    action_cancel(&mut d, 9, tr("~С~оздать", "~C~reate"));
    d.select(first);
    d
}

/// Прочитать диалог «Новый проект».
pub fn read_new_project(v: &Value) -> Result<NewProject, String> {
    let v = strs(v);
    let name = s_at(&v, 0).trim().to_string();
    if !is_crate_name(&name) {
        return Err(crate::ui_format!("«{}» не годится как имя пакета: латинские буквы, цифры, _ и -.", "“{}” is not a valid package name. Use ASCII letters, digits, _ and -.", name));
    }
    let parent = PathBuf::from(s_at(&v, 1).trim());
    Ok(NewProject { name, parent })
}

// ======================================================================
// Параметры сборки
// ======================================================================

/// Частые целевые платформы для списка «Цель».
const TARGETS: &[&str] = &[
    "x86_64-unknown-linux-gnu",
    "x86_64-unknown-linux-musl",
    "aarch64-unknown-linux-gnu",
    "x86_64-pc-windows-msvc",
    "x86_64-pc-windows-gnu",
    "aarch64-pc-windows-msvc",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
];

/// Диалог «Параметры сборки»: OK — сохранить, `cm::YES` —
/// сохранить и собрать. `packages` — участники workspace (для списка «Пакет»).
pub fn build_options_dialog(o: &BuildOptions, packages: &[String], targets: &[String]) -> Dialog {
    let mut d = Dialog::centered(70, 22, tr("Параметры сборки", "Build Options"));
    let x = 24;
    let (sel, custom) = match o.profile.trim() {
        "" | "dev" | "debug" => (0, ""),
        "release" => (1, ""),
        p => (2, p),
    };
    let mut rb = RadioButtons::radio_buttons(Rect::new(x, 2, x + 14, 5), &["~D~ebug", "~R~elease", tr("Сво~й~:", "C~u~stom:")]);
    rb.value = sel;
    let prof = d.add(rb);
    d.add(Label::new(Rect::new(2, 2, x, 3), tr("~П~рофиль", "~P~rofile"), Some(prof)));
    let mut il = InputLine::new(Rect::new(x + 14, 4, 68, 5), 64);
    il.set_text(custom);
    d.add(il);
    field(&mut d, x, 6, "~F~eatures", &o.features, 44, None);
    let mut cb = CheckBoxes::check_boxes(Rect::new(x, 7, 68, 9), &[tr("~В~се features (--all-features)", "~A~ll features (--all-features)"), tr("Без features по ~у~молчанию", "~N~o default features")]);
    cb.value = o.all_features as u32 | (o.no_default_features as u32) << 1;
    d.add(cb);
    field(&mut d, x, 10, tr("~Ц~ель (--target)", "~T~arget (--target)"), &o.target, 44, Some(TARGETS));
    let pk: Vec<&str> = packages.iter().map(|s| s.as_str()).collect();
    field(&mut d, x, 11, tr("П~а~кет (-p)", "Pac~k~age (-p)"), &o.package, 44, (!pk.is_empty()).then_some(&pk[..]));
    let mut lint =
        CheckBoxes::check_boxes(Rect::new(x, 12, 68, 14), &[tr("Проверка Alt+F9 — c~l~ippy (вместо check)", "Alt+F9 runs C~l~ippy instead of check"), tr("Запуск Ctrl+F9 — в ~о~кне сообщений", "Ctrl+F9 runs in the ~m~essages window")]);
    lint.value = u32::from(o.clippy) | u32::from(o.run_in_messages) << 1;
    d.add(lint);
    field(&mut d, x, 14, tr("~Д~оп. аргументы cargo", "E~x~tra Cargo arguments"), &o.extra, 44, None);
    field(&mut d, x, 15, tr("Ар~г~ументы программы", "Program ar~g~uments"), &o.run_args, 44, None);
    let targets: Vec<_> = targets.iter().map(String::as_str).collect();
    field(&mut d, x, 16, tr("Цель Cargo", "Cargo Target"), &o.cargo_target, 44, Some(&targets));
    d.add(StaticText::new(
        Rect::new(3, 17, 68, 19),
        tr("Для Alt+F9, F9, Ctrl+F9 и тестов (очистка: профиль и цель).\nАргументы программы получает запуск: cargo run … -- аргументы.", "Used by check, build, run and tests. Clean uses profile/target.\nProgram arguments follow cargo run … --."),
    ));
    d.add(Button::new(Rect::new(5, 19, 21, 21), tr("Со~х~ранить", "~S~ave"), cm::OK, bf::DEFAULT));
    d.add(Button::new(Rect::new(22, 19, 47, 21), tr("Сохранить и ~с~обрать", "Save and ~b~uild"), cm::YES, bf::NORMAL));
    d.add(Button::new(Rect::new(48, 19, 63, 21), tr("Отмена", "Cancel"), cm::CANCEL, bf::NORMAL));
    d.select(prof);
    d
}

/// Прочитать диалог «Параметры сборки».
pub fn read_build_options(v: &Value) -> Result<BuildOptions, String> {
    let v = strs(v);
    let u = |i: usize| v.get(i).and_then(|x| x.as_u32()).unwrap_or(0);
    let profile = match u(0) {
        0 => String::new(),
        1 => "release".into(),
        _ => {
            let p = s_at(&v, 1).trim().to_string();
            if p.is_empty() || !p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                return Err(crate::ui_format!("«{}» не годится как имя профиля: латинские буквы, цифры, - и _.", "“{}” is not a valid profile name. Use ASCII letters, digits, - and _.", p));
            }
            p
        }
    };
    let flags = u(3);
    Ok(BuildOptions {
        profile,
        features: s_at(&v, 2).trim().to_string(),
        all_features: flags & 1 != 0,
        no_default_features: flags & 2 != 0,
        target: s_at(&v, 4).trim().to_string(),
        package: s_at(&v, 5).trim().to_string(),
        clippy: u(6) & 1 != 0,
        run_in_messages: u(6) & 2 != 0,
        extra: s_at(&v, 7).trim().to_string(),
        run_args: s_at(&v, 8).trim().to_string(),
        cargo_target: s_at(&v, 9).trim().to_string(),
    })
}

// ======================================================================
// Найти / заменить в файлах
// ======================================================================

const MASKS: &[&str] = &["*.rs", "*.rs *.toml", "*.toml", "*.md", "*.yaml *.json"];

/// Диалог «Найти в файлах» (`replace` — «Заменить в файлах»: ещё поле
/// замены). Поля заполнены прошлым запросом.
pub fn search_files_dialog(o: &crate::textsearch::SearchOptions, replace: bool) -> Dialog {
    let h = if replace { 15 } else { 13 };
    let mut d = Dialog::centered(64, h, if replace { tr("Заменить в файлах", "Replace in Files") } else { tr("Найти в файлах", "Find in Files") });
    let x = 20;
    let first = field(&mut d, x, 2, tr("~Т~екст", "~T~ext"), &o.text, 40, None);
    let mut y = 4;
    if replace {
        field(&mut d, x, y, tr("За~м~енить на", "Replace ~w~ith"), &o.replace, 40, None);
        y += 2;
    }
    field(&mut d, x, y, tr("Мас~к~а файлов", "File mas~k~"), &o.mask, 40, Some(MASKS));
    let mut cb = CheckBoxes::check_boxes(Rect::new(x, y + 2, 60, y + 4), &[tr("~У~читывать регистр", "Match ~c~ase"), tr("~Ц~елые слова", "~W~hole words")]);
    cb.value = o.case as u32 | (o.whole as u32) << 1;
    d.add(cb);
    d.add(StaticText::new(Rect::new(3, y + 4, 62, y + 5), tr("Маска: *.rs *.toml; пусто — все текстовые файлы проекта.", "Masks: *.rs *.toml. Leave blank to search all project text files.")));
    action_cancel(&mut d, h - 3, if replace { tr("~З~аменить...", "~R~eplace...") } else { tr("~Н~айти", "~F~ind") });
    d.select(first);
    d
}

/// Прочитать диалог «Найти / Заменить в файлах».
pub fn read_search_options(v: &Value, replace: bool) -> crate::textsearch::SearchOptions {
    let v = strs(v);
    let r = usize::from(replace);
    let flags = v.get(2 + r).and_then(|x| x.as_u32()).unwrap_or(0);
    crate::textsearch::SearchOptions {
        text: s_at(&v, 0),
        replace: if replace { s_at(&v, 1) } else { String::new() },
        mask: s_at(&v, 1 + r).trim().to_string(),
        case: flags & 1 != 0,
        whole: flags & 2 != 0,
    }
}

// ======================================================================
// Параметры среды
// ======================================================================

/// Сервер LSP для Cargo.toml по умолчанию: crates-lsp (версии и features
/// зависимостей). Установка: `cargo install --locked crates-lsp`.
pub const TOML_LSP_DEFAULT: &str = "crates-lsp";
pub(crate) const DEFAULT_TAB_WIDTH: usize = 4;

/// Настройки среды (файл `ride.json` в каталоге настроек пользователя).
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub language: tvision::locale::Language,
    /// Тема: 0 — gruvbox, 1 — классическая, 2 — чёрно-белая.
    pub theme: u32,
    /// Сохранять все файлы перед сборкой.
    pub autosave: bool,
    /// Программа cargo.
    pub cargo: String,
    /// Программа git.
    pub git: String,
    /// Недавние проекты (каталоги).
    pub recent: Vec<String>,
    /// Сервер LSP для редактора кода (дополнение, переходы, диагностика).
    pub lsp_enabled: bool,
    /// Команда запуска сервера (по умолчанию — `rust-analyzer`).
    pub lsp_command: String,
    /// Сервер для файлов `.toml` (Cargo.toml): по умолчанию
    /// `crates-lsp`; пустая строка — не запускать.
    pub toml_lsp_command: String,
    /// Редактор кода: подсветка строки и столбца курсора.
    pub hl_line: bool,
    /// Подсвечивать столбец курсора.
    pub hl_col: bool,
    /// Закрывать скобки и кавычки в редакторе кода.
    pub auto_close: bool,
    /// Список дополнения сам при наборе имени.
    pub auto_complete: bool,
    /// Клавиша Tab вставляет пробелы до следующей позиции табуляции.
    pub tab_to_spaces: bool,
    /// Визуальный перенос длинных строк.
    pub wrap_lines: bool,
    /// Шаг табуляции в экранных ячейках (1–16).
    pub tab_width: usize,
    /// Форматировать файлы .rs программой rustfmt при сохранении.
    pub fmt_on_save: bool,
    /// Команда rustfmt.
    pub rustfmt: String,
    /// Отладчик: пусто — lldb-dap из PATH.
    pub debugger: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            theme: 0,
            language: tvision::locale::Language::En,
            autosave: true,
            cargo: "cargo".into(),
            git: "git".into(),
            recent: Vec::new(),
            lsp_enabled: true,
            lsp_command: "rust-analyzer".into(),
            toml_lsp_command: TOML_LSP_DEFAULT.into(),
            hl_line: true,
            hl_col: true,
            auto_close: true,
            auto_complete: true,
            tab_to_spaces: true,
            wrap_lines: true,
            tab_width: DEFAULT_TAB_WIDTH,
            fmt_on_save: true,
            rustfmt: "rustfmt".into(),
            debugger: String::new(),
        }
    }
}

impl Config {
    /// Путь к файлу настроек.
    pub fn path() -> Option<PathBuf> {
        if let Ok(p) = std::env::var("RIDE_CONFIG") {
            return Some(PathBuf::from(p));
        }
        #[cfg(windows)]
        let base = std::env::var("APPDATA").ok().map(PathBuf::from);
        #[cfg(not(windows))]
        let base =
            std::env::var("XDG_CONFIG_HOME").ok().map(PathBuf::from).or_else(|| std::env::var("HOME").ok().map(|h| PathBuf::from(h).join(".config")));
        base.map(|b| b.join("ride.json"))
    }

    /// Прочитать настройки из `ride.json` в каталоге настроек пользователя;
    /// нет файла или он испорчен — настройки по умолчанию.
    pub fn load() -> Config {
        let Some(p) = Self::path() else { return Config::default() };
        Self::load_from(&p)
    }

    fn load_from(p: &Path) -> Config {
        let Ok(s) = std::fs::read_to_string(p) else { return Config::default() };
        let Ok(j) = json::parse(&s) else { return Config::default() };
        Self::from_json(&j)
    }

    /// Настройки из разобранного файла (недостающее — по умолчанию).
    pub fn from_json(j: &Json) -> Config {
        let mut c = Config::default();
        c.language = if j.str("language") == "ru" { tvision::locale::Language::Ru } else { tvision::locale::Language::En };
        c.theme = j.int("theme", 0).clamp(0, 2) as u32;
        c.autosave = j.bool("autosave", true);
        c.cargo = Some(j.str("cargo")).filter(|s| !s.is_empty()).unwrap_or(c.cargo);
        c.git = Some(j.str("git")).filter(|s| !s.trim().is_empty()).unwrap_or(c.git);
        c.recent = j.strings("recent");
        c.lsp_enabled = j.bool("lsp_enabled", true);
        c.hl_line = j.bool("hl_line", true);
        c.hl_col = j.bool("hl_col", true);
        c.auto_close = j.bool("auto_close", true);
        c.auto_complete = j.bool("auto_complete", true);
        c.tab_to_spaces = j.bool("tab_to_spaces", true);
        c.wrap_lines = j.bool("wrap_lines", true);
        if let Some(Json::Num(width)) = j.get("tab_width") {
            if (1.0..=16.0).contains(width) && width.fract() == 0.0 {
                c.tab_width = *width as usize;
            }
        }
        c.fmt_on_save = j.bool("fmt_on_save", true);
        c.rustfmt = Some(j.str("rustfmt")).filter(|s| !s.trim().is_empty()).unwrap_or(c.rustfmt);
        if let Some(crate::json::Json::Str(s)) = j.get("debugger") {
            c.debugger = s.clone();
        }
        c.lsp_command = Some(j.str("lsp_command")).filter(|s| !s.trim().is_empty()).unwrap_or(c.lsp_command);
        // Пустая строка — сервер Cargo.toml выключен; нет ключа — по умолчанию.
        if let Some(Json::Str(t)) = j.get("toml_lsp_command") {
            c.toml_lsp_command = t.trim().to_string();
        }
        c
    }

    /// Записать настройки в `ride.json` (каталог создаётся при необходимости);
    /// ошибки записи молча пропускаются.
    pub fn save(&self) {
        if let Some(p) = Self::path() {
            self.save_to(&p);
        }
    }

    fn save_to(&self, p: &Path) {
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, self.to_json().to_pretty());
    }

    fn to_json(&self) -> Json {
        Json::obj(vec![
            ("theme", Json::i(self.theme as i64)),
            ("language", Json::s(match self.language {
                tvision::locale::Language::En => "en",
                tvision::locale::Language::Ru => "ru",
            })),
            ("autosave", Json::Bool(self.autosave)),
            ("cargo", Json::s(&self.cargo)),
            ("git", Json::s(&self.git)),
            ("recent", Json::from_strings(&self.recent)),
            ("lsp_enabled", Json::Bool(self.lsp_enabled)),
            ("lsp_command", Json::s(&self.lsp_command)),
            ("toml_lsp_command", Json::s(&self.toml_lsp_command)),
            ("hl_line", Json::Bool(self.hl_line)),
            ("hl_col", Json::Bool(self.hl_col)),
            ("auto_close", Json::Bool(self.auto_close)),
            ("auto_complete", Json::Bool(self.auto_complete)),
            ("tab_to_spaces", Json::Bool(self.tab_to_spaces)),
            ("wrap_lines", Json::Bool(self.wrap_lines)),
            ("tab_width", Json::i(self.tab_width as i64)),
            ("fmt_on_save", Json::Bool(self.fmt_on_save)),
            ("rustfmt", Json::s(&self.rustfmt)),
            ("debugger", Json::s(&self.debugger)),
        ])
    }

    /// Каталог для нового проекта: рядом с последним проектом, иначе —
    /// текущий каталог (но не каталог сборки самой среды `target/…`).
    pub fn default_parent(&self) -> PathBuf {
        if let Some(p) = self.recent.first().map(PathBuf::from).and_then(|d| d.parent().map(|p| p.to_path_buf())) {
            if p.is_dir() {
                return p;
            }
        }
        let cwd = std::env::current_dir().unwrap_or_default();
        // Запуск из target/release: поднимаемся выше каталога target.
        let mut c = cwd.as_path();
        while let Some(parent) = c.parent() {
            if c.file_name().map(|n| n == "target").unwrap_or(false) {
                return parent.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| parent.to_path_buf());
            }
            c = parent;
        }
        cwd
    }

    /// Запомнить недавний проект.
    pub fn add_recent(&mut self, dir: &str) {
        self.recent.retain(|r| r != dir);
        self.recent.insert(0, dir.to_string());
        self.recent.truncate(10);
    }

    /// Палитра приложения по теме.
    pub fn palette(&self) -> Vec<Attr> {
        use tvision::color::palettes;
        match self.theme {
            1 => palettes::APP_COLOR.to_vec(),
            2 => palettes::APP_BLACK_WHITE.to_vec(),
            _ => {
                if tvision::color::color_mode() == tvision::color::ColorMode::Ansi16 {
                    palettes::APP_COLOR.to_vec()
                } else {
                    palettes::GRUVBOX.to_vec()
                }
            }
        }
    }
}

/// Диалог «Параметры среды» со страницами «Общие», «Инструменты», «Серверы»
/// и «Редактор», заполненный из `cfg`.
pub fn options_dialog(cfg: &Config) -> PagedDialog {
    let mut d = Dialog::centered(70, 22, tr("Параметры среды", "Settings"));
    d.win.group.vs.help_ctx = HC_PAGED_DIALOG;
    let mut groups = Vec::new();
    let start = d.win.group.children.len();
    let mut th = RadioButtons::radio_buttons(Rect::new(18, 4, 62, 7), &[tr("~g~ruvbox (256 цветов)", "~g~ruvbox (256 colors)"), tr("~к~лассическая", "~C~lassic"), tr("~ч~ёрно-белая", "~M~onochrome")]);
    th.value = cfg.theme;
    let th = d.add(th);
    d.add(Label::new(Rect::new(2, 4, 18, 5), tr("~Т~ема", "~T~heme"), Some(th)));
    let mut autosave = CheckBoxes::check_boxes(Rect::new(2, 9, 63, 10), &[tr("~С~охранять всё перед сборкой", "~S~ave all before building")]);
    autosave.value = u32::from(cfg.autosave);
    d.add(autosave);
    groups.push(pages::ids_since(&d, start));

    let start = d.win.group.children.len();
    path_field(&mut d, 18, 4, "~c~argo", &cfg.cargo, 44);
    path_field(&mut d, 18, 7, tr("~о~тладчик", "~D~ebugger"), &cfg.debugger, 44);
    d.add(StaticText::new(
        Rect::new(2, 12, 63, 15),
        tr("Отладчик: rust-lldb, gdb… Пусто — подбор из PATH.\ntvision-rs: Git или каталог для новых проектов.\nУстановка инструментов — в справке F1.", "Debugger: rust-lldb, gdb… Leave blank to search PATH.\ntvision-rs: Git or a directory for new projects.\nSee F1 for tool installation."),
    ));
    groups.push(pages::ids_since(&d, start));

    let start = d.win.group.children.len();
    let mut enabled = CheckBoxes::check_boxes(Rect::new(2, 4, 63, 5), &[tr("Включить серверы ~L~SP", "Enable ~L~SP servers")]);
    enabled.value = u32::from(cfg.lsp_enabled);
    d.add(enabled);
    path_field(&mut d, 18, 7, tr("Сервер ~R~ust", "~R~ust server"), &cfg.lsp_command, 44);
    path_field(&mut d, 18, 10, tr("Сервер ~T~OML", "~T~OML server"), &cfg.toml_lsp_command, 44);
    d.add(StaticText::new(
        Rect::new(2, 12, 63, 15),
        tr("Rust: rust-analyzer. TOML: crates-lsp.\nПустой сервер TOML — выключен.\nДиагностика — Код → Серверы LSP.", "Rust: rust-analyzer. TOML: crates-lsp.\nLeave the TOML server blank to disable it.\nDiagnostics are under Code → LSP servers."),
    ));
    groups.push(pages::ids_since(&d, start));

    let start = d.win.group.children.len();
    let mut editor = CheckBoxes::check_boxes(
        Rect::new(2, 4, 63, 11),
        &[
            tr("Подсвечивать ~с~троку курсора", "Highlight cursor ~l~ine"),
            tr("Подсвечивать с~т~олбец курсора", "Highlight cursor col~u~mn"),
            tr("~r~ustfmt при сохранении (.rs)", "~r~ustfmt on save (.rs)"),
            tr("~З~акрывать скобки и кавычки", "~C~lose brackets and quotes"),
            tr("~П~одсказки при наборе", "Completion while ~t~yping"),
            tr("Вставлять пробелы вместо ~T~ab", "Insert s~p~aces instead of Tab"),
            tr("~В~изуальный перенос строк", "Wrap long lin~e~s"),
        ],
    );
    editor.value = u32::from(cfg.hl_line)
        | (u32::from(cfg.hl_col) << 1)
        | (u32::from(cfg.fmt_on_save) << 2)
        | (u32::from(cfg.auto_close) << 3)
        | (u32::from(cfg.auto_complete) << 4)
        | (u32::from(cfg.tab_to_spaces) << 5)
        | (u32::from(cfg.wrap_lines) << 6);
    d.add(editor);
    let width = d.add(SpinBox::new(Rect::new(27, 12, 35, 13), 1, 16).with_value(cfg.tab_width as i64));
    d.add(Label::new(Rect::new(2, 12, 27, 13), tr("~Ш~ирина табуляции", "Tab ~w~idth"), Some(width)));
    groups.push(pages::ids_since(&d, start));

    let mut language = RadioButtons::radio_buttons(Rect::new(26, 12, 63, 14), &["~Р~усский", "~E~nglish"]);
    language.value = u32::from(cfg.language == tvision::locale::Language::En);
    language.sel = language.value as usize;
    let language = d.add(language);
    let label = d.add(Label::new(
        Rect::new(2, 12, 26, 13),
        tr("~Я~зык интерфейса", "Interface ~l~anguage"),
        Some(language),
    ));
    groups[0].extend([language, label]);
    d.add(StaticText::new(Rect::new(3, 17, 63, 18), tr("Ctrl+PgUp/PgDn — разделы.", "Ctrl+PgUp/PgDn switches pages.")));
    action_cancel(&mut d, 19, tr("Со~х~ранить", "~S~ave"));
    PagedDialog::new(d, [tr("~1~ Общие", "~1~ General"), tr("~2~ Инструменты", "~2~ Tools"), tr("~3~ Серверы", "~3~ Servers"), tr("~4~ Редактор", "~4~ Editor")].into_iter().zip(groups).collect())
}

/// Перенести значения из диалога [`options_dialog`] в настройки: пустые поля
/// программ (cargo, сервер LSP) оставляют прежнее значение.
pub fn read_options(cfg: &mut Config, v: &Value) {
    let v = strs(v);
    cfg.theme = v.first().and_then(|x| x.as_u32()).unwrap_or(0).min(2);
    let flags = v.get(1).and_then(|x| x.as_u32()).unwrap_or(1);
    cfg.autosave = flags & 1 != 0;
    cfg.lsp_enabled = v.get(4).and_then(|x| x.as_u32()).unwrap_or(1) != 0;
    let cargo = s_at(&v, 2);
    if !cargo.trim().is_empty() {
        cfg.cargo = cargo.trim().to_string();
    }
    cfg.debugger = s_at(&v, 3).trim().to_string();
    let lsp = s_at(&v, 5);
    if !lsp.trim().is_empty() {
        cfg.lsp_command = lsp.trim().to_string();
    }
    // Сервер Cargo.toml (crates-lsp): пустое поле — выключен.
    cfg.toml_lsp_command = s_at(&v, 6).trim().to_string();
    let hl = v.get(7).and_then(|x| x.as_u32()).unwrap_or(127);
    cfg.hl_line = hl & 1 != 0;
    cfg.hl_col = hl & 2 != 0;
    cfg.fmt_on_save = hl & 4 != 0;
    cfg.auto_close = hl & 8 != 0;
    cfg.auto_complete = hl & 16 != 0;
    cfg.tab_to_spaces = hl & 32 != 0;
    cfg.wrap_lines = hl & 64 != 0;
    if let Some(width) = v.get(8).and_then(Value::as_int) {
        cfg.tab_width = width.clamp(1, 16) as usize;
    }
    if let Some(language) = v.get(9).and_then(Value::as_u32) {
        cfg.language = if language == 0 { tvision::locale::Language::Ru } else { tvision::locale::Language::En };
    }
}

// ======================================================================
// Недавние проекты
// ======================================================================

/// Диалог «Недавние проекты»: список каталогов и его номер для чтения выбора.
pub fn recent_dialog(recent: &[String]) -> (Dialog, ViewId) {
    let mut d = Dialog::centered(70, 16, tr("Недавние проекты", "Recent Projects"));
    let sb = d.add(ScrollBar::new(Rect::new(66, 2, 67, 12)));
    let mut l = ListBox::new(Rect::new(2, 2, 66, 12), 1, Some(sb));
    l.set_items(recent.to_vec());
    let id = d.add(l);
    action_cancel(&mut d, 13, tr("~О~ткрыть", "~O~pen"));
    d.select(id);
    (d, id)
}

#[cfg(test)]
mod tests;
