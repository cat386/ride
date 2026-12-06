#!/usr/bin/env python3
"""Справочник по исходникам: код → docs/sources.md.

    python docs/tools/sources.py           # пересоздать docs/sources.md
    python docs/tools/sources.py --check   # устарел ли файл (код выхода 1)

Нужен только Python 3. Справочник собирается из самого кода, поэтому его
можно пересоздавать после любой правки:

* описание файла — первый абзац комментария `//!` (у скриптов — строки
  документации, у CSS — первого комментария);
* типы и функции — объявления верхнего уровня с `pub` и `pub(crate)`
  (`fn`, `struct`, `enum`, `trait`, `type`; без методов и констант) и первая фраза комментария `///` над ними;
* у модулей `src/ide/*_glue` — команды, которые они обрабатывают (ветки
  `match` и сравнения `c == …`), с подписями из меню и `ui_commands.rs`.

Вручную здесь только описания каталогов (`DIRS`), файлов без `//!`
(`FILES`) и объявлений без `///` (`ITEMS`): если появится новый каталог,
файл или объявление без описания, скрипт остановится и скажет, что
дописать — в код или сюда. Файлы берутся из git (вместе с ещё не добавленными, но
без игнорируемых).
"""

import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
OUT = ROOT / "docs" / "sources.md"

# Каталоги, которые входят в справочник, и их роль.
DIRS = {
    "src": "Библиотека `ride`: модель проекта, редактор кода, LSP, Git и среда целиком. "
    "Подкаталог модуля держит его части и тесты (`tests.rs`).",
    "src/bin": "Вспомогательные программы, которые собираются вместе со средой.",
    "src/ide": "Среда: состояние `Ide`, обработчик событий программы, меню и строка состояния. "
    "Работа по командам меню разнесена по каталогам `*_glue` (их подмодули — блоки `impl Ide`).",
    "src/ide/build_glue": "Сборка, запуск, тесты и отладка через cargo: задания, пометки ошибок, окно «Проблемы», точки останова.",
    "src/ide/commands_glue": "Диспетчер команд меню и горячих клавиш: файлы, правка, поиск, сборка, дерево проекта.",
    "src/ide/git_glue": "Git в среде: меню Git, панель изменений, клонирование, фоновые задачи, рабочее дерево.",
    "src/ide/lifecycle_glue": "Жизненный цикл среды: запуск, простой (фоновые проверки), синхронизация окон и состояния команд.",
    "src/ide/lsp_glue": "Серверы LSP в среде: запуск, синхронизация документов, диагностика, дополнение, подсказки, переходы и правки.",
    "src/ide/project_glue": "Проект: создание, открытие, сохранение, недавние проекты.",
    "src/ide/windows_glue": "Окна среды: редакторы кода, расположение, стартовая страница, сообщения, изменения файлов на диске.",
    "tests": "Интеграционные тесты: интерфейс на `HeadlessBackend`, Git, LSP, снимки экрана для руководства.",
    "docs/tools": "Сборка документации: этот справочник.",
}

# Описания файлов, у которых нет комментария `//!` (описаны по коду).
FILES = {
    "src/ide/help.rs": "Текст справки среды (формат tvhc), встроенный в программу.",
    "src/ide/build_glue/imports.rs": "Общие `use` для модулей `build_glue`.",
    "src/ide/commands_glue/imports.rs": "Общие `use` для модулей `commands_glue`.",
    "src/ide/git_glue/imports.rs": "Общие `use` для модулей `git_glue`.",
    "src/ide/lifecycle_glue/imports.rs": "Общие `use` для модулей `lifecycle_glue`.",
    "src/ide/project_glue/imports.rs": "Общие `use` для модулей `project_glue`.",
    "src/ide/windows_glue/imports.rs": "Общие `use` для модулей `windows_glue`.",
    "src/ide/git_glue/clone.rs": "Клонирование: параметры, запуск в фоне, открытие склонированного проекта (каталог с Cargo.toml), выбор ветки.",
    "src/ide/git_glue/dispatch.rs": "Обработчик команд меню Git и панели Git (`git_command`).",
    "src/ide/git_glue/panel.rs": "Панель Git: блоки patch (просмотр и выбор), действия над выбранным файлом — открыть, добавить в индекс, убрать из индекса, вернуть.",
    "src/ide/git_glue/tasks.rs": "Фоновые задачи Git: каталог репозитория, запуск в потоке, опрос результата в простое, вывод ошибок.",
    "src/ide/git_glue/worktree.rs": "Рабочее дерево и Git: перед операцией — нет ли несохранённых правок, после — перечитать затронутые окна, закрыть окна удалённых файлов.",
    "src/ide/git_glue/clone_ui_tests.rs": "Тесты клонирования через интерфейс.",
    "src/ide/lsp_glue/actions.rs": "Быстрые исправления: запрос для места под курсором; применение правок `WorkspaceEdit` к файлам.",
    "src/ide/lsp_glue/completion.rs": "Дополнение: у сервера LSP или из словаря проекта; показ списка, дополнительные правки выбранного варианта (`use` …), догрузка `completionItem/resolve`.",
    "src/ide/lsp_glue/diagnostics.rs": "Диагностика: пометки и подчёркивания в редакторах (вместо пометок сборки), подсказка в строке состояния, список в окне сообщений, данные для окна «Ошибки и предупреждения».",
    "src/ide/lsp_glue/events.rs": "Обработка событий серверов (`LspEvent`), пришедших в простое.",
    "src/ide/lsp_glue/hints.rs": "Подсказки в тексте (inlay hints) от сервера Cargo.toml: запрос по файлам и показ в конце строк.",
    "src/ide/lsp_glue/hover.rs": "Всплывающие подсказки при наведении: ожидание в простое, запрос, диагностика и ответ сервера в одном окне.",
    "src/ide/lsp_glue/idle.rs": "LSP в простое (`lsp_idle`) и перезапуск серверов при переходе к другому пакету рабочего пространства.",
    "src/ide/lsp_glue/navigation.rs": "Переход к определению и назад, поиск ссылок, список мест в окне сообщений.",
    "src/ide/lsp_glue/server.rs": "Клиенты серверов: запуск для открытого проекта, остановка, перезапуск.",
    "src/ide/lsp_glue/sync.rs": "Документы на серверах: открыть, обновить, закрыть вслед за окнами кода.",
    "tests/git.rs": "Git с настоящим `git`: первая фиксация, разница, отправка и клонирование; панель Git в среде (добавить, отменить изменения) и версии файла для сравнения.",
    "src/ide/lsp_glue/target.rs": "Окно кода, к которому относится запрос (путь, курсор, сервер), и позиция в единицах сервера.",
}

# Типы и функции без комментария `///` (описаны по коду): файл → имя → описание.
ITEMS = {
    "src/debug.rs": {
        "DebuggerKind": "Вид отладчика: обёртка rust-lldb / rust-gdb, lldb или gdb.",
        "classify": "Вид отладчика по имени программы.",
    },
    "src/dialogs.rs": {
        "action_cancel": "Кнопки «действие» и «Отмена» внизу диалога.",
        "options_dialog": "Диалог «Параметры среды» со страницами.",
        "read_options": "Поля диалога «Параметры среды» — в настройки.",
        "recent_dialog": "Диалог «Недавние проекты» и его список.",
    },
    "src/fileio.rs": {
        "write_atomic": "Записать файл через временный в том же каталоге.",
    },
    "src/git.rs": {
        "Result": "Результат операции Git (ошибка — текстом).",
        "Change": "Изменённый файл: путь, состояние в индексе и рабочем дереве, конфликт.",
        "RepoState": "Состояние репозитория: обычное, слияние, rebase…",
        "Snapshot": "Снимок репозитория: корень, ветка, upstream, изменения.",
        "Git": "Вызов программы git в каталоге.",
        "background": "Выполнить задачу в фоновом потоке; результат — через канал.",
        "Branch": "Ветка: имя, удалённая ли, текущая ли.",
        "Commit": "Коммит: идентификатор и подпись для списка.",
        "Switch": "Как переключить ветку: локальная, отслеживать удалённую, создать новую.",
        "WorktreeUpdate": "Итог операции, менявшей рабочее дерево: новый снимок и изменённые файлы.",
    },
    "src/git_ui.rs": {
        "filter_matches": "Подходит ли изменение под фильтр панели.",
        "Panel": "Панель Git: окно, список изменений, снимок, фильтр.",
        "HunkPick": "Выбор в списке блоков patch: закрыть, посмотреть, применить.",
        "CloneRequest": "Что клонировать: адрес, каталог, ветка.",
        "clone_dialog": "Диалог «Клонировать репозиторий».",
    },
    "src/keyboard_layout.rs": {
        "KeyboardLayout": "Индикатор раскладки: подпись текущего языка ввода, опрос системы с паузой.",
    },
    "src/start_page.rs": {
        "StartPage": "Окно стартовой страницы: новый, открыть, клонировать, недавние проекты.",
    },
    "src/toolwins.rs": {
        "MessagesWindow": "Окно «Сообщения»: строки вывода и переход к месту.",
    },
    "src/ui_commands.rs": {
        "CommandSpec": "Команда: номер, подпись, клавиша и её запись.",
        "commands": "Все команды с подписями и клавишами.",
        "spec": "Описание команды по номеру.",
        "MenuCommands": "`Menu::command(id)` — пункт меню с подписью и клавишей из таблицы.",
        "help_keys": "Список клавиш для справки.",
        "status": "Пункт строки состояния для команды.",
    },
    "src/dialogs/pages.rs": {
        "PagedDialog": "Диалог со страницами (вкладками).",
    },
    "src/git/hunks.rs": {
        "Hunk": "Блок patch: заголовок и текст.",
    },
    "src/ide/lsp_glue/mod.rs": {
        "HoverKey": "Чем определяется всплывающая подсказка: поколение, окно, позиция, файл.",
    },
    "src/model/cargo.rs": {
        "cargo_package_name": "Имя пакета из Cargo.toml построчным разбором (терпит неполный TOML).",
    },
}

# Файлы, у которых описание из `//!` не сходится с кодом: путь → замечание.
NOTES = {
    "src/codeedit.rs": "«Своя здесь только отрисовка» — устарело: в модуле ещё список дополнения, "
    "автозакрытие скобок, форматирование, подчёркивание диагностик и подсказки в тексте.",
    "src/lsp.rs": "Список «Что поддержано» неполон: клиент умеет ещё всплывающие подсказки, подсказки в тексте, "
    "быстрые исправления, переименование, символы файла и проекта, сигнатуры.",
}

ITEM_RE = re.compile(r"^pub(?:\(crate\))? (?:unsafe )?(fn|struct|enum|trait|type) ([A-Za-z_][A-Za-z_0-9]*)")
# Ответы диалогов (`match` по результату окна сообщения) — не команды меню.
DIALOG_ANSWERS = {"cm::OK", "cm::CANCEL", "cm::YES", "cm::NO"}
CMD_RE = re.compile(r"\b(cm::[A-Z_0-9]+|CM_[A-Z_0-9]+)\b")


def files():
    out = subprocess.run(["git", "-C", str(ROOT), "ls-files", "--cached", "--others", "--exclude-standard", "--", "src", "tests", "docs/tools"],
                         capture_output=True, text=True, check=True).stdout
    keep = []
    for f in sorted(set(out.split())):
        p = ROOT / f
        if not p.exists():
            continue
        if f.startswith("tests/golden/"):
            continue
        if f.startswith(("src/", "tests/")) and not f.endswith(".rs"):
            continue
        keep.append(f)
    return keep


def read(f):
    return (ROOT / f).read_text(encoding="utf-8").replace("\r\n", "\n")


def sentences(text, n):
    """Первые `n` фраз текста (точка, за которой пробел и заглавная буква)."""
    parts = re.split(r"(?<=[.!?…])\s+(?=[A-ZА-ЯЁ«`*\[])", text.strip())
    return " ".join(parts[:n]).strip()


def module_doc(text):
    """Первый абзац комментария `//!`."""
    lines = []
    for line in text.split("\n"):
        s = line.strip()
        if s.startswith("#![") and not lines:
            continue
        if not s.startswith("//!"):
            if lines or s:
                break
            continue
        body = s[3:].strip()
        if not body:
            if lines:
                break
            continue
        if body.startswith(("* ", "- ", "|")) and lines:
            break
        lines.append(body)
    return " ".join(lines)


def script_doc(text, suffix):
    if suffix == ".py":
        m = re.search(r'"""(.*?)(?:\n\s*\n|""")', text, re.S)
        return " ".join(m.group(1).split()) if m else ""
    if suffix == ".css":
        m = re.match(r"\s*/\*(.*?)\*/", text, re.S)
        return " ".join(m.group(1).split()) if m else ""
    return ""


def items(text):
    """Типы и функции верхнего уровня с первой фразой `///`."""
    out = []
    doc = []
    for line in text.split("\n"):
        if line.startswith("#[cfg(test)]"):
            break
        if line.startswith("///"):
            doc.append(line[3:].strip())
            continue
        if line.startswith("#["):
            continue
        m = ITEM_RE.match(line)
        if m:
            first = ""
            para = []
            for d in doc:
                if not d:
                    break
                para.append(d)
            first = sentences(" ".join(para), 1)
            out.append((m.group(1), m.group(2), first))
        doc = []
    return out


def command_titles():
    """Подпись каждой команды: из `ui_commands.rs` и пунктов меню."""
    titles = {}
    for f in ["src/ui_commands.rs"] + [f for f in files() if f.startswith("src/ide/")]:
        text = read(f)
        for m in re.finditer(r'add\(\s*(cm::[A-Z_0-9]+|CM_[A-Z_0-9]+),\s*"([^"]+)"', text):
            titles.setdefault(m.group(1), m.group(2))
        for m in re.finditer(r'\.item(?:_key)?\(\s*"([^"]+)",\s*(cm::[A-Z_0-9]+|CM_[A-Z_0-9]+)', text):
            titles.setdefault(m.group(2), m.group(1))
    return {k: v.replace("~", "").rstrip(".").rstrip("…") for k, v in titles.items()}


def handled_commands(text):
    """Команды из веток `match` (`CM_X | CM_Y =>`) и сравнений `c == CM_X`."""
    found = []
    for line in text.split("\n"):
        s = line.strip()
        if s.startswith("//"):
            continue
        arm = re.match(r"^((?:cm::[A-Z_0-9]+|CM_[A-Z_0-9]+)(?:\s*\|\s*(?:cm::[A-Z_0-9]+|CM_[A-Z_0-9]+))*)\s*(?:if .*)?=>", s)
        names = CMD_RE.findall(arm.group(1)) if arm else []
        names += re.findall(r"\bc\s*==\s*(cm::[A-Z_0-9]+|CM_[A-Z_0-9]+)", s)
        for n in names:
            if n not in DIALOG_ANSWERS and n not in found:
                found.append(n)
    return found


def plain(text):
    """Ссылки rustdoc `[`Имя`]` без адреса → просто `Имя`."""
    return re.sub(r"\[(`[^`]+`)\](?!\()", r"\1", text)


def link(f):
    return f"[`{f.rsplit('/', 1)[-1]}`](../{f})"


def describe(f, text, missing):
    if f in FILES:
        missing.append(f)
        return FILES[f]
    suffix = pathlib.Path(f).suffix
    doc = module_doc(text) if suffix == ".rs" else script_doc(text, suffix)
    if doc:
        return sentences(doc, 2)
    name = f.rsplit("/", 1)[-1]
    if suffix == ".rs" and (name == "tests.rs" or name.endswith("_tests.rs")):
        owner = f.rsplit("/", 1)[0]
        what = name[: -len("tests.rs")].rstrip("_").replace("_", " ")
        return f"Тесты модуля `{owner.split('/', 1)[1]}`" + (f" ({what})" if what else "") + "."
    raise SystemExit(f"{f}: нет описания — добавьте комментарий `//!` в файл или строку в FILES ({__file__})")


def check_manual(all_files):
    """Ручные описания не должны пережить свой повод."""
    for f in FILES:
        if f not in all_files:
            raise SystemExit(f"FILES: {f} — такого файла больше нет, уберите строку ({__file__})")
        if pathlib.Path(f).suffix == ".rs" and module_doc(read(f)):
            raise SystemExit(f"FILES: у {f} появился `//!` — уберите строку ({__file__})")
    for f, names in ITEMS.items():
        documented = {n: d for _, n, d in items(read(f))} if f in all_files else {}
        for n in names:
            if n not in documented:
                raise SystemExit(f"ITEMS: {f}: `{n}` больше нет — уберите строку ({__file__})")
            if documented[n]:
                raise SystemExit(f"ITEMS: {f}: у `{n}` появился `///` — уберите строку ({__file__})")
    for f in NOTES:
        if f not in all_files:
            raise SystemExit(f"NOTES: {f} — такого файла больше нет ({__file__})")


def build():
    all_files = files()
    check_manual(all_files)
    titles = command_titles()
    by_dir = {}
    for f in all_files:
        by_dir.setdefault(f.rsplit("/", 1)[0], []).append(f)
    # Каталог модуля (src/model/) описан файлом модуля (src/model.rs).
    for d in by_dir:
        if d not in DIRS and not (ROOT / (d + ".rs")).exists() and not (ROOT / d / "mod.rs").exists():
            raise SystemExit(f"{d}: нет описания каталога — добавьте его в DIRS ({__file__})")
    order = sorted(by_dir, key=lambda d: (["src", "tests", "docs"].index(d.split("/")[0]), d.split("/")))

    missing = []
    undocumented = []
    out = [
        "# Справочник по исходникам",
        "",
        "Что лежит в каждом файле: назначение, главные типы и функции, а у модулей",
        "`src/ide/*_glue` — команды, которые они обрабатывают. Общая схема модулей —",
        "в таблице [«Устройство» в README](../README.md#устройство); здесь — подробности.",
        "",
        "Файл создаётся из кода: `python docs/tools/sources.py` (после правок —",
        "пересоздать, `--check` — проверить, не устарел ли). Описания берутся из",
        "комментариев `//!` (файл) и `///` (тип или функция); перечислены объявления",
        "верхнего уровня с `pub` и `pub(crate)` (типы и функции, без методов и констант).",
        "",
    ]
    stats = {"files": 0}
    for d in order:
        out.append(f"## `{d}/`")
        out.append("")
        if d in DIRS:
            out.append(DIRS[d])
        else:
            parent = d + ".rs" if (ROOT / (d + ".rs")).exists() else d + "/mod.rs"
            out.append(f"Части модуля {link(parent)}.")
        out.append("")
        short = d in ("src/bin", "tests", "docs/tools")
        for f in by_dir[d]:
            stats["files"] += 1
            text = read(f)
            desc = describe(f, text, missing)
            out.append(f"- **{link(f)}** — {plain(desc)}")
            if short or f.endswith("tests.rs") or not f.endswith(".rs"):
                continue
            if re.match(r"src/ide/[a-z_]+_glue(/|\.rs$)", f):
                cmds = handled_commands(text)
                if cmds:
                    shown = [f"`{c}`" + (f" ({titles[c]})" if c in titles else "") for c in cmds]
                    out.append(f"  Команды: {', '.join(shown)}.")
            for kind, name, first in items(text):
                if not first:
                    first = ITEMS.get(f, {}).get(name)
                    if not first:
                        raise SystemExit(f"{f}: `{name}` без описания — добавьте `///` в код или строку в ITEMS ({__file__})")
                    undocumented.append(f"{link(f)}: `{name}`")
                out.append(f"  - `{name}` — {plain(first)}")
        out.append("")
    out += ["## Без описаний в коде", ""]
    out.append("Файлы без комментария `//!` — описаны выше по коду (строки `FILES` в `docs/tools/sources.py`):")
    out.append("")
    out += [f"- {link(f)}" for f in missing] or ["- нет"]
    out.append("")
    if NOTES:
        out.append("Описание в коде расходится с кодом:")
        out.append("")
        out += [f"- {link(f)} — {n}" for f, n in NOTES.items()]
        out.append("")
    out.append("Типы и функции без комментария `///` — описаны выше по коду (`ITEMS` в `docs/tools/sources.py`):")
    out.append("")
    out += [f"- {u}" for u in undocumented] or ["- нет"]
    out.append("")
    return "\n".join(out), stats


def main():
    text, stats = build()
    if "--check" in sys.argv:
        old = OUT.read_text(encoding="utf-8").replace("\r\n", "\n") if OUT.exists() else ""
        if old != text:
            sys.exit(f"{OUT.relative_to(ROOT)} устарел: python docs/tools/sources.py")
        print(f"{OUT.relative_to(ROOT)} актуален ({stats['files']} файлов)")
        return
    OUT.write_text(text, encoding="utf-8", newline="\n")
    print(f"{OUT.relative_to(ROOT)}: {stats['files']} файлов")


if __name__ == "__main__":
    main()
