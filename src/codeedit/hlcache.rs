//! Кэш подсветки: состояние разбора ([`State`]) на начало каждой строки.
//!
//! Чтобы раскрасить экран, нужно знать, не начинается ли он внутри строки или
//! комментария, а это зависит от всех строк выше. Без кэша каждая отрисовка
//! разбирала файл с первой строки. Кэш сверяется с полным текстом только
//! после изменения ревизии редактора: при расхождении состояния
//! отбрасываются с первой изменённой строки, выше неё они остаются верными.

use crate::highlight::{highlight_line, Lang, State};

/// Состояния разбора на начало строк для последнего показанного текста.
#[derive(Default)]
pub(super) struct HlCache {
    /// Язык и ревизия буфера, для которых посчитаны состояния.
    version: Option<(Lang, u64)>,
    /// Текст, с которым сверяется кэш (строки через `\n`, как `Editor::text`).
    text: String,
    /// Для строк `0..starts.len()`: состояние на начало строки и байтовое
    /// смещение её начала в `text`.
    starts: Vec<(State, usize)>,
}

impl HlCache {
    /// Сверить кэш с текущей ревизией. Запросить текст только при изменении.
    pub(super) fn sync(&mut self, lang: Lang, revision: u64, read_text: impl FnOnce() -> String) {
        if self.version == Some((lang, revision)) {
            return;
        }
        if self.version.map(|(lang, _)| lang) != Some(lang) {
            self.starts.clear();
            self.text.clear();
        }
        let text = read_text();
        if text != self.text {
            // Строки до первой различающейся не менялись — и состояние на
            // начало строки с различием (оно зависит только от строк выше).
            let common = self.text.bytes().zip(text.bytes()).take_while(|(a, b)| a == b).count();
            let line = text.as_bytes()[..common].iter().filter(|&&b| b == b'\n').count();
            self.starts.truncate(line + 1);
            self.text = text;
        }
        if self.starts.is_empty() {
            self.starts.push((State::Normal, 0));
        }
        self.version = Some((lang, revision));
    }

    /// Состояние на начало строки `i`; недостающие строки разбираются и
    /// запоминаются. За последней строкой — состояние на её начало.
    pub(super) fn state_at(&mut self, i: usize) -> State {
        let lang = self.version.map_or(Lang::Plain, |(lang, _)| lang);
        while self.starts.len() <= i {
            let (mut state, off) = *self.starts.last().expect("sync задаёт начало");
            let Some(end) = self.text[off..].find('\n').map(|k| off + k) else { break };
            let chars: Vec<char> = self.text[off..end].chars().collect();
            highlight_line(&chars, &mut state, lang);
            self.starts.push((state, end + 1));
        }
        self.starts.get(i).or(self.starts.last()).map(|s| s.0).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Состояния без кэша: разбор с первой строки.
    fn direct(text: &str, i: usize) -> State {
        let mut state = State::Normal;
        for l in text.split('\n').take(i) {
            let chars: Vec<char> = l.chars().collect();
            highlight_line(&chars, &mut state, Lang::Rust);
        }
        state
    }

    #[test]
    fn matches_direct_parse_and_follows_edits() {
        let mut c = HlCache::default();
        let text = "fn a() {}\n/* начало\nвнутри\nконец */\nlet s = \"ст\nрока\";\nx";
        c.sync(Lang::Rust, 1, || text.to_string());
        for i in (0..7).rev() {
            assert_eq!(c.state_at(i), direct(text, i), "строка {i}");
        }
        // Правка в середине: комментарий закрыт раньше — состояния ниже другие.
        let edited = text.replace("/* начало", "/* начало */");
        c.sync(Lang::Rust, 2, || edited.clone());
        for i in 0..7 {
            assert_eq!(c.state_at(i), direct(&edited, i), "после правки, строка {i}");
        }
        // Удаление строк и смена языка.
        let short = "/* x\ny";
        c.sync(Lang::Rust, 3, || short.to_string());
        assert_eq!(c.state_at(1), State::Block(1));
        assert_eq!(c.state_at(5), State::Block(1), "за концом — начало последней строки");
        c.sync(Lang::Toml, 3, || short.to_string());
        assert_eq!(c.state_at(1), State::Normal);
    }

    #[test]
    fn unchanged_revision_does_not_read_text_and_undo_invalidates_cache() {
        let mut ed = tvision::Editor::new(tvision::Rect::default(), None, None, None);
        ed.set_text("fn main() {}\nx\ny");
        let mut cache = HlCache::default();
        cache.sync(Lang::Rust, ed.revision(), || ed.text());
        assert_eq!(cache.state_at(2), State::Normal);

        let start = tvision::Pos::new(0, 0);
        ed.set_select(start, start);
        cache.sync(Lang::Rust, ed.revision(), || panic!("перемещение курсора не меняет текст"));
        ed.insert_text("/*", false);
        cache.sync(Lang::Rust, ed.revision(), || ed.text());
        assert_eq!(cache.state_at(2), State::Block(1));

        ed.undo();
        cache.sync(Lang::Rust, ed.revision(), || ed.text());
        assert_eq!(cache.state_at(2), State::Normal);
        ed.redo();
        cache.sync(Lang::Rust, ed.revision(), || ed.text());
        assert_eq!(cache.state_at(2), State::Block(1));
    }
}
