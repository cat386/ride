//! Выбор из списка и каталога без смены cwd процесса.

use crate::i18n::tr;
use std::path::PathBuf;

use tvision::layout::{item, HBox, VBox};
use tvision::*;

use crate::toolwins::Relay;

use super::exec;

/// Список с прокруткой: Enter, двойной щелчок или «Выбрать» — `Some(индекс)`.
pub fn choose_indexed(app: &mut Program, title: &str, rows: Vec<String>, selected: usize) -> Option<usize> {
    if rows.is_empty() {
        return None;
    }
    let area = app.desktop().group.vs.extent();
    let height = (rows.len().min(20) as i32 + 5).min((area.height() - 2).max(7));
    let mut dialog = Dialog::centered((area.width() - 2).clamp(32, 100), height, title);
    let scroll = dialog.win.standard_scroll_bar(true);
    let mut list = ListBox::new(Rect::default(), 1, Some(scroll));
    let count = rows.len();

    list.set_items(rows);
    list.focus_item(selected);
    // Размер списку даст раскладка позже, а `focus_item` без него ставит
    // выбранную строку наверх: прокручиваем не дальше, чем нужно.
    let visible = (height - 4).max(1) as usize;
    list.top_item = selected.min(count - 1).saturating_sub(visible - 1);
    let list = dialog.add(list);
    dialog.add(Relay::new(list, cm::OK));
    let choose = dialog.add(Button::new(Rect::default(), tr("~В~ыбрать", "~S~elect"), cm::OK, bf::DEFAULT));
    let cancel = dialog.add(Button::new(Rect::default(), tr("~О~тмена", "~C~ancel"), cm::CANCEL, bf::NORMAL));

    // Линия
    let line1 = dialog.add(Line::horizontal(Rect::default()).to_frame());

    dialog.set_layout(
        VBox::new()
            .add(item(list).expand().stretch(1)) //.spacing(1)
            .add(item(line1).expand())
            .add(HBox::new().stretch(1).add(choose).add(cancel)),
    );

    dialog.select(list);
    let (command, dialog) = exec(app, dialog);
    if command != cm::OK {
        return None;
    }
    let index = dialog.win.group.find::<ListBox>(list)?.focused;
    (index < count).then_some(index)
}

/// Список с кнопками действий (`actions` — надпись и команда: `cm::YES`,
/// `cm::NO`, `cm::OK`; первая — кнопка по умолчанию) и «Закрыть».
/// `Some((команда, номер выбранной строки))`; закрыли — `None`.
pub fn list_actions(app: &mut Program, title: &str, rows: Vec<String>, actions: &[(&str, u16)]) -> Option<(u16, usize)> {
    let area = app.desktop().group.vs.extent();
    let h = (rows.len().clamp(3, 16) as i32 + 6).min((area.height() - 2).max(9));
    let mut dialog = Dialog::centered((area.width() - 4).clamp(40, 80), h, title);
    let scroll = dialog.win.standard_scroll_bar(true);
    let mut list = ListBox::new(Rect::default(), 1, Some(scroll));
    list.set_items(rows);
    let list = dialog.add(list);
    // Линия
    let line1 = dialog.add(Line::horizontal(Rect::default()).to_frame());

    // Enter и двойной щелчок по строке — действие по умолчанию (первая кнопка).
    if let Some((_, first)) = actions.first() {
        dialog.add(Relay::new(list, *first));
    }

    let mut buttons = HBox::new().spacing(1);

    for (i, (label, cmd)) in actions.iter().enumerate() {
        let id = dialog.add(Button::new(Rect::default(), label, *cmd, if i == 0 { bf::DEFAULT } else { bf::NORMAL }));
        buttons = buttons.add(id);
    }

    let close = dialog.add(Button::new(Rect::default(), tr("Закрыть", "Close"), cm::CANCEL, bf::NORMAL));

    dialog.set_layout(VBox::new().add(item(list).expand().stretch(1)).add(item(line1).expand()).add(HBox::new().stretch(1).add(buttons.add(close))));

    dialog.select(list);

    let (command, dialog) = exec(app, dialog);

    if command == cm::CANCEL {
        return None;
    }

    let index = dialog.win.group.find::<ListBox>(list)?.focused;
    Some((command, index))
}

/// Просмотр каталога; стандартный ChDirDialog меняет cwd всего процесса.
pub fn browse_directory(app: &mut Program, start: PathBuf) -> Option<PathBuf> {
    let mut directory = start.ancestors().find(|p| p.is_dir())?.to_path_buf();
    loop {
        let mut children: Vec<_> =
            std::fs::read_dir(&directory).ok()?.filter_map(|entry| entry.ok()).map(|entry| entry.path()).filter(|path| path.is_dir()).collect();
        children.sort();
        let rows = [tr("Выбрать этот каталог", "Select this directory"), tr(".. (выше)", ".. (up)"), tr("Диски и корни…", "Drives and roots…")]
            .into_iter()
            .map(str::to_string)
            .chain(children.iter().map(|path| path.file_name().unwrap_or_default().to_string_lossy().into_owned()))
            .collect();
        let title = crate::ui_format!("Каталог — {}", "Directory — {}", directory.display());
        match choose_indexed(app, &title, rows, 0)? {
            0 => return Some(directory),
            1 => {
                directory.pop();
            }
            2 => {
                let roots = available_roots();
                if !roots.is_empty() {
                    let (cmd, dialog) = exec(app, DriveDialog::new(&roots, &directory));
                    if cmd == cm::OK {
                        if let Some(path) = dialog.selection() {
                            directory = path;
                        }
                    }
                }
            }
            index => directory = children[index - 3].clone(),
        }
    }
}
