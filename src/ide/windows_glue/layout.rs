//! Раскладка панелей и поиск окон на рабочем столе.

use super::imports::*;
use crate::toolwins::BuildWindow;

use std::collections::HashMap;
use tvision::Point;

#[derive(Default)]
pub(in crate::ide) struct LayoutState {
    size: Option<Point>,
    wide_size: Option<Point>,
    wide_bounds: HashMap<ViewId, Rect>,
}

fn compact(size: Point) -> bool {
    size.x <= 80 || size.y <= 22
}

fn wide_layout(size: Point) -> [Rect; 3] {
    let tree_width = (size.x / 5).clamp(18, 26);
    let messages_height = (size.y / 4).clamp(5, 9) - 2;
    let bottom = size.y - messages_height;
    [Rect::new(size.x - tree_width, 0, size.x, bottom), Rect::new(0, bottom, size.x, size.y), Rect::new(0, 0, size.x - tree_width, bottom)]
}

fn result_area(editor: Rect) -> Rect {
    Rect::new(editor.a.x, editor.a.y + editor.height() / 2, editor.b.x, editor.b.y)
}

fn debugger_area(editor: Rect) -> Rect {
    Rect::new(editor.a.x + editor.width() / 2, editor.a.y + editor.height() / 3, editor.b.x, editor.b.y)
}

impl Ide {
    pub(in crate::ide) fn is_compact(app: &Program) -> bool {
        compact(app.desktop().group.vs.size)
    }

    /// Раскладка: [дерево проекта, сообщения, область редактора].
    pub(in crate::ide) fn layout(&self, app: &Program) -> [Rect; 3] {
        let desktop = &app.desktop().group.vs;
        if compact(desktop.size) {
            // Активное окно закрывает рабочий стол. F6 меняет верхнее окно.
            [desktop.extent(); 3]
        } else {
            wide_layout(desktop.size)
        }
    }

    pub(in crate::ide) fn result_bounds(&self, app: &Program) -> Rect {
        let area = self.layout(app)[2];
        if Self::is_compact(app) {
            area
        } else {
            result_area(area)
        }
    }

    pub(in crate::ide) fn debugger_bounds(&self, app: &Program) -> Rect {
        let area = self.layout(app)[2];
        if Self::is_compact(app) {
            area
        } else {
            debugger_area(area)
        }
    }

    fn managed_windows(&self, app: &Program, wide: [Rect; 3]) -> Vec<(ViewId, Rect)> {
        let tools = [
            (self.project_win, wide[0]),
            (self.messages, wide[1]),
            (self.problems, wide[1]),
            (self.search_results, result_area(wide[2])),
            (self.notes_window, result_area(wide[2])),
            (self.test_results, result_area(wide[2])),
            (self.debug_window, debugger_area(wide[2])),
        ];
        Self::windows::<CodeWindow>(app)
            .into_iter()
            .map(|id| (id, wide[2]))
            .chain(tools.into_iter().filter_map(|(id, bounds)| Some((id?, bounds))))
            .collect()
    }

    /// Переключать раскладку, сохраняя окна и их содержимое. При возврате
    /// к прежнему размеру восстанавливаются и пользовательские границы.
    pub(in crate::ide) fn sync_layout(&mut self, app: &mut Program) {
        let size = app.desktop().group.vs.size;
        let old = self.layout_state.size.replace(size);
        if old != Some(size) {
            let desktop = app.desktop().group.vs.extent();
            if let Some(window) = self.build_window.and_then(|id| app.find_mut::<BuildWindow>(id)) {
                window.center(desktop);
                app.request_redraw();
            }
        }
        if old != Some(size) && !self.cfg.wrap_lines && !Self::windows::<CodeWindow>(app).is_empty() {
            app.put_event(tvision::Event::Broadcast(tvision::Message::new(crate::cmds::CM_REFRESH)));
        }
        let wide = wide_layout(size);
        if compact(size) {
            if old != Some(size) {
                self.fill_compact_desktop(app);
            }
            return;
        }
        let windows = self.managed_windows(app, wide);
        if old.is_some_and(compact) {
            let restore = self.layout_state.wide_size == Some(size);
            for (id, default) in &windows {
                let bounds = if restore { self.layout_state.wide_bounds.get(id).copied().unwrap_or(*default) } else { *default };
                if let Some(window) = app.group.view_mut(*id) {
                    window.change_bounds(bounds);
                }
            }
            app.request_redraw();
        }
        let state = &mut self.layout_state;
        state.wide_size = Some(size);
        state.wide_bounds.clear();
        state.wide_bounds.extend(windows.into_iter().filter_map(|(id, _)| Some((id, app.group.view(id)?.vs().bounds()))));
    }

    pub(in crate::ide) fn fill_compact_desktop(&self, app: &mut Program) {
        let desktop = app.desktop().group.vs.extent();
        for (id, _) in self.managed_windows(app, [desktop; 3]) {
            if let Some(window) = app.group.view_mut(id) {
                if window.vs().bounds() != desktop {
                    window.change_bounds(desktop);
                }
            }
        }
        app.request_redraw();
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
