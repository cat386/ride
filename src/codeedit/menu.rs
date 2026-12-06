//! Контекстное меню редактора кода: правая кнопка мыши над текстом или
//! Shift+F10 у курсора. Пункты — те же команды, что в главном меню;
//! недоступные сейчас (нет выделения, нет сервера LSP) остаются серыми.

use std::rc::Rc;

use tvision::event::MB_LEFT;
use tvision::*;

use crate::cmds::*;
use crate::ui_commands::MenuCommands;

use super::CodeEditor;

/// Контекстное меню редактора. У «Переименовать» здесь своя горячая буква:
/// «в» уже у «Вырезать».
pub fn context_menu() -> Menu {
    let rename = crate::ui_commands::spec(CM_RENAME);
    Menu::new()
        .command(cm::CUT)
        .command(cm::COPY)
        .command(cm::PASTE)
        .separator()
        .command(CM_GOTO_DEF)
        .command(CM_FIND_REFS)
        .command(CM_GOTO)
        .separator()
        .command(CM_CODE_ACTIONS)
        .item_key("Пере~и~меновать...", CM_RENAME, rename.key, rename.shortcut)
}

impl CodeEditor {
    /// Правый щелчок: вне выделения курсор переходит в точку щелчка (и
    /// выделение снимается), внутри — выделение остаётся; затем меню.
    pub(super) fn right_click(&mut self, m: MouseEvent, ctx: &mut Ctx) {
        let before = self.fe.editor.selection().map(|(a, b)| {
            let cur = self.fe.editor.cursor();
            let anchor = if cur == b { a } else { b };
            (a, b, anchor, cur)
        });
        // Перевод точки щелчка в позицию текста — обычным щелчком левой.
        let left = MouseEvent { buttons: MB_LEFT, double: false, mods: Mods::NONE, ..m };
        self.fe.handle_event(&mut Event::MouseDown(left), ctx);
        self.fe.handle_event(&mut Event::MouseUp(left), ctx);
        let p = self.fe.editor.cursor();
        if let Some((a, b, anchor, cur)) = before {
            if a <= p && p <= b {
                self.fe.editor.set_select(anchor, cur);
                self.resync(ctx);
            }
        }
        self.popup(m.pos, ctx);
    }

    /// Меню у курсора (Shift+F10) — строкой ниже, чтобы не закрыть слово.
    pub(super) fn menu_at_cursor(&mut self, ctx: &mut Ctx) {
        // Курсор на экране — по текущей позиции в тексте.
        self.resync(ctx);
        let vs = &self.fe.editor.vs;
        let pos = vs.origin + vs.cursor + Point::new(0, 1);
        self.popup(pos, ctx);
    }

    /// Показать меню; `pos` — в координатах окна редактора.
    fn popup(&self, pos: Point, ctx: &mut Ctx) {
        let id = self.fe.editor.vs.id;
        let menu = Rc::new(context_menu());
        ctx.with_program(move |app| {
            let origin = app.group.owner_origin_of(id).unwrap_or_default();
            app.ctx.popup_menu(menu, origin + pos);
        });
    }
}

#[cfg(test)]
mod tests;
