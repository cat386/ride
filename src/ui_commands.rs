//! Общие подписи и сочетания клавиш меню, контекста и справки.
use crate::i18n::tr;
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
    add(cm::OPEN, tr("Открыть фа~й~л...", "~O~pen file..."), ctrl('O'), "Ctrl+O", "");
    add(cm::SAVE, tr("~С~охранить", "~S~ave"), kb::F2, "F2", "");
    add(cm::SAVE_ALL, tr("Сохранить ~в~сё", "Sa~v~e all"), kb::shift_f(2), "Shift+F2", "");
    add(cm::UNDO, tr("~О~тменить", "~U~ndo"), ctrl('Z'), "Ctrl+Z", "");
    add(cm::REDO, tr("~П~овторить", "~R~edo"), KeyEvent::new(Key::Char('z'), Mods { ctrl: true, shift: true, alt: false }), "Ctrl+Shift+Z", "");
    add(cm::CUT, tr("~В~ырезать", "Cu~t~"), ctrl('X'), "Ctrl+X", "");
    add(cm::COPY, tr("~К~опировать", "~C~opy"), ctrl('C'), "Ctrl+C", "");
    add(cm::PASTE, tr("Вст~а~вить", "~P~aste"), ctrl('V'), "Ctrl+V", "");
    add(cm::CLEAR, tr("~У~далить выделенное", "~D~elete selection"), kb::key(Key::Del), "Del", "");
    add(cm::SELECT_ALL, tr("Выделить вс~ё~", "Select a~l~l"), ctrl('A'), "Ctrl+A", "");
    add(cm::FIND, tr("~Н~айти...", "~F~ind..."), kb::f(3), "F3", "");
    add(cm::REPLACE, tr("~З~аменить...", "~R~eplace..."), ctrl('H'), "Ctrl+H", "");
    add(cm::SEARCH_AGAIN, tr("Найти ~с~ледующее", "Find ~n~ext"), ctrl('L'), "Ctrl+L", "");
    add(cm::CLOSE, tr("~З~акрыть окно", "C~l~ose window"), kb::ALT_F3, "Alt+F3", "");
    add(CM_GOTO_DEF, tr("К ~о~пределению", "Go to ~d~efinition"), kb::f(12), "F12", "");
    add(CM_FIND_REFS, tr("Найти сс~ы~лки", "Find r~e~ferences"), kb::shift_f(12), "Shift+F12", "");
    add(CM_COMPLETE, tr("~Д~ополнить", "~C~omplete"), KeyEvent::new(Key::Char(' '), Mods::CTRL), "Ctrl+Space", "");
    add(CM_NAV_BACK, tr("Н~а~зад", "Go ~b~ack"), KeyEvent::new(Key::Left, Mods::ALT), "Alt+←", "");
    add(CM_GOTO_FILE, tr("Перейти ~к~ файлу...", "Go to fi~l~e..."), ctrl('P'), "Ctrl+P", "");
    add(CM_SYMBOL_FILE, tr("Си~м~вол в файле...", "File s~y~mbols..."), kb::ctrl_f(12), "Ctrl+F12", "");
    add(CM_SYMBOL_PROJECT, tr("Символ в п~р~оекте...", "~P~roject symbols..."), ctrl('N'), "Ctrl+N", "");
    add(CM_RENAME, tr("Переимено~в~ать...", "Rena~m~e..."), kb::ctrl_f(6), "Ctrl+F6", "");
    add(CM_TOGGLE_FOLD, tr("Свернуть / раскрыть б~л~ок", "Toggle code f~o~ld"), kb::ctrl_f(3), "Ctrl+F3", "");
    add(CM_CODE_ACTIONS, tr("~Б~ыстрые исправления", "~Q~uick fixes"), KeyEvent::new(Key::Enter, Mods::ALT), "Alt+Enter", "");
    add(CM_GOTO, tr("~П~ерейти к строке...", "~G~o to line..."), kb::alt('G'), "Alt+G", "");
    add(CM_CHECK, tr("~П~роверить код", "~C~heck code"), kb::alt_f(9), "Alt+F9", "");
    add(CM_BUILD, tr("~С~обрать", "~B~uild"), kb::f(9), "F9", "");
    add(CM_RUN, tr("~З~апустить приложение", "~R~un"), kb::ctrl_f(9), "Ctrl+F9", "");
    add(CM_DEBUG, tr("Начать ~о~тладку", "Start ~d~ebugging"), kb::shift_f(5), "Shift+F5", "");
    add(CM_DEBUG_CONTINUE, tr("~П~родолжить", "~C~ontinue"), kb::ctrl_f(11), "Ctrl+F11", "");
    add(CM_DEBUG_NEXT, tr("Шаг ~ч~ерез", "Step ~o~ver"), kb::alt_f(11), "Alt+F11", "");
    add(CM_DEBUG_STEP_IN, tr("Шаг ~в~нутрь", "Step ~i~nto"), kb::f(11), "F11", "");
    add(CM_DEBUG_STEP_OUT, tr("Шаг ~н~аружу", "Step o~u~t"), kb::shift_f(11), "Shift+F11", "");
    add(CM_DEBUG_STOP, tr("Завершить ~с~ессию", "~S~top debugging"), kb::ctrl_f(7), "Ctrl+F7", "");
    add(CM_BREAKPOINT, tr("Точка ост~а~нова", "Toggle ~b~reakpoint"), ctrl('B'), "Ctrl+B", "");
    add(CM_TEST_HERE, tr("Тест под ~к~урсором", "Test at c~u~rsor"), kb::f(7), "F7", "");
    add(CM_TEST_AGAIN, tr("Повторить т~е~сты", "R~e~run tests"), kb::shift_f(7), "Shift+F7", "");
    add(CM_NEXT_ERR, tr("Следующая о~ш~ибка", "~N~ext error"), kb::f(8), "F8", "");
    add(CM_PREV_ERR, tr("Предыдущая ош~и~бка", "~P~revious error"), kb::shift_f(8), "Shift+F8", "");
    add(CM_SHOW_PROBLEMS, tr("Ошибки и предупре~ж~дения", "Proble~m~s"), kb::ctrl_f(8), "Ctrl+F8", "");
    add(CM_FOCUS_EDITOR, tr("К редак~т~ору", "Back to ~e~ditor"), panel_key('0'), "Ctrl+Alt+0", "");
    add(CM_SHOW_PROJECT, tr("Де~р~ево проекта", "Project ~t~ree"), panel_key('1'), "Ctrl+Alt+1", "");
    add(CM_SHOW_MESSAGES, tr("~С~ообщения", "~M~essages"), panel_key('2'), "Ctrl+Alt+2", "");
    add(CM_SHOW_SEARCH_RESULTS, tr("Результаты по~и~ска", "Search res~u~lts"), panel_key('4'), "Ctrl+Alt+4", "");
    add(CM_TEST_RESULTS, tr("Ок~н~о «Тесты»", "Tests ~w~indow"), panel_key('5'), "Ctrl+Alt+5", "");
    add(CM_DEBUG_WINDOW, tr("Окно от~л~адки", "Debu~g~ window"), panel_key('6'), "Ctrl+Alt+6", "");
    add(CM_GOTO_OPEN_WINDOW, tr("~О~ткрытые окна...", "~O~pen windows..."), kb::alt('w'), "Alt+W", "");
    add(cm::COMMAND_PALETTE, tr("~П~алитра команд...", "~C~ommand palette..."), kb::ctrl_f(10), "Ctrl+F10", "");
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
