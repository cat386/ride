# RIDE User Guide

[Русская версия этого руководства](guide.ru.md).

Updated December 6, 2026.

This guide has been checked against the source code: menus, command handlers,
and the LSP client. Screenshots are captured from the actual application:
the `tests/screenshots.rs` test runs RIDE in a 100×30 virtual terminal,
executes scenarios, and saves the screen (`Program::screen()`) as SVG, using
the terminal's colors and vector frames:

~~~sh
cargo test --locked --test screenshots -- --ignored
~~~

## How to use this guide

Start with the short scenarios below; each one includes an expected result.
Then read the details about the editor, LSP, Git, and settings.

- [Launch and a sample project](#launch-and-a-sample-project)
- [Menu map](#menu-map)
- [Command palette](#command-palette)
- [Everyday workflows](#everyday-workflows)
- [Editor and assistance](#editor-and-assistance)
- [Messages and notifications](#messages-and-notifications)
- [Working with Git](#working-with-git)
- [Settings and troubleshooting](#settings-and-troubleshooting)
- [Quick reference](#quick-reference)

Menu labels in bold are quoted in Russian, as they appear in the current UI.

## Launch and a sample project

To build RIDE, you need Rust, Cargo, and access to its dependencies. tvision-rs
is configured as a Git dependency in `Cargo.toml`; `Cargo.lock` pins its
revision. See the [README](../README.md) for setup instructions.

From the repository directory:

~~~sh
cargo run --locked --release --bin ride
cargo run --locked --release --bin ride -- path/to/project-directory
cargo run --locked --release --bin ride -- path/to/Cargo.toml
~~~

The equivalent invocation for a built application is **ride PATH**.
Quote paths that contain spaces. Specifying `--bin ride` avoids ambiguity
with the sample `ride-fake-lsp` server in the repository.

With no arguments, the IDE opens its start page, where you can create or open
a project, clone a repository, or select a recent project.

![Start page](screens/start.svg)

*Figure 1. Start page: create a project, open or clone one, or select a recent project.*

A RIDE project is a directory containing `Cargo.toml`. The first time it is
opened, the IDE creates `.ride/project.yaml` (open files, build options, and
breakpoints) and `.ride/.gitignore` so IDE state is not added to Git; source
files are not changed. For a first trial, creating a new directory is
recommended.

IDE settings are stored separately from projects. To use an isolated
configuration, set `RIDE_CONFIG`. For example, in PowerShell from the
repository directory:

~~~powershell
$env:RIDE_CONFIG = Join-Path $env:TEMP 'ride-guide-settings.json'
cargo run --locked --release --bin ride
Remove-Item Env:RIDE_CONFIG
~~~

Choose a filename that has not been used before to start with a clean
configuration. The last command removes only the environment variable from
the current PowerShell process; it does not delete the settings file.
Normally, Windows uses `%APPDATA%/ride.json`; Unix uses
`$XDG_CONFIG_HOME/ride.json` or `$HOME/.config/ride.json`.

Path fields—such as the new-project directory, clone destination, Git path,
and commands for Cargo, the debugger, and servers in Environment Options—
suggest matching file and directory names as you type. The suggestion is
shown dimmed; → or End accepts it, while ↑ and ↓ cycle through other options.

The Environment Options dialog occupies 90×22 cells, so the terminal must
be at least 90 columns wide. A 120×40 terminal is a practical size for using
several windows. A height of 25 rows or more leaves room for the menu and
status line. F5 maximizes the working window, but cannot guarantee that wide
dialogs will fit on a small screen.

## Menu map

| Menu | Contents |
| --- | --- |
| Файл (File) | New, open, recent and close project; clone; new file; save; terminal; Environment Options; exit |
| Правка (Edit) | Undo and redo; clipboard; delete selection; select all |
| Код (Code) | Find and replace in a file or project; go to line, file, or symbol; completion; definition; references; code actions; rename; LSP servers |
| Проект (Project) | Project tree, dependencies, Git |
| Сборка (Build) | Check, build, run, debug and breakpoints; build options; tests; clean; problems; stop |
| Окно (Window) | Command palette, open windows, panels, layout, switching, resizing, and closing windows |
| Справка (Help) | Help (F1), keys, RIDE information |

Commands depend on context: without a project, open file, or LSP server,
some menu items are unavailable.

Tab / Shift+Tab move between dialog fields; Esc cancels. In multi-page
settings, Ctrl+PgUp / Ctrl+PgDn switch sections; the selected section is
marked with a dot. **Сохранить** (Save) applies fields from all sections
and closes the dialog.

If the terminal is too small for the saved layout, panels shrink.
**Окно → Раскладка по умолчанию** (Window → Default Layout) restores their
positions.

## Open windows

Alt+W (**Окно → Открытые окна**, Window → Open Windows) lists open files:
editor windows, including files outside the project and new “Untitled”
files. Panels such as Project and Messages are not included. The current
window is first, followed by the windows in their on-screen order. Each
entry shows the filename, its path relative to the project root (or the
full path for a file outside the project), and `*` when it has unsaved
changes.

The previously active window is selected, so Alt+W, Enter returns to the
file you were just using. Use ↑ / ↓ to select an entry; Enter or a
double-click raises that editor window and gives it focus. Esc closes the
list without switching. If no files are open, a short message is shown
instead.

## Command palette

Ctrl+F10 (**Окно → Палитра команд**, Window → Command Palette) opens a list
of all menu commands currently available, along with their shortcuts. Type
part of a command name—such as “сохр”, “тест”, or “git”—to filter the list;
use ↑ / ↓ to select a command and Enter to run it. Commands that are
unavailable in the current context are omitted. The palette is useful for
finding a command without remembering its menu, and for learning its
shortcut.

![Command palette](screens/palette.svg)

*Figure 2. The command palette finds “Сохранить” (Save, F2) and “Сохранить всё” (Save All, Shift+F2) for the query “сохр”.*

The palette, Go to File, and symbol lists also understand queries typed
with a different keyboard layout: “ьфшт” finds the same result as “main”.

## Everyday workflows

### 1. Create and run a basic Rust program

1. Choose **Файл → Новый проект** (File → New Project).
2. Enter `guide_rust` as the name and select an existing parent directory.
   The IDE creates a subdirectory named after the project, containing
   `Cargo.toml` and `src/main.rs`.
3. `src/main.rs` opens in the editor automatically.
4. Run **Сборка → Проверить код** (Build → Check, Alt+F9). Expected result:
   Cargo completes without errors in Messages.
5. Press Ctrl+F9 (**Запустить приложение**, Run Application). When the
   program exits, press Enter to return to the IDE.
6. Change the text in `println!`, save with F2, and run again. Expected
   result: the program prints the new text.

F9 only builds the project; Ctrl+F9 builds and runs it.

![Project in the editor](screens/editor.svg)

*Figure 3. The new `hello` project: `src/main.rs` in the editor, the project tree on the right, and Messages at the bottom.*

### 2. Open a project and find an error

1. Choose **Файл → Открыть проект** (File → Open Project) and select the
   project's `Cargo.toml`. You can also pass the project directory as a
   command-line argument.
2. Open a source file with **Файл → Открыть файл** (File → Open File,
   Ctrl+O) or from the project tree.
3. In a test Rust project, temporarily add an unknown name to an expression,
   save with F2, and run Alt+F9.
4. Open **Сборка → Ошибки и предупреждения** (Build → Errors and Warnings,
   Ctrl+F8). Press Enter on a problem to open the file at the reported
   location.
5. Correct the name, save, and run Alt+F9 again.

F8 / Shift+F8 move to the next / previous error. Messages also contains
ordinary command output. Errors and Warnings combines diagnostics that have
file locations, including LSP diagnostics.

![Errors and Warnings (Ctrl+F8) after Alt+F9](screens/problems.svg)

*Figure 4. Errors and Warnings after Alt+F9: unknown name `totl` on line 3, marked with ● in the line-number gutter.*

Workspace members appear as separate nodes. You can explicitly select a
package in **Сборка → Параметры сборки** (Build → Build Options). Otherwise,
when running, the IDE tries to select a member based on the file in the
topmost editor window, then falls back to an available package with an
executable. Build options can limit the set of packages being built.

### 3. Run the test under the cursor and find a failure

1. Add a test module to `src/main.rs` in a Rust project:

~~~rust
fn double(x: i32) -> i32 {
    x * 2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doubles() {
        assert_eq!(double(2), 4);
    }

    #[test]
    fn fails() {
        assert_eq!(double(2), 5);
    }
}
~~~

2. Place the cursor inside `fails` and press F7 (**Сборка → Тест под
   курсором**, Build → Test Under Cursor). Only that test runs
   (`cargo test tests::fails -- --exact`).
3. Expected result: a “✖ Тесты” (“Tests”) notification in the lower-right
   corner, the panic line in Messages, and a ● marker on the `assert_eq!`
   line. F8 or Enter on the panic line navigates to the failure.
4. Change 5 to 4, save, and press Shift+F7 (**Повторить тесты**, Repeat
   Tests) to run the previous test again.

![Failed test](screens/tests.svg)

*Figure 5. Failed test: ● on line 20, the panic in Messages, and a notification with the result; ♦ on line 15 is a breakpoint.*

With the cursor in a module outside a test, all tests in that module run.
At the root of `main.rs` or `lib.rs`, all tests run. Files under `tests/`,
`src/bin/`, and `examples/` run using their own Cargo target (`--test`,
`--bin`, or `--example`). **Сборка → Тесты** (Build → Tests) runs all
project tests.

### 4. Set a breakpoint and debug

1. Place the cursor on a line and press Ctrl+B (**Сборка → Точка останова**,
   Build → Breakpoint). A ♦ appears in the line-number gutter; press Ctrl+B
   again to remove it.
2. Press Shift+F5 (**Сборка → Отладка**, Build → Debug). The project is
   built, then a debugger (`rust-lldb`, `rust-gdb`, `lldb`, or `gdb`) starts
   the program from `target/`, receives breakpoints as `break file:line`,
   and stops at the first one.
3. Use the debugger as usual. After it exits, press Enter to return to the IDE.

Breakpoints are stored in `.ride/project.yaml` and move with the code when
lines are inserted or deleted above them. **Сборка → Убрать точки останова**
(Build → Remove Breakpoints) clears all breakpoints. Set the debugger path
in **Файл → Параметры среды → Инструменты** (File → Environment Options →
Tools); an empty field means search on `PATH`.

### 5. Add a dependency

1. Open **Проект → Зависимости** (Project → Dependencies) to see packages
   from `Cargo.toml`, their versions and features, and a `[dev]` marker for
   development dependencies.
2. **Добавить** (Add) runs `cargo add`. The input accepts anything supported
   by `cargo add`, for example: `serde -F derive`, `anyhow@1`,
   `--dev tempfile`, or `--path ../lib`.
3. **Удалить** (Remove) runs `cargo remove` for the selected package;
   **Обновить версии** (Update Versions) runs `cargo update`.

Cargo output appears in Messages. `Cargo.toml` is reloaded automatically in
both the dependency list and an open editor.

![Project dependencies](screens/dependencies.svg)

*Figure 6. Project dependencies: anyhow, serde with the derive feature, and the tempfile development dependency.*

### 6. Create, rename, and delete files in the project tree

On a directory or file in the project tree:

| Key | Action |
| --- | --- |
| Ins | Create a file in the selected directory (or next to the selected file) |
| Ctrl+R | Rename a file |
| Del | Delete a file after confirmation |

For `.rs` files, the `mod name;` declaration in the parent module
(`main.rs`, `lib.rs`, `name.rs`, or `mod.rs`) is added, renamed, or removed
automatically. Open editor windows and breakpoints follow the file.

## Editor and assistance

### Find, save, and paste

| Editor action | Key / menu |
| --- | --- |
| Open file | Ctrl+O |
| Save / Save All | F2 / Shift+F2 |
| Find / Replace / Find Next | F3 / Ctrl+H / Ctrl+L |
| Go to line | Alt+G |
| Go to project file | Ctrl+P |
| Symbol in file / project | Ctrl+F12 / Ctrl+N (requires LSP) |
| Search / Replace in Project | Код → Найти в файлах / Заменить в файлах |
| Command palette | Ctrl+F10 |
| Copy / Cut / Paste | Ctrl+C / Ctrl+X / Ctrl+V |
| Paste | Also Shift+Insert or Правка → Вставить |
| Close window | Alt+F3 |

When “Закрывать скобки и кавычки” (Auto-close Brackets and Quotes) is
enabled, typing an opening round, square, or curly bracket or a double quote
creates a matching pair in supported contexts. The cursor stays inside.
Typing a closing character can skip over its automatically inserted
counterpart. Pairing is skipped before a word and inside strings and
comments. Single quotes are not auto-paired.

Pasting through IDE commands inserts text without auto-pairing or
completion. Terminal paste is a separate path: if the terminal sends it as
ordinary keystrokes, the editor cannot distinguish it from typing. For
predictable results, use **Правка → Вставить** (Edit → Paste).

“rustfmt при сохранении (.rs)” (rustfmt on save for `.rs`) formats Rust
files when they are saved; the `rustfmt` executable must be available.
Without a selection, Tab inserts spaces up to the next position divisible
by four.

### Context menu

Right-clicking text opens a menu at the pointer: Cut, Copy, Paste; Go to
Definition, Find References, Go to Line; Code Actions and Rename. The items
and shortcuts match the **Правка** (Edit) and **Код** (Code) menus. The
mnemonic letter for “Переименовать” (Rename) in this context menu is “и”.

Clicking outside a selection first moves the cursor to the clicked
position and clears the selection, so Go to Definition and Rename act on
the word under the pointer. Clicking inside a selection preserves it, which
is useful for copying and cutting. Currently unavailable commands are
disabled: Cut and Copy when there is no selection; navigation, code
actions, and rename when no LSP server is available. Esc or clicking
outside closes the menu. Shift+F10 opens it from the keyboard, one line
below the cursor.

### Go to a file or symbol

Ctrl+P (**Код → Перейти к файлу**, Code → Go to File) lists project files.
Typing filters the list: filename characters must appear in order, and a
match in the filename ranks above one in the path. Use ↑ / ↓ to select and
Enter to open.

![Go to File](screens/goto_file.svg)

*Figure 7. Go to File: the query “ma” finds `src\main.rs`.*

The same filtered list is used by Ctrl+F12 (**Символ в файле**, Symbol in
File: functions, types, and constants in the current file, with declaration
lines) and Ctrl+N (**Символ в проекте**, Symbol in Project; by default,
searches for the word under the cursor). Symbols are provided by the LSP
server, so these commands are unavailable without one.

![Symbols in a file](screens/symbols.svg)

*Figure 8. Symbols in a file: functions `add`, `helper`, and `main`, with line numbers.*

Ctrl+F6 (**Код → Переименовать**, Code → Rename) renames the symbol under
the cursor across files using the LSP server. Changed files open in the
editor but are not saved automatically—review the changes and press
Shift+F2.

### Find and replace in files

**Код → Найти в файлах** (Code → Find in Files) searches all project files.
Matches appear in Messages with a › marker; F8 / Shift+F8 move through
them. The dialog supports file masks (`*.rs *.toml`; leave empty for all
text files), case sensitivity, and whole-word matching. The previous query
is remembered.

![Find in Files](screens/find_files.svg)

*Figure 9. Find in Files: two occurrences of `double` in Messages, marked with ›; the summary reads “Найдено: 5 в файлах: 1” (“Found: 5 in files: 1”).*

**Код → Заменить в файлах** (Code → Replace in Files) first shows the
matches and then asks for confirmation. Open files are changed in the
editor—Ctrl+Z undoes the replacement—while other files are changed on disk.

![Replace in Files](screens/replace_in_files.svg)

*Figure 10. Replace “Hello” with “Привет” in all text files in the project.*

### A file changed on disk

If an open file is changed externally—for example by `cargo fmt`, Git in a
console, or another editor—the IDE detects it within a second. A file with
no unsaved edits is reloaded automatically, with a notification; Ctrl+Z
restores the previous text. If the editor has unsaved edits, the IDE asks
whether to reload. A file deleted from disk remains open as modified; F2
saves it again.

### Configure LSP and try Hover

1. Install the servers outside the editor: **rustup component add
   rust-analyzer**. For `Cargo.toml`, install **cargo install --locked
   crates-lsp**.
2. Open **Файл → Параметры среды → Серверы** (File → Environment Options →
   Servers). Enable “Включить серверы LSP” (Enable LSP Servers). **Сервер
   Rust** configures the rust-analyzer command; **Сервер TOML** configures
   crates-lsp. An empty TOML field disables the second server. Save settings.
3. Open a Rust project and an `.rs` file. Wait for the server to become
   ready; startup and errors appear in Messages.
4. Use this `src/main.rs` in a test project:

~~~rust
/// Складывает два целых числа.
fn sum(a: i32, b: i32) -> i32 {
    a + b
}

fn main() {
    let result = sum(2, 3);
    println!("{result}");
}
~~~

5. Save the file and place the mouse over `sum` at the call site. After
   400 ms, an **LSP Hover** request is sent. When the server responds,
   available information—such as the signature, type, or documentation—is
   shown. Server response time adds to the delay.
6. Move the pointer from the name into the tooltip frame. The tooltip stays
   open while the pointer is over the name or inside the frame. It hides
   300 ms after the pointer leaves; moving back cancels dismissal. Hovering
   over another name sends a new request after the usual 400 ms delay.
   Long text scrolls with the wheel over the tooltip without scrolling the
   code; a scrollbar appears on the right edge. Esc, typing, document
   changes, and closing the file dismiss the tooltip.
7. Place the text cursor on `sum` and press F12 to go to its declaration,
   then Alt+← to return.

Hover requires server support and mouse-movement events from the terminal.
No tooltip is shown if there is no response or the response is empty.
Responses for an earlier mouse position or a changed document are
discarded. The tooltip is drawn inside the editor and does not take
keyboard focus. At most 12 lines are visible at once; scroll to see the
rest. Its scroll position resets when the content changes. The mouse
pointer is not moved automatically.

Markdown responses are rendered with headings, lists, block and inline
code, emphasis, and links. In the terminal, emphasis is shown with color;
links include their addresses and do not open when clicked. HTML is not
executed. `plaintext` responses are displayed literally, including markup
characters. There is no separate Hover setting in the current settings.

Hovering over a marked LSP error or warning for 400 ms shows a diagnostic
tooltip. It contains the severity, full message, source, and diagnostic
code, when provided by the server. If ranges overlap, errors appear before
warnings. Messages are displayed literally; Markdown characters are not
interpreted. An available Hover response is shown below the diagnostic;
the diagnostic works even without one.

The tooltip also works over a marked space or tab, or over a marker at the
end of a line or on an empty line. It remains visible while the pointer is
over the diagnostic range or frame; leaving starts the 300 ms dismissal
delay. Long messages scroll inside the frame without moving the code. New
server diagnostics refresh the content and reset scrolling. Esc, typing,
document changes, and closing the file dismiss the tooltip.

Completion is available with Ctrl+Space. In `.rs` files, an automatic list
appears after two identifier letters, and after a dot or double colon.
Arrows select an item, Tab inserts it, and Esc closes the list. In an
automatically opened list, Enter inserts a newline until an item is selected
with the arrows. Without LSP, a project word list is available, but it does
not provide Hover, diagnostics, or semantic navigation.

Signature help appears automatically when you type `(` or `,` in a
function call. The call signature appears on the right side of the status
line, with the current parameter marked by ‹ ›. The hint disappears when
you close the parenthesis.

![Signature help](screens/signature.svg)

*Figure 11. Signature help: after `add(1, `, the status line shows `fn add(a: i32, ‹b: i32›)`.*

Shift+F12 finds references; Alt+Enter (or Ctrl+.) requests code actions.
Available actions depend on the server. In `Cargo.toml`, crates-lsp can
complete versions and features and show dependency version information;
access to crates.io requires a network connection. Restart both servers
with **Код → Серверы LSP → Перезапустить серверы** (Code → LSP Servers →
Restart Servers).

## Messages and notifications

Messages—the bottom panel—collects Cargo output, search results, and IDE
events: ■ indicates an error, ▲ a warning, and › a search match. Press
Enter or double-click a line with a location to open the file at that line.

The IDE also shows build, test, run, and Git results, as well as files
reloaded from disk, in a notification at the lower-right corner. Errors
are red. Notifications remain visible even when the editor covers Messages,
do not take focus, and disappear after a few seconds or when clicked. See
the failed-test screenshot above for an example.

You can run a console program directly in Messages using the
“Запуск Ctrl+F9 — в окне сообщений” (Run Ctrl+F9 in Messages) option in
**Сборка → Параметры сборки** (Build → Build Options). Ctrl+F9 then runs
`cargo run` in the background, and output and panics with locations appear
in Messages. **Сборка → Остановить** (Build → Stop) interrupts the program.
The program cannot receive keyboard input this way, so run full-screen
programs (such as those using tvision-rs) in the terminal as usual.

## Working with Git

All commands are in **Проект → Git** (Project → Git). The system Git
executable is required; configure its full path through **Путь к Git**
(Git Path). Set the author with **Автор: этот репозиторий** (Author: This
Repository) or **Автор: глобально** (Author: Global). The latter changes
the global Git setting; for a tutorial project, the repository-specific
setting is sufficient.

### Make a local commit without pushing

1. In a separate project, choose **Проект → Git → Создать репозиторий**
   (Project → Git → Create Repository).
2. Set the author for this repository if it has not been configured.
3. Save files (Shift+F2), then open **Проект → Git → Изменения** (Project →
   Git → Changes).
4. Select a file and choose **Изменения** (Changes) to compare versions.
5. Press **+ В индекс** (Stage). **Изменения индекса** (Staged Changes)
   shows what is staged; **− Из индекса** (Unstage) removes the file from
   the index without discarding working-tree changes.
6. Repeat for the files you want. Press **Коммит** (Commit), enter a
   message, and confirm. The commit contains the entire current index, not
   just the selected line.
7. Open **История коммитов** (Commit History); the new commit should appear.
   This workflow does not push anything to a server.

![Git panel](screens/git_panel.svg)

*Figure 12. Git panel: modified `src/main.rs` and action buttons.*

The window shows the state of files on disk. **Обновить** (Refresh)
reloads it after saving or running an external operation. **Фильтр** (Filter)
switches between all, conflicts, new, staged, and working-tree files.
Status codes match `git status`. **+ В индекс** and **− Из индекса** stage
or unstage a whole file; **Блоки +** and **Блоки −** stage or unstage
individual diff hunks, like `git add -p`.

### Compare versions and restore a file

**Изменения** (Changes) shows two versions side by side: the index on the
left and the working copy on the right. **Изменения индекса** (Staged
Changes) compares HEAD on the left with the index on the right. Lines are
marked: `~` changed, `+` added, and `−` deleted; gaps align both sides.
The header shows counts for each kind of change; F8 / Shift+F8 navigate
between changes. Binary files and files larger than 2 MiB are shown with
ordinary `git diff`.

![Compare versions](screens/git_compare.svg)

*Figure 13. Comparing versions: the index is on the left, the working copy on the right; line 2 changed and line 6 was added.*

**Открыть** (Open) opens the file in the editor; for a conflict, it
navigates to the first conflict marker. **Вернуть** (Revert) discards
working-copy changes to the file and restores its index version. This
cannot be undone, so the IDE asks for confirmation first.

### Clone, branches, and remote repositories

![Clone repository](screens/git_clone.svg)

*Figure 14. Clone Repository: URL, destination directory, and branch; “Список веток” (List Branches) requests branches from the server.*

1. Choose **Файл → Клонировать репозиторий** (File → Clone Repository),
   then enter a URL and parent directory. A subdirectory named after the
   repository is created there. An empty branch field means the default
   branch. **Список веток** (List Branches) is requested separately and is
   not required for cloning.
2. If the clone's root contains `Cargo.toml`, the IDE opens it as a project.
   For a repository without `Cargo.toml`, the Git panel is available.
3. **Выбрать ветку** (Select Branch) switches to a known branch; **Новая
   ветка** (New Branch) creates a branch from the current HEAD and switches
   to it. Save documents and review changes first.
4. **Добавить origin** (Add origin) connects the project to a remote
   repository. **Получить ссылки (fetch)** (Fetch) updates information
   about branches.
5. **Обновить ветку (pull)** (Pull) uses fast-forward and fails if the
   histories have diverged. **Pull со слиянием** (Pull with Merge) fetches
   and merges upstream when a merge commit is needed.
6. **Отправить ветку (push)** (Push) sends the current branch to origin
   and sets its upstream. Use it only when you intend to publish local
   commits.

**Слить с upstream** (Merge with Upstream) and **Rebase на upstream**
(Rebase onto Upstream) perform merge and rebase manually. If conflicts
occur, select the Conflicts filter, then **Открыть** (Open) a file to
navigate to the `<<<<<<<` marker. Resolve the conflict, stage the file,
and press **Продолжить** (Continue) to run `merge --continue` or
`rebase --continue`. **Отменить** (Abort) runs `merge --abort` or
`rebase --abort`.

Access uses the configured Git credential helper or SSH. The IDE does not
create permissions on the server. Operation summaries appear in
notifications; details and errors appear in Messages.

## Settings and troubleshooting

**Файл → Параметры среды** (File → Environment Options) has four sections:

| Section | Settings |
| --- | --- |
| Общие (General) | Theme and “Сохранять всё перед сборкой” (Save All Before Build) |
| Инструменты (Tools) | Cargo command and debugger |
| Серверы (Servers) | Global LSP switch and Rust and TOML server commands |
| Редактор (Editor) | Line/column highlighting, rustfmt, auto-pairs, typing suggestions |

![Environment Options, General section](screens/options.svg)

*Figure 15. Environment Options, General section: theme and save-before-build; Ctrl+PgUp / Ctrl+PgDn switch sections.*

**Сборка → Параметры сборки** (Build → Build Options) stores project
settings: Debug / Release or a custom profile, features,
all-features / no-default-features, target, workspace package, Cargo
arguments, and program arguments. Two checkboxes change command behavior:
“Проверка Alt+F9 — clippy” (Use clippy for Alt+F9) runs `cargo clippy`
instead of `cargo check`; “Запуск Ctrl+F9 — в окне сообщений” (Run
Ctrl+F9 in Messages) is described in [Messages and
notifications](#messages-and-notifications). **Сохранить** (Save) records
the options; **Сохранить и собрать** (Save and Build) records them and
starts a build. Clean uses the profile, target, and package options;
features are not passed to `cargo clean`.

![Build Options](screens/build_options.svg)

*Figure 16. Build Options: profile, features, target, package, and the clippy and run-in-Messages checkboxes.*

| Problem | What to check |
| --- | --- |
| Environment Options dialog does not fit | The dialog is 90 columns wide |
| Windows overlap or are too small | Окно → Раскладка по умолчанию (Window → Default Layout); F5 maximizes the working window |
| Cannot remember a command | Ctrl+F10 opens the command palette; search by name |
| “Symbol in File” is unavailable | Ctrl+F12, Ctrl+N, and Ctrl+F6 require an LSP server |
| Debugger not found | Set its path in Environment Options → Tools, or put `rust-lldb` / `rust-gdb` on `PATH` |
| No Hover tooltip | Check LSP readiness, Hover support, pointer position over a name, and terminal mouse events |
| Server does not start | Check its path in Servers and Messages; then restart it from Code |
| Build uses old text | Save with Shift+F2; check save-before-build |
| Git does not see editor changes | Save the file and press Refresh in the Git panel |
| Pasting creates bracket pairs | Use Правка → Вставить (Edit → Paste), not terminal paste |

Recent projects show the project name followed by a shortened path.
Press F4 to show the full path with horizontal scrolling.

## Quick reference

### Keys

| Context | Key | Action |
| --- | --- | --- |
| everywhere | F1 / F10 / Alt+X | Help / menu / exit |
| everywhere | F2 / Shift+F2 | Save / Save All |
| everywhere | F6 / Shift+F6, Alt+1…9 | Next / previous window; window by number |
| everywhere | Alt+W | List open files and switch to one |
| everywhere | Ctrl+F10 | Command palette |
| editor | F3 / Ctrl+H / Ctrl+L | Find / replace / find next |
| editor | Ctrl+O / Alt+F3 | Open file / close window |
| editor | Ctrl+P / Ctrl+F12 / Ctrl+N | Go to file / symbol in file / symbol in project |
| editor | Ctrl+F6 | Rename symbol across files |
| editor | Ctrl+Space, Tab | Completion; insert selected item |
| editor | mouse over a name | LSP Hover: request after 400 ms |
| editor | F12 / Alt+← / Shift+F12 | Go to definition / back / references |
| editor | Alt+Enter, Alt+G | Code actions; go to line |
| editor | right mouse button, Shift+F10 | Context menu |
| build | Alt+F9 / F9 / Ctrl+F9 | Check / build / run |
| build | F7 / Shift+F7 | Test under cursor / repeat tests |
| build | Ctrl+B / Shift+F5 | Breakpoint / debug |
| build | F8 / Shift+F8 | Next / previous error; Ctrl+F8 opens Problems |
| project tree | Ins / Ctrl+R / Del | New file / rename / delete |
