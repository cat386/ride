//! Полоса номеров строк с пометками ошибок и точек останова.

use emojis_rs::{EMOJI_MINUS, EMOJI_PLUS};
use tvision::color::{is_bg256, is_fg256, with_fg256, with_fore};
use tvision::*;

use crate::toolwins::MsgKind;

// Both emoji occupy two terminal cells. The last gutter cell is the divider.
pub(super) const FOLD_ICON_CELLS: i32 = 2;

pub(super) fn fold_columns(width: i32) -> std::ops::Range<i32> {
    let end = width - 1;
    end - FOLD_ICON_CELLS..end
}

/// Полоса номеров строк слева от текста; помечает строки с ошибками.
pub struct Gutter {
    /// Состояние представления.
    pub vs: ViewState,
    /// Номер первой видимой строки (с 0) — как у редактора.
    pub top: usize,
    /// Число строк в файле.
    pub count: usize,
    /// Строка курсора (с 0): её номер ярче остальных.
    pub cur: usize,
    /// Пометки: (номер строки с 0, вид).
    pub marks: Vec<(usize, MsgKind)>,
    /// Точки останова (номера строк с 0) — «♦», важнее пометки ошибки.
    pub breaks: Vec<usize>,
    pub execution: Option<usize>,
    pub(super) visual: std::cell::RefCell<Vec<(usize, bool, Option<char>)>>,
}

impl Gutter {
    /// Пустая полоса; номера и пометки задаёт окно через `CodeWindow::sync`.
    pub fn new(bounds: Rect) -> Self {
        let mut vs = ViewState::new(bounds);
        vs.grow_mode = gf::GROW_HI_Y;
        Gutter { vs, top: 0, count: 1, cur: 0, marks: Vec::new(), breaks: Vec::new(), execution: None, visual: Default::default() }
    }
}

impl View for Gutter {
    tvision::impl_view_basics!();

    fn draw(&self, dc: &mut DrawCtx) {
        let base = dc.color(6);
        let wide = is_bg256(base) || is_fg256(base);
        let dim = if wide { with_fg256(base, 243) } else { with_fore(base, 8) };
        let cur = if wide { with_fg256(base, 214) } else { with_fore(base, 14) };
        let err = if wide { with_fg256(base, 167) } else { with_fore(base, 12) };
        let execution = if wide { with_fg256(base, 142) } else { with_fore(base, 10) };
        let warn = if wide { with_fg256(base, 214) } else { with_fore(base, 14) };
        let w = self.vs.size.x.max(1) as usize;
        let visual = self.visual.borrow();
        let fold = fold_columns(self.vs.size.x);
        for row in 0..self.vs.size.y {
            let mut b = DrawBuffer::new(w);
            b.move_char(0, ' ', dim, w);
            if let Some(&(li, true, mark)) = visual.get(row as usize) {
                let s = format!("{:>width$}", li + 1, width = (fold.start - 1).max(0) as usize);
                b.move_str(1, &s, if li == self.cur { cur } else { dim });
                if let Some(mark) = mark {
                    let icon = if mark == '+' { EMOJI_PLUS } else { EMOJI_MINUS };
                    b.move_str_limited(fold.start.max(0) as usize, icon, cur, FOLD_ICON_CELLS as usize);
                }
                if self.execution == Some(li) {
                    b.move_str(0, "▶", execution);
                } else if self.breaks.contains(&li) {
                    b.move_str(0, "♦", err);
                } else if let Some((_, k)) = self.marks.iter().find(|(l, _)| *l == li) {
                    match k {
                        MsgKind::Error => b.move_str(0, "●", err),
                        _ => b.move_str(0, "▲", warn),
                    };
                }
            }
            b.move_char(w - 1, '│', dim, 1);
            dc.write_line(0, row, self.vs.size.x, 1, &b);
        }
    }
}
