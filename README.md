# RIDE

[Русская версия](README.ru.md).

A Rust IDE for the terminal, built on
[tvision-rs](https://github.com/cat386/tvision-rs). It provides syntax
highlighting, LSP servers (rust-analyzer and crates-lsp), Cargo build/run/test
and debugging workflows, Git, and project-wide search and replace in a
text-mode interface inspired by Turbo Pascal.

## Build and run

You need Rust and Cargo. After the crates.io release, install RIDE with:

```sh
cargo install --locked ride-ide --bin ride
```

The package is named `ride-ide` and the executable is `ride`. Cargo fetches
`cat386-tvision` from crates.io; the library is imported as `tvision`.

From the repository directory:

```sh
cargo build --locked --release --bin ride
cargo run --locked --release --bin ride
cargo run --locked --release --bin ride -- path/to/project
cargo run --locked --release --bin ride -- path/to/Cargo.toml
```

Specify `--bin ride`: the repository also contains the helper binary
`ride-fake-lsp`, a sample LSP server used by tests.

RIDE runs on Linux, macOS, and Windows 10+ (the same platforms as tvision-rs).
`cargo` must be available on `PATH`, or its path must be set in File →
Environment Options.

## Projects

A RIDE project is a directory containing `Cargo.toml`. The IDE state—open
files, build options, and breakpoints—is stored in `.ride/project.yaml`
inside the project directory. This file is created when the directory is
first opened. A `.ride/.gitignore` file is added alongside it, keeping IDE
state out of Git without modifying source files.

```yaml
format: ride-project
version: 1
name: my_app
open_files: [src/main.rs]
build:
  profile: release
breakpoints: [src/main.rs:12]
```

**Workspaces.** Members listed under `[workspace] members` (including
patterns such as `crates/*`, without `exclude`) appear as separate nodes in
the project tree, named after their Cargo packages. Each node shows its
`src`, `tests`, `examples`, `benches`, `build.rs` (when present), and its
own `Cargo.toml`. If the workspace root is not itself a package, RIDE opens
the first member's `main.rs` or `lib.rs`. Build (F9) applies to the whole
workspace; Run (Ctrl+F9) uses `cargo run -p` for the member containing the
file in the topmost editor window, if that member has an executable target.

## Getting started

1. Choose **Файл → Новый проект** (File → New Project), then enter a name
   (used as the Cargo package name) and a parent directory. RIDE creates a
   dependency-free `Cargo.toml` and `src/main.rs` containing “Hello, world!”
   and opens `main.rs` in the editor.
2. Press **Ctrl+F9** to build and run. The terminal is handed to the program;
   when it exits, press Enter to return to RIDE.
3. To open existing source, choose **Файл → Открыть проект** (File → Open
   Project) and select `Cargo.toml`, run `ride DIRECTORY`, or choose
   **Файл → Клонировать репозиторий** (File → Clone Repository).

Without a project, the start page offers project creation, opening, cloning,
and recent projects. The project tree is on the right, editors are on the
left, and build output is shown at the bottom.

**User guide:** [`docs/guide.md`](docs/guide.md) covers startup, walkthroughs,
the editor, LSP, Git, and settings. Menu labels are shown in Russian as they
appear in the current UI.

## Features

**Compact layout.** Enabled at widths of 80 columns or less, or when the
desktop area is 22 rows high or less (80×24 including the menu and status
line). The editor, project tree, and result windows take turns using the
full desktop. **Окно → Сообщения** (Window → Messages) opens the message log
at full height. F6 and Shift+F6 switch windows. When the terminal is larger,
the side project tree and bottom message panel are available again.

**Keyboard-accessible panels.** Ctrl+Alt+1 opens the project tree,
Ctrl+Alt+2 messages, Ctrl+Alt+3 errors and warnings, Ctrl+Alt+4 search
results, Ctrl+Alt+5 tests, and Ctrl+Alt+6 debugging. Ctrl+Alt+0 returns to
the last active editor, preserving its cursor and scroll position. Search
and test results also preserve selection and scroll position when switching
between windows.

**Code editor.** Rust, TOML, YAML, and JSON syntax highlighting; current-line
and current-column highlighting (configurable); line numbers; build error
markers (● / ▲); Alt+G to go to a line; Ctrl+P to find a file by name;
search, replace, and project-wide search; undo; and WordStar keys.
`.rs` files can be formatted with **rustfmt on save** (F2, Save All, and
before a build), using `rustfmt.toml` and the edition from `Cargo.toml`.
If formatting fails because of a syntax error, the file is saved as-is and
the error location is shown in Messages.

**Automatic bracket and quote pairing.** Typing `(`, `[`, `{`, or `"` inserts
a matching pair in supported contexts (`r"…"` and `b"…"` are supported;
pairing is skipped before a word and inside strings and comments). The
closing character skips over its automatically inserted counterpart;
Backspace in an empty pair removes both characters; Enter inside `{}` splits
the pair across lines; and selected text is wrapped. The cursor remains
inside the pair. Single quotes are not auto-closed. Disable the feature with
“Закрывать скобки и кавычки” in Environment Options. Ctrl+V, Shift+Insert,
and **Правка → Вставить** (Edit → Paste) insert text without automatic
pairing or completion. Terminal paste may arrive as individual keystrokes;
use the IDE's Paste command for literal insertion.

**External file changes.** If an open file changes outside the editor (for
example, through `cargo fmt`, Git in a console, or another editor), RIDE
automatically reloads it if there are no unsaved edits; Ctrl+Z restores the
previous text. If there are unsaved edits, RIDE asks whether to reload.
Deleted files remain open, and F2 saves them again.

**rust-analyzer (LSP).** Starts with the project when LSP is enabled and the
server is installed:

- **Completion:** Ctrl+Space or automatically after `.` and `::`. The list
  filters as you type; Enter or Tab accepts an item and expands snippets;
  Esc closes the list.
- **Typing suggestions:** In `.rs` files, a list appears after two
  identifier characters (but not in strings or comments). It includes
  imported crates, modules, and project items, as well as items from other
  crates that are not yet imported. Selecting an item may add a `use`
  statement through `completionItem/resolve`. Incomplete results are
  requested again as you type. In an automatically opened list, Enter
  inserts a newline until an item is selected with the arrow keys; Tab
  accepts the selection. Without a server, project words from `src/words.rs`
  are used instead. Configure this with “Подсказки при наборе” in
  Environment Options.
- **Hover:** Pause the mouse over a variable, function, or type. After
  400 ms, the server is queried and its response appears in a frame inside
  the editor. The available signature, type, or documentation depends on
  the server. The popup is hidden over whitespace, blank lines, beyond the
  end of a line, or outside the editor; typing, clicking, and scrolling also
  dismiss it. It does not take focus. Empty or stale responses are ignored.
  The server must support Hover, and the terminal must report mouse motion.
- **Go to Definition:** F12; Alt+Left returns.
- **Find References:** Shift+F12; results appear in Messages, where Enter
  navigates to a location.
- **Symbols:** Ctrl+F12 searches the current file; Ctrl+N searches the
  project. Type to filter, Enter to navigate, and Alt+Left to return.
- **Rename:** Ctrl+F6 opens a dialog and applies the LSP edits across files.
  Changed files open in the editor and can be saved as usual.
- **Signature help:** After `(` or `,`, the call signature appears in the
  status line, with the current parameter marked by `‹›`.
- **Code actions:** Alt+Enter (or Ctrl+.) lists server actions for the
  cursor location, such as adding an import or filling in a `match`.
  Choosing an action applies the edit in the editor and opens affected files.
- **Live diagnostics:** After about 0.3 seconds without typing, errors and
  warnings appear as ● / ▲ markers and highlighted ranges. The diagnostic
  at the cursor appears in the status line; **Код → Серверы LSP →
  Диагностика** opens the full list. Indexing progress appears in the
  Messages window title. Use **Код → Серверы LSP → Перезапустить серверы**
  to restart the servers.

Install rust-analyzer with `rustup component add rust-analyzer`; use
Environment Options to set a different command or path, or disable the
server. Paths and arguments containing spaces must be quoted, for example:
`"C:\Program Files\Rust\rust-analyzer.exe" --log-file "C:\My Logs\ra.log"`.
If the server stops reading messages and its outgoing queue fills, RIDE
reports the error and stops the server. Restart it from the LSP Servers menu.

**Cargo.toml LSP (crates-lsp).** A separate
[crates-lsp](https://github.com/MathiasPius/crates-lsp) server handles
`.toml` files. In `Cargo.toml`, it completes dependency versions and
features (Ctrl+Space, automatically after `serde = "` and after `.`), shows
a gray inline version hint (`✓` means current; `❌ 1.0.210` means a newer
version exists), and marks outdated or nonexistent versions with ● / ▲
diagnostics. Install it with `cargo install --locked crates-lsp`. Configure
its command or full path in Environment Options → Servers → TOML Server;
leave the field empty to disable it. The servers are independent: if
crates-lsp is missing or stops, rust-analyzer continues working. crates-lsp
retrieves versions from crates.io, so it needs network access.

The LSP client is implemented in `src/lsp.rs` without external dependencies.
It uses JSON-RPC over stdin/stdout, supports UTF-32 positions (or UTF-16 if
required by the server), and encodes paths with Unicode characters and
spaces as URIs.

**Build and test.** Alt+F9 runs check (or clippy); F9 builds; Ctrl+F9 runs;
the Build menu also provides tests, clean, and stop. F7 runs the test under
the cursor (`#[test]` with `--exact`; outside a test it runs the module;
files in `tests/`, `src/bin/`, and `examples/` use their own Cargo target).
Shift+F7 repeats the previous test run; **Сборка → Запустить тесты** runs
all tests. A panic location is reported as an error; F8 jumps to it. The
Tests window groups standard `cargo test` results by package and target.
Enter or double-click opens a failure location when available. **Повторить
упавшие** reruns each failed test by its exact name, package, target, and
original run options. Doctest results and locations are shown; rerun the
whole doctest suite with `cargo test --doc`.

**Debugging.** Shift+F5 builds the selected Cargo target and launches it
with `lldb-dap`. Ctrl+B toggles a breakpoint on the current line (♦ in the
gutter). Breakpoints are stored in the project and updated during an open
debugging session. In the Debug window, Tab and Shift+Tab switch between the
call stack and locals for the selected frame; each list has its own scroll
position. Enter or double-click on a frame opens its source. The ▶ marker
shows the execution line even when another frame is selected; it disappears
when execution resumes. Alt+F11 steps over, F11 steps into, Shift+F11 steps
out, Ctrl+F11 continues, and Ctrl+F7 ends the session. Hints appear in the
status line; Pause is available from the Debug menu. Program output goes to
Messages. The adapter is searched for on `PATH` by default; Environment
Options can specify `lldb-dap` or select the legacy terminal `lldb`/`gdb`
debugger.

**Build options.** The Build menu lets you choose Debug, Release, or a
custom profile; features; `--target`; a workspace package and Cargo target
(for example, `bin:server`, `test:smoke`, or `lib`); clippy; Cargo
arguments; and program arguments. These settings are stored in the project
under `build` and used by build commands. Packages and targets come from
`cargo metadata` and refresh in the background when the manifest is saved
or changed externally. An empty target leaves Cargo's normal target
selection in effect for builds and all tests. Debugging uses the executable
path reported by Cargo. Clean uses the profile, target platform, and package;
features and extra arguments are not passed to `cargo clean`. Cargo runs in
the background and writes to Messages. Enter on an error line or F8 /
Shift+F8 navigates to the error location. **Ошибки и предупреждения**
(Ctrl+F8, Build menu) combines build and LSP diagnostics, with errors first,
filters, and counts in the title.

**Files and dependencies.** In the project tree, Ins creates a file, Ctrl+R
renames one, and Del deletes one after confirmation. For `.rs` files, the
parent module's `mod name;` declaration is updated automatically.
**Проект → Зависимости** shows dependencies from `Cargo.toml` and runs
`cargo add`, `cargo remove`, and `cargo update` in the background.
**Код → Найти в файлах / Заменить в файлах** searches by file mask, case,
and whole words; replacements are previewed in Messages before confirmation.
The “Запуск в окне сообщений” build option is for console programs whose
output and panics should appear in Messages.

Search results are grouped by file; test results are grouped by package and
target. Headers show match or test counts and failures. Space collapses or
expands a group; Left collapses and Right expands. In Tests, Tab focuses the
“Только упавшие” filter and Space toggles it. Selection and scroll position
are preserved when returning from a source file.

**Quick search.** Ctrl+P searches files, Ctrl+F12 searches file symbols,
Ctrl+N searches project symbols, and Ctrl+F10 searches commands. Tab and
Shift+Tab switch modes in the same window, preserving each mode's query.
File results show paths relative to the project root to distinguish
duplicate names. Symbols are supplied by LSP; Enter opens the selected file
or symbol, or runs the selected command.

**Path completion.** Path fields (new project, clone destination,
Environment Options, and Git path) suggest matching files and directories
as you type; Right accepts a suggestion.

**Notifications.** Build, test, run, and Git results, as well as files
reloaded from disk, appear in a corner notification that does not take focus.

**Other features.** Project tree, recent projects, context help (F1),
per-window status-line hints, gruvbox, classic, and monochrome themes, and
save prompts when closing files or exiting.

## Architecture

| Module | Responsibility |
|--------|----------------|
| `model` | `project` (Cargo directory and `.ride/project.yaml`), `build_options`, `cargo` (metadata from `Cargo.toml`) |
| `names` | Rust identifiers (`is_ident`, `is_crate_name`) |
| `toolwins` | Project tree, Messages, diagnostics window, Cargo output parsing |
| `codeedit` | Code editor: `editor`, `completion`, `view` (drawing and keys), `gutter`, `window` |
| `highlight`, `hover` | Syntax highlighting and LSP popups (`hover/markdown` renders markup) |
| `runner` | Background Cargo process |
| `lsp` | Language Server Protocol client (rust-analyzer, crates-lsp): `uri`, `types`, `parse`, `client` |
| `words` | Project word list for completion without an LSP server |
| `ide` | `Ide`, `AppHandler`; `state`, `handler`, `paths`, `menu`; glue modules for commands, Git, LSP, projects, builds, windows, and lifecycle |
| `dap`, `debug` | Built-in debugging through lldb-dap and terminal debugger support |
| `git` | Git process integration, merge/rebase, patch hunks (`git/hunks`) |
| `dialogs` | Dialogs and IDE settings (`ride.json`) |
| `yaml`, `toml`, `json` | Project file, `Cargo.toml`, settings, and LSP protocol; no external dependencies |
| `fileio` | Atomic file writes and directory traversal (`FileWalk`) |

For file-by-file descriptions of modules, types, functions, and glue-module
commands, see the [source reference](docs/sources.md), compiled from code
comments.

IDE settings are stored in `%APPDATA%\ride.json` on Windows, or
`$XDG_CONFIG_HOME/ride.json` / `~/.config/ride.json` on Unix. `RIDE_CONFIG`
overrides the settings file path.

## Tests

```
cargo test --locked                                  # includes UI tests on HeadlessBackend
cargo test --locked --test screenshots -- --ignored  # screenshots for docs/screens
```

UI tests (`tests/ui.rs`) exercise complete workflows: project creation,
project tree, editor, project-wide search and replace, a real `cargo check`
with an error, F8 navigation and gutter markers, tests under the cursor,
breakpoints, and dependencies.

`tests/lsp.rs` tests LSP with the sample `ride-fake-lsp` server (using the
same protocol as rust-analyzer): live diagnostics, completion, F12 /
Alt+Left / Shift+F12, restart and missing-server errors, and the separate
Cargo.toml server.

## Limitations

- Built-in debugging shows first-level locals for the selected frame.
  Keyboard input to the debugged program is available when using the
  terminal debugger.
- Running in Messages is intended for console programs that do not read
  keyboard input. Run full-screen programs in a terminal with Ctrl+F9.

## Git in RIDE

The **Проект → Git** submenu uses the system `git` executable. If Git is not
on `PATH`, choose **Проект → Git → Путь к Git**, enter the full executable
path, and let RIDE verify and remember it. The same menu can set the author
name and email for the current repository or globally. HTTPS uses configured
Git credential helpers; SSH uses your SSH configuration and agent.

1. Open a project and choose **Проект → Git → Создать репозиторий**, or
   choose **Файл → Клонировать репозиторий**. Enter a repository URL and
   choose a parent directory manually or with **…**. RIDE creates a folder
   named after the repository. Leave Branch empty for the default branch,
   or enter a branch name. **Клонировать** starts cloning immediately;
   **Список веток…** separately requests the server's branch list. The
   branch-list request times out after 20 seconds without Git output;
   cloning times out after 60 seconds. If the repository root contains
   `Cargo.toml`, RIDE opens it as a project; otherwise it opens the Git
   window.
2. Choose **Проект → Git → Изменения**. The title shows the branch,
   tracking branch, and file counts. The two status columns show the index
   and working tree: `??` is an untracked file, `A.` a staged new file,
   `.M` a working-tree modification, and `MM` changes in both.
3. **Изменения** compares the file's index and working-copy versions;
   **Изменения индекса** compares HEAD and the index. F8 / Shift+F8 moves
   through changes. Binary and large files use ordinary `git diff`.
   **+ В индекс** and **− Из индекса** stage or unstage the entire selected
   file. **Коммит** records the index contents. Save source files before
   staging them. **Обновить** refreshes status after saving or running Git
   commands externally. **Вернуть** discards changes to the selected
   working-tree file (restoring the index version) after confirmation; an
   open editor is reloaded.
4. **Добавить origin** configures a remote repository. **Получить ссылки
   (fetch)** fetches origin refs; **Отправить ветку (push)** pushes the
   current branch to origin and sets its upstream. Commands run in the
   background; progress and errors appear in Messages.
5. **Выбрать ветку** lists local and known remote branches; the current
   branch is marked with an asterisk. Selecting a remote branch creates a
   tracking local branch. **Новая ветка** creates a branch at the current
   HEAD and switches to it.
6. **Обновить ветку (pull)** uses `--ff-only` and advances HEAD only when
   possible. If the branches have diverged, Git preserves local commits and
   reports an error. After a successful branch switch or pull, RIDE reloads
   open files affected by the operation. Save unsaved documents first.
7. **История коммитов** shows up to 100 commits on the current branch.
   Select an entry to view its message, author, and diff.

The Git window reflects saved files on disk. Use **Блоки +** and
**Блоки -** to stage or unstage selected diff hunks. **Слить** and **Rebase**
integrate changes from upstream. If conflicts occur, use the Conflicts
filter and **Открыть** to navigate to conflict markers, then choose
**Продолжить** or **Отменить**.
