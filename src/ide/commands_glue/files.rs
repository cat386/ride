//! Файлы и стандартные команды редактора.

use crate::i18n::tr;
use super::imports::*;

impl Ide {
    /// Команды файлов и окон: новый, открыть, сохранить все, закрыть, оболочка,
    /// переход к строке.
    /// `false` — команда не из этой группы.
    pub(in crate::ide::commands_glue) fn command_files(&mut self, app: &mut Program, c: u16, _info: &Info) -> bool {
        match c {
            cm::NEW => {
                self.open_file(app, Path::new(""), None);
                true
            }
            cm::OPEN => {
                let d = FileDialog::new("*.rs", tr("Открыть файл", "Open File"), tr("~И~мя", "~N~ame"), fd::OPEN_BUTTON, 111);
                let (cmd, d) = dialogs::exec(app, d);
                if cmd != cm::CANCEL {
                    let f = d.file_name();
                    if f.file_name().is_some_and(|n| n == "Cargo.toml") || Project::is_project_file(&f) {
                        self.open_project(app, &f);
                    } else {
                        self.open_file(app, &f, None);
                    }
                }
                true
            }
            cm::SAVE_ALL => {
                let e = self.save_all(app);
                if !e.is_empty() {
                    Self::error(app, &e.join("\n"));
                }
                true
            }
            cm::DOS_SHELL => {
                app.dos_shell(tr("Введите exit, чтобы вернуться в RIDE.", "Type exit to return to RIDE."));
                true
            }
            cm::CLOSE_ALL => {
                for id in Self::windows::<CodeWindow>(app) {
                    app.put_event(Event::Command(Message::with(cm::CLOSE, Info::Id(id))));
                }
                true
            }
            CM_GOTO => {
                let Some(id) = Self::current_window(app).filter(|&id| app.find::<CodeWindow>(id).is_some()) else { return true };
                if let Some(s) = input_box(app, tr("Перейти к строке", "Go to Line"), tr("~Н~омер строки", "Line ~n~umber"), "", 10, tr("~П~ерейти", "~G~o")) {
                    if let Ok(n) = s.trim().parse::<usize>() {
                        if let Some(w) = app.find_mut::<CodeWindow>(id) {
                            w.goto(n.max(1), 1);
                        }
                    }
                }
                true
            }
            _ => false,
        }
    }
}
