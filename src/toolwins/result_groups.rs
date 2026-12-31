use std::collections::BTreeSet;

use tvision::{Key, KeyEvent, ListBox, Mods};

#[derive(Default)]
pub(crate) struct Groups {
    groups: Vec<Group>,
    folded: BTreeSet<usize>,
    visible: Vec<usize>,
}

pub(crate) struct Group {
    pub row: usize,
    pub end: usize,
    pub total: usize,
    pub failed: Option<usize>,
}

impl Groups {
    pub fn reset(&mut self, groups: Vec<Group>) {
        self.groups = groups;
        self.folded.clear();
        self.visible.clear();
    }

    pub fn row(&self, visible: usize) -> Option<usize> {
        self.visible.get(visible).copied()
    }

    pub fn toggle(&mut self, index: usize, key: KeyEvent) -> bool {
        if key.mods != Mods::NONE || !matches!(key.key, Key::Char(' ') | Key::Left | Key::Right) {
            return false;
        }
        let Some(row) = self.row(index) else { return false };
        if self.groups.iter().any(|g| g.row == row) {
            if key.key == Key::Left || (key.key != Key::Right && !self.folded.contains(&row)) {
                self.folded.insert(row);
            } else {
                self.folded.remove(&row);
            }
            return true;
        }
        false
    }

    pub fn render<'a>(
        &mut self,
        list: &mut ListBox,
        count: usize,
        initial: usize,
        failures: Option<&BTreeSet<usize>>,
        text: impl Fn(usize) -> &'a str,
    ) {
        let focused = self.row(list.focused).unwrap_or(initial);
        let top = self.row(list.top_item).unwrap_or(0);
        self.visible.clear();
        let mut hidden_until = 0;
        let mut groups = self.groups.iter().peekable();
        let width = list.vs.size.x.saturating_sub(1).clamp(0, 76) as usize;
        let mut labels = Vec::new();
        let first_group = self.groups.first().map_or(count, |g| g.row);
        for row in 0..count {
            let group = groups.next_if(|g| g.row == row);
            if row < hidden_until {
                continue;
            }
            let label = if let Some(group) = group {
                if failures.is_some() && group.failed == Some(0) {
                    hidden_until = group.end;
                    continue;
                }
                let folded = self.folded.contains(&row);
                if folded {
                    hidden_until = group.end;
                }
                let arrow = if folded { "▶" } else { "▼" };
                let counts = group.failed.map_or_else(|| format!("{}", group.total), |failed| crate::ui_format!("{}/{} упало", "{}/{} failed", failed, group.total));
                let name = text(row);
                let name_trimmed = name.trim_start();
                format!("{}{arrow} [{counts}] {name_trimmed}", &name[..name.len() - name_trimmed.len()])
            } else {
                if failures.is_some_and(|failed| row >= first_group && !failed.contains(&row)) {
                    continue;
                }
                text(row).to_owned()
            };
            self.visible.push(row);
            labels.push(crate::start_page::middle(&label, width));
        }
        if failures.is_some_and(BTreeSet::is_empty) && !self.groups.is_empty() {
            labels.push(crate::i18n::tr("Упавших тестов нет", "No failed tests").into());
        }
        let index = |row| self.visible.partition_point(|&visible| visible < row).min(self.visible.len().saturating_sub(1));
        list.set_items(labels);
        list.top_item = index(top);
        list.focus_item(index(focused));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tvision::Rect;

    #[test]
    fn nested_groups_and_failure_filter_keep_result_indices_in_80_columns() {
        tvision::locale::set_language(tvision::locale::Language::Ru);
        let mut groups = Groups::default();
        groups.reset(vec![
            Group { row: 1, end: 6, total: 3, failed: Some(1) },
            Group { row: 2, end: 5, total: 2, failed: Some(1) },
            Group { row: 6, end: 8, total: 1, failed: Some(0) },
        ]);
        let labels = ["Итог", "Пакет", "Цель", "Прошёл", "Упал", "Пропущен", "Другой пакет", "Прошёл"];
        let mut list = ListBox::new(Rect::new(1, 2, 79, 20), 1, None);
        let failures = BTreeSet::from([4]);
        let render = |groups: &mut Groups, list: &mut ListBox, filter| {
            groups.render(list, labels.len(), 1, filter, |i| labels[i]);
        };
        render(&mut groups, &mut list, None);
        assert!(groups.toggle(list.focused, KeyEvent::new(Key::Left, Mods::NONE)));
        render(&mut groups, &mut list, None);
        assert_eq!(groups.row(2), Some(6));
        assert_eq!(groups.row(list.focused), Some(1));
        assert!(groups.toggle(list.focused, KeyEvent::new(Key::Right, Mods::NONE)));
        render(&mut groups, &mut list, Some(&failures));
        assert_eq!(list.items, ["Итог", "▼ [1/3 упало] Пакет", "▼ [1/2 упало] Цель", "Упал"]);
        assert_eq!(groups.row(3), Some(4));
    }
}
