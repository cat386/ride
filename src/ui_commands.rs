//! Общие подписи и сочетания клавиш меню, контекста и справки.
use crate::cmds::*;
use tvision::*;

/// Команда с подписью и клавишей — одна запись для меню, строки
/// состояния, контекстного меню и справки «Клавиши».
pub struct CommandSpec {
    /// Номер команды (`cm::*` или `CM_*`).
    pub id: u16,
    /// Подпись в меню; `~x~` — горячая буква.
    pub title: &'static str,
    /// Сочетание клавиш.
    pub key: KeyEvent,
    /// Запись сочетания для меню и справки («Ctrl+O»).
    pub shortcut: &'static str,
    /// Где действует клавиша, если у неё в разных окнах разный смысл.
    pub context: &'static str,
}

pub(crate) const fn panel_key(digit: char) -> KeyEvent {
    KeyEvent::new(Key::Char(digit), Mods { ctrl: true, alt: true, shift: false })
}

/// Все команды, у которых есть клавиша, — в порядке справки «Клавиши».
pub fn commands() -> Vec<CommandSpec> {
    let ctrl = |c| kb::ctrl(c);
    let mut result = Vec::new();
    let mut add = |id, title, key, shortcut, context| result.push(CommandSpec { id, title, key, shortcut, context });
    add(cm::OPEN, "Открыть фа~й~л...", ctrl('O'), "Ctrl+O", "");
    add(cm::SAVE, "~С~охранить", kb::F2, "F2", "");
    add(cm::SAVE_ALL, "Сохранить ~в~сё", kb::shift_f(2), "Shift+F2", "");
    add(cm::UNDO, "~О~тменить", ctrl('Z'), "Ctrl+Z", "");
    add(cm::REDO, "~П~овторить", KeyEvent::new(Key::Char('z'), Mods { ctrl: true, shift: true, alt: false }), "Ctrl+Shift+Z", "");
    add(cm::CUT, "~В~ырезать", ctrl('X'), "Ctrl+X", "");
    add(cm::COPY, "~К~опировать", ctrl('C'), "Ctrl+C", "");
    add(cm::PASTE, "Вст~а~вить", ctrl('V'), "Ctrl+V", "");
    add(cm::CLEAR, "~У~далить выделенное", kb::key(Key::Del), "Del", "");
    add(cm::SELECT_ALL, "Выделить вс~ё~", ctrl('A'), "Ctrl+A", "");
    add(cm::FIND, "~Н~айти...", kb::f(3), "F3", "");
    add(cm::REPLACE, "~З~аменить...", ctrl('H'), "Ctrl+H", "");
    add(cm::SEARCH_AGAIN, "Найти ~с~ледующее", ctrl('L'), "Ctrl+L", "");
    add(cm::CLOSE, "~З~акрыть окно", kb::ALT_F3, "Alt+F3", "");
    add(CM_GOTO_DEF, "К ~о~пределению", kb::f(12), "F12", "");
    add(CM_FIND_REFS, "Найти сс~ы~лки", kb::shift_f(12), "Shift+F12", "");
    add(CM_COMPLETE, "~Д~ополнить", KeyEvent::new(Key::Char(' '), Mods::CTRL), "Ctrl+Space", "");
    add(CM_NAV_BACK, "Н~а~зад", KeyEvent::new(Key::Left, Mods::ALT), "Alt+←", "");
    add(CM_GOTO_FILE, "Перейти ~к~ файлу...", ctrl('P'), "Ctrl+P", "");
    add(CM_SYMBOL_FILE, "Си~м~вол в файле...", kb::ctrl_f(12), "Ctrl+F12", "");
    add(CM_SYMBOL_PROJECT, "Символ в п~р~оекте...", ctrl('N'), "Ctrl+N", "");
    add(CM_RENAME, "Переимено~в~ать...", kb::ctrl_f(6), "Ctrl+F6", "");
    add(CM_CODE_ACTIONS, "~Б~ыстрые исправления", KeyEvent::new(Key::Enter, Mods::ALT), "Alt+Enter", "");
    add(CM_GOTO, "~П~ерейти к строке...", kb::alt('G'), "Alt+G", "");
    add(CM_CHECK, "~П~роверить код", kb::alt_f(9), "Alt+F9", "");
    add(CM_BUILD, "~С~обрать", kb::f(9), "F9", "");
    add(CM_RUN, "~З~апустить приложение", kb::ctrl_f(9), "Ctrl+F9", "");
    add(CM_DEBUG, "Начать ~о~тладку", kb::shift_f(5), "Shift+F5", "");
    add(CM_DEBUG_CONTINUE, "~П~родолжить", kb::ctrl_f(11), "Ctrl+F11", "");
    add(CM_DEBUG_NEXT, "Шаг ~ч~ерез", kb::alt_f(11), "Alt+F11", "");
    add(CM_DEBUG_STEP_IN, "Шаг ~в~нутрь", kb::f(11), "F11", "");
    add(CM_DEBUG_STEP_OUT, "Шаг ~н~аружу", kb::shift_f(11), "Shift+F11", "");
    add(CM_DEBUG_STOP, "Завершить ~с~ессию", kb::ctrl_f(7), "Ctrl+F7", "");
    add(CM_BREAKPOINT, "Точка ост~а~нова", ctrl('B'), "Ctrl+B", "");
    add(CM_TEST_HERE, "Тест под ~к~урсором", kb::f(7), "F7", "");
    add(CM_TEST_AGAIN, "Повторить т~е~сты", kb::shift_f(7), "Shift+F7", "");
    add(CM_NEXT_ERR, "Следующая о~ш~ибка", kb::f(8), "F8", "");
    add(CM_PREV_ERR, "Предыдущая ош~и~бка", kb::shift_f(8), "Shift+F8", "");
    add(CM_SHOW_PROBLEMS, "О~ш~ибки и предупреждения", kb::ctrl_f(8), "Ctrl+F8", "");
    add(CM_FOCUS_EDITOR, "К редак~т~ору", panel_key('0'), "Ctrl+Alt+0", "");
    add(CM_SHOW_PROJECT, "Де~р~ево проекта", panel_key('1'), "Ctrl+Alt+1", "");
    add(CM_SHOW_MESSAGES, "~С~ообщения", panel_key('2'), "Ctrl+Alt+2", "");
    add(CM_SHOW_SEARCH_RESULTS, "Результаты по~и~ска", panel_key('4'), "Ctrl+Alt+4", "");
    add(CM_TEST_RESULTS, "Ок~н~о «Тесты»", panel_key('5'), "Ctrl+Alt+5", "");
    add(CM_DEBUG_WINDOW, "Окно от~л~адки", panel_key('6'), "Ctrl+Alt+6", "");
    add(CM_GOTO_OPEN_WINDOW, "~О~ткрытые окна...", kb::alt('w'), "Alt+W", "");
    add(cm::COMMAND_PALETTE, "~П~алитра команд...", kb::ctrl_f(10), "Ctrl+F10", "");
    result
}

/// Описание команды по номеру; команда обязана быть в [`commands`].
pub fn spec(id: u16) -> CommandSpec {
    commands().into_iter().find(|c| c.id == id).expect("команда объявлена в ui_commands")
}

/// Пункт меню по номеру команды: подпись и клавиша — из [`commands`].
pub trait MenuCommands {
    /// Добавить в меню пункт команды `id`.
    fn command(self, id: u16) -> Self;
}

impl MenuCommands for Menu {
    fn command(self, id: u16) -> Self {
        let c = spec(id);
        self.item_key(c.title, id, c.key, c.shortcut)
    }
}

/// Список клавиш для темы справки «Клавиши» (`{{COMMAND_KEYS}}` в help.txt).
pub fn help_keys() -> String {
    commands()
        .iter()
        .map(|c| {
            format!(
                "  {:<13} {}{}\n",
                c.shortcut,
                c.title.replace('~', ""),
                if c.context.is_empty() { String::new() } else { format!(" ({})", c.context) }
            )
        })
        .collect()
}

/// Пункт строки состояния для команды: «~клавиша~ подпись».
pub fn status(id: u16) -> StatusItem {
    let command = spec(id);
    StatusItem::new(&format!("~{}~ {}", command.shortcut, command.title.replace('~', "")), command.key, id)
}
