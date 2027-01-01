//! Контекстное меню редактора кода: правая кнопка мыши над текстом или
//! Shift+F10 у курсора. Пункты — те же команды, что в главном меню;
//! недоступные сейчас (нет выделения, нет сервера LSP) остаются серыми.

use crate::i18n::tr;
use std::rc::Rc;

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
        .item_key(tr("Пере~и~меновать...", "Rena~m~e..."), CM_RENAME, rename.key, rename.shortcut)
        .separator()
        .item(tr("~С~вернуть все", "~F~old All"), CM_FOLD_ALL)
        .item(tr("~Р~азвернуть все", "~U~nfold All"), CM_UNFOLD_ALL)
}

impl CodeEditor {
    /// Правый щелчок: вне выделения курсор переходит в точку щелчка (и
    /// выделение снимается), внутри — выделение остаётся; затем меню.
    pub(super) fn right_click(&mut self, m: MouseEvent, ctx: &mut Ctx) {
        if let Some(p) = self.visual_hit(self.fe.editor.vs.make_local(m.pos), false) {
            if self.fe.editor.selection().is_none_or(|(a, b)| p < a || p > b) {
                self.fe.editor.set_select(p, p);
                self.resync(ctx);
            }
        }
        self.popup(m.pos, ctx);
    }

    /// Меню у курсора (Shift+F10) — строкой ниже, чтобы не закрыть слово.
    pub(super) fn menu_at_cursor(&mut self, ctx: &mut Ctx) {
        // Курсор на экране — по текущей позиции в тексте.
        self.resync(ctx);
        self.wrap.sync(&mut self.fe.editor, true);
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
