//! Файлы, изменённые на диске вне редактора (`cargo fmt`, `git` из консоли,
//! другой редактор): среда замечает это в простое и не даёт молча
//! затереть чужие правки следующим сохранением.

use crate::i18n::tr;
use std::time::{Duration, Instant};

use super::imports::*;
use crate::codeedit::disk_stamp;

/// Как часто сверять открытые файлы с диском.
const DISK_CHECK_EVERY: Duration = Duration::from_secs(1);

impl Ide {
    /// Сверить открытые файлы с диском (не чаще раза в секунду; `force` —
    /// сейчас). Файл без несохранённых правок перечитывается сам; при
    /// правках в редакторе среда спрашивает; удалённый файл помечается
    /// изменённым, чтобы его не потерять.
    pub fn check_disk(&mut self, app: &mut Program, force: bool) {
        if !force && self.disk_checked.is_some_and(|t| t.elapsed() < DISK_CHECK_EVERY) {
            return;
        }
        self.disk_checked = Some(Instant::now());
        let mut touched = false;
        for id in Self::windows::<CodeWindow>(app) {
            let Some(w) = app.find::<CodeWindow>(id) else { continue };
            let path = w.path();
            if path.as_os_str().is_empty() {
                continue;
            }
            let now = disk_stamp(&path);
            if now == w.editor().disk {
                continue;
            }
            let shown = self.project.as_ref().map(|p| p.rel(&path)).unwrap_or_else(|| path.display().to_string());
            let Some(stamp) = now else {
                if let Some(w) = app.find_mut::<CodeWindow>(id) {
                    let e = w.editor_mut();
                    e.disk = None;
                    e.fe.editor.modified = true;
                }
                touched = true;
                self.say_localized(app, crate::ui_variants!("Файл удалён с диска: {shown}. Текст остался в редакторе — F2 сохранит его снова.", "File deleted on disk: {shown}. Its text remains in the editor. Press F2 to save it again."));
                continue;
            };
            let Ok(bytes) = std::fs::read(&path) else { continue };
            let text = String::from_utf8_lossy(&bytes).into_owned();
            let (same, modified) = (w.editor().same_text(&text), w.editor().fe.editor.modified);
            // Своё же сохранение (F2, rustfmt) даёт тот же текст.
            let reload = !same
                && (!modified
                    || {
                        touched = true;
                        let question = crate::ui_format!(
                        "Файл {shown} изменён на диске, а в редакторе есть несохранённые правки.\n\nПеречитать файл с диска? «Нет» — оставить правки (F2 перезапишет файл).", "{shown} changed on disk and has unsaved edits in the editor.\n\nReload it from disk? Choose No to keep your edits. F2 will overwrite the disk file."
                    );
                        dialogs::message_box_rect(app, Rect::new(0, 0, 64, 12), &question, mf::CONFIRMATION | mf::YES_BUTTON | mf::NO_BUTTON, true)
                            == tvision::cm::YES
                    });
            if let Some(w) = app.find_mut::<CodeWindow>(id) {
                let e = w.editor_mut();
                e.disk = Some(stamp);
                if reload {
                    e.replace_text(&text);
                    e.fe.editor.modified = false;
                }
            }
            if reload {
                touched = true;
                self.say_localized(app, crate::ui_variants!("Файл перечитан с диска: {shown} (Ctrl+Z вернёт прежний текст).", "Reloaded {shown} from disk. Ctrl+Z restores the previous text."));
                app.notify(tvision::ToastLevel::Info, tr("Файл перечитан с диска", "Reloaded File"), &crate::ui_format!("{shown}\nCtrl+Z вернёт прежний текст", "{shown}\nCtrl+Z restores the previous text"));
            }
        }
        if touched {
            // Полосы прокрутки и доступность команд (F2 после вопроса).
            app.put_event(tvision::Event::Broadcast(tvision::Message::new(crate::cmds::CM_REFRESH)));
        }
    }
}
