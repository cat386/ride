//! Раскладка панелей и поиск окон на рабочем столе.

use super::imports::*;

impl Ide {
    /// Раскладка: [дерево проекта, сообщения, область редактора].
    pub(in crate::ide) fn layout(&self, app: &Program) -> [Rect; 3] {
        let s = app.desktop().group.vs.size;
        let lw = (s.x / 5).clamp(18, 26);
        let bh = (s.y / 4).clamp(5, 9) - 2;
        let h = s.y - bh;
        [Rect::new(s.x - lw, 0, s.x, h), Rect::new(0, h, s.x, s.y), Rect::new(0, 0, s.x - lw, h)]
    }

    /// Окно `id` есть на рабочем столе (не закрыто).
    pub(in crate::ide) fn alive(app: &Program, id: Option<ViewId>) -> bool {
        id.map(|i| app.desktop().group.index_of(i).is_some()).unwrap_or(false)
    }

    /// Окна рабочего стола типа `T` — в порядке слоёв.
    pub fn windows<T: View>(app: &Program) -> Vec<ViewId> {
        app.desktop().group.children.iter().filter(|c| c.as_any().is::<T>()).map(|c| c.vs().id).collect()
    }

    /// Текущее (активное) окно рабочего стола.
    pub fn current_window(app: &Program) -> Option<ViewId> {
        app.desktop().group.current_view().map(|v| v.vs().id)
    }
}
