//! Кэш подсветки: состояние разбора ([`State`]) на начало каждой строки.
//!
//! Чтобы раскрасить экран, нужно знать, не начинается ли он внутри строки или
//! комментария, а это зависит от всех строк выше. Без кэша каждая отрисовка
//! разбирала файл с первой строки. Кэш сверяется с полным текстом редактора
//! (у редактора tvision нет счётчика правок): при расхождении состояния
//! отбрасываются с первой изменённой строки, выше неё они остаются верными.

use crate::highlight::{highlight_line, Lang, State};

/// Состояния разбора на начало строк для последнего показанного текста.
#[derive(Default)]
pub(super) struct HlCache {
    /// Язык, для которого посчитаны состояния.
    lang: Option<Lang>,
    /// Текст, с которым сверяется кэш (строки через `\n`, как `Editor::text`).
    text: String,
    /// Для строк `0..starts.len()`: состояние на начало строки и байтовое
    /// смещение её начала в `text`.
    starts: Vec<(State, usize)>,
}

impl HlCache {
    /// Сверить кэш с текущим текстом `text` на языке `lang`.
    pub(super) fn sync(&mut self, text: String, lang: Lang) {
        if self.lang != Some(lang) {
            self.lang = Some(lang);
            self.starts.clear();
            self.text.clear();
        }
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
    }

    /// Состояние на начало строки `i`; недостающие строки разбираются и
    /// запоминаются. За последней строкой — состояние на её начало.
    pub(super) fn state_at(&mut self, i: usize) -> State {
        let lang = self.lang.unwrap_or(Lang::Plain);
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
        c.sync(text.to_string(), Lang::Rust);
        for i in (0..7).rev() {
            assert_eq!(c.state_at(i), direct(text, i), "строка {i}");
        }
        // Правка в середине: комментарий закрыт раньше — состояния ниже другие.
        let edited = text.replace("/* начало", "/* начало */");
        c.sync(edited.clone(), Lang::Rust);
        for i in 0..7 {
            assert_eq!(c.state_at(i), direct(&edited, i), "после правки, строка {i}");
        }
        // Удаление строк и смена языка.
        let short = "/* x\ny";
        c.sync(short.to_string(), Lang::Rust);
        assert_eq!(c.state_at(1), State::Block(1));
        assert_eq!(c.state_at(5), State::Block(1), "за концом — начало последней строки");
        c.sync(short.to_string(), Lang::Toml);
        assert_eq!(c.state_at(1), State::Normal);
    }
}
