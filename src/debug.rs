//! Запуск отладчика (rust-lldb, rust-gdb, lldb, gdb) после сборки.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::model::{cargo_layout, cargo_package_name, BuildOptions, CargoLayout};

/// Семейство отладчика: от него зависят аргументы запуска.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DebuggerKind {
    /// Обёртка из поставки Rust (`rust-lldb`, `rust-gdb`) с выводом типов Rust.
    RustWrapper,
    /// Обычный LLDB.
    Lldb,
    /// Обычный GDB.
    Gdb,
}

/// Какой отладчик выбран и как он запускается.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Debugger {
    /// Команда отладчика (имя из PATH или полный путь).
    pub program: String,
    /// Семейство отладчика.
    pub kind: DebuggerKind,
}

/// Программа запускается и отвечает на `--version`.
fn works(program: &str) -> bool {
    Command::new(program)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Имя программы без каталога и расширения, строчными буквами.
fn stem(cmd: &str) -> String {
    Path::new(cmd).file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Семейство отладчика по имени программы: `rust-*` — обёртка, `*gdb*` —
/// GDB, остальное — LLDB.
pub fn classify(program: &str) -> DebuggerKind {
    let s = stem(program);
    if s.contains("gdb") {
        if s.contains("rust") {
            DebuggerKind::RustWrapper
        } else {
            DebuggerKind::Gdb
        }
    } else if s.contains("rust") {
        DebuggerKind::RustWrapper
    } else {
        DebuggerKind::Lldb
    }
}

const AUTO: &[&str] = &["rust-lldb", "rust-gdb", "lldb", "gdb"];

/// Подобрать отладчик: `override_cmd` из настроек или первый из PATH.
pub fn resolve(override_cmd: &str) -> Option<Debugger> {
    if !override_cmd.trim().is_empty() {
        let p = override_cmd.trim();
        return works(p).then(|| Debugger { program: p.to_string(), kind: classify(p) });
    }
    AUTO.iter().find(|c| works(c)).map(|&p| Debugger { program: p.to_string(), kind: classify(p) })
}

/// Каталог профиля в `target`: dev — `debug`, свой профиль — по имени.
fn profile_dir(profile: &str) -> &str {
    match profile.trim() {
        "" | "dev" | "debug" => "debug",
        "release" => "release",
        p => p,
    }
}

/// Каталог `target/…/profile` с учётом `--target`.
pub fn target_exe_dir(workspace: &Path, opts: &BuildOptions) -> PathBuf {
    let mut t = workspace.join("target");
    if !opts.target.trim().is_empty() {
        t.push(opts.target.trim());
    }
    t.push(profile_dir(&opts.profile));
    t
}

/// Пакет, чью программу отлаживать: из параметров сборки, по файлу в
/// workspace, из `Cargo.toml` или по имени каталога.
fn package_for_run(workspace: &Path, opts: &BuildOptions, layout: &CargoLayout, file: Option<&Path>) -> String {
    if !opts.package.trim().is_empty() {
        return opts.package.trim().to_string();
    }
    if let Some(name) = layout.run_package(file) {
        return name;
    }
    std::fs::read_to_string(workspace.join("Cargo.toml"))
        .ok()
        .and_then(|t| cargo_package_name(&t))
        .unwrap_or_else(|| workspace.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "app".into()))
}

/// Имя исполняемого файла пакета (`.exe` в Windows).
fn exe_name(crate_name: &str) -> String {
    #[cfg(windows)]
    {
        format!("{}.exe", crate_name)
    }
    #[cfg(not(windows))]
    {
        crate_name.to_string()
    }
}

/// Путь к исполняемому файлу после `cargo build` (эвристика по имени пакета).
pub fn binary_path(workspace: &Path, opts: &BuildOptions, file: Option<&Path>) -> Option<PathBuf> {
    let layout = cargo_layout(workspace);
    let name = package_for_run(workspace, opts, &layout, file);
    let dir = target_exe_dir(workspace, opts);
    let direct = dir.join(exe_name(&name));
    if direct.is_file() {
        return Some(direct);
    }
    let underscored = name.replace('-', "_");
    if underscored != name {
        let alt = dir.join(exe_name(&underscored));
        if alt.is_file() {
            return Some(alt);
        }
    }
    None
}

/// Синтаксис команд отладчика: gdb (`-ex`) или lldb (`-o`); обёртки
/// rust-gdb и rust-lldb принимают те же аргументы, что и сам отладчик.
fn gdb_like(program: &str) -> bool {
    stem(program).contains("gdb")
}

/// Аргументы отладчика: точки останова (по имени файла и строке — так их
/// находят и lldb, и gdb), аргументы программы и запуск `binary`.
pub fn debugger_args(gdb: bool, binary: &Path, prog_args: &[String], breakpoints: &[(PathBuf, usize)]) -> Vec<OsString> {
    let mut v: Vec<OsString> = Vec::new();
    let name = |f: &Path| {
        let n = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if n.contains(' ') {
            format!("\"{n}\"")
        } else {
            n
        }
    };
    if gdb {
        v.push("-q".into());
        for (f, l) in breakpoints {
            v.extend(["-ex".into(), format!("break {}:{l}", name(f)).into()]);
        }
        if !prog_args.is_empty() {
            v.extend(["-ex".into(), format!("set args {}", shell_join(prog_args)).into()]);
        }
        v.extend(["-ex".into(), "run".into(), binary.as_os_str().to_owned()]);
    } else {
        for (f, l) in breakpoints {
            v.extend(["-o".into(), format!("breakpoint set --file {} --line {l}", name(f)).into()]);
        }
        v.extend(["-o".into(), "run".into(), "--".into(), binary.as_os_str().to_owned()]);
        v.extend(prog_args.iter().map(OsString::from));
    }
    v
}

/// Сдвиг точек останова (строки с 1) после правки: строки выше `pivot` и
/// она сама не трогаются, ниже — на `delta`; точка из удалённых строк
/// встаёт на `pivot`. Результат — по порядку, без повторов, в `1..=count`.
pub fn shift_breakpoints(lines: &[usize], pivot: usize, delta: isize, count: usize) -> Vec<usize> {
    let mut v: Vec<usize> = lines
        .iter()
        .map(|&l| if l > pivot { (l as isize + delta).max(pivot as isize) as usize } else { l })
        .map(|l| l.clamp(1, count.max(1)))
        .collect();
    v.sort();
    v.dedup();
    v
}

/// Склеить аргументы в командную строку, взяв в кавычки те, где есть пробелы,
/// кавычки или `\`.
fn shell_join(args: &[String]) -> String {
    args.iter()
        .map(|a| {
            if a.chars().any(|c| c.is_whitespace() || c == '"' || c == '\\') {
                format!("\"{}\"", a.replace('\\', "\\\\").replace('"', "\\\""))
            } else {
                a.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// После отладчика: показать код завершения и ждать Enter, чтобы вывод
/// отладчика не стёрся при возврате в RIDE.
fn pause_return(code: Option<i32>) -> Option<i32> {
    println!("{}", crate::ui_format!("\n— Сеанс отладки завершён (код {}). Нажмите Enter, чтобы вернуться в RIDE…", "\n— Debug session ended (code {}). Press Enter to return to RIDE…", code.map(|c| c.to_string()).unwrap_or("?".into())));
    let mut s = String::new();
    let _ = std::io::stdin().read_line(&mut s);
    code
}

/// Запуск отладчика в терминале (среда скрыта, как у `cargo run`) на
/// собранном бинарнике — и для обёрток rust-lldb/rust-gdb: под `cargo run`
/// отлаживался бы сам cargo, и точки останова в программе не срабатывали бы.
pub fn debug_foreground(
    workspace: &Path,
    dbg: &Debugger,
    opts: &BuildOptions,
    prog_args: &[String],
    file: Option<&Path>,
    breakpoints: &[(PathBuf, usize)],
) -> Result<Option<i32>, String> {
    let bin = binary_path(workspace, opts, file)
        .ok_or_else(|| crate::ui_format!("не найден исполняемый файл в {} — сначала соберите проект (F9)", "no executable found in {}. Build the project first (F9)", target_exe_dir(workspace, opts).display()))?;
    debug_binary_foreground(workspace, dbg, &bin, prog_args, breakpoints)
}

pub(crate) fn debug_binary_foreground(
    workspace: &Path,
    dbg: &Debugger,
    binary: &Path,
    prog_args: &[String],
    breakpoints: &[(PathBuf, usize)],
) -> Result<Option<i32>, String> {
    let args = debugger_args(gdb_like(&dbg.program), binary, prog_args, breakpoints);
    let st =
        Command::new(&dbg.program).args(&args).current_dir(workspace).status().map_err(|e| crate::ui_format!("не удалось запустить {}: {}", "couldn't start {}: {}", dbg.program, e))?;
    Ok(pause_return(st.code()))
}

#[cfg(test)]
mod tests;
