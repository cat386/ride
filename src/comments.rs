//! Пометки в диапазонах, которые синтаксический разбор определил как комментарии.

use std::ops::Range;

use crate::highlight::{Class, Lang, State};
use crate::names::is_ident_char;

pub(crate) const EXTENSIONS: &[&str] = &["rs", "toml", "yaml", "yml", "json"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Todo,
    Fix,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Todo => "TODO",
            Self::Fix => "FIX",
        }
    }
}

pub(crate) fn spans<'a>(chars: &'a [char], classes: &'a [Class], lang: Lang, start: State) -> impl Iterator<Item = Range<usize>> + 'a {
    let mut i = 0;
    let mut depth = match start {
        State::Block(depth) if lang == Lang::Rust => depth,
        _ => 0,
    };
    std::iter::from_fn(move || {
        i += classes[i..].iter().position(|&class| class == Class::Comment)?;
        let from = i;
        let from_above = depth > 0;
        if lang == Lang::Rust && (from_above || chars[i..].starts_with(&['/', '*'])) {
            if !from_above {
                depth = 1;
                i += 2;
            }
            while i < chars.len() {
                if chars[i..].starts_with(&['*', '/']) {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else if chars[i..].starts_with(&['/', '*']) {
                    depth = depth.saturating_add(1);
                    i += 2;
                } else {
                    i += 1;
                }
            }
        } else {
            i += classes[i..].iter().take_while(|&&class| class == Class::Comment).count();
        }
        Some(from..i)
    })
}

pub(crate) fn markers(comment: &[char]) -> impl Iterator<Item = (Range<usize>, Kind)> + '_ {
    const PATTERNS: &[(&str, Kind)] = &[("TODO", Kind::Todo), ("TO DO", Kind::Todo), ("FIXME", Kind::Fix), ("FIX ME", Kind::Fix), ("FIX", Kind::Fix)];
    comment.iter().enumerate().filter_map(|(i, &ch)| {
        if !matches!(ch, 't' | 'T' | 'f' | 'F') || (i > 0 && is_ident_char(comment[i - 1])) {
            return None;
        }
        PATTERNS.iter().find_map(|&(word, kind)| {
            let end = i + word.len();
            let matches = comment.get(i..end)?.iter().zip(word.chars()).all(|(a, b)| a.eq_ignore_ascii_case(&b));
            (matches && !comment.get(end).copied().is_some_and(is_ident_char)).then_some((i..end, kind))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::highlight::highlight_line;

    #[test]
    fn matches_whole_words_in_comments_and_keeps_adjacent_comments_separate() {
        let source: Vec<char> =
            r#"let s = "// TODO"; /*to do later*//*FixMe urgently*/ // NOTODO FIXED TODO_item ФTODO fix me ToDo"#.chars().collect();
        let classes = highlight_line(&source, &mut State::Normal, Lang::Rust);
        let kinds: Vec<Vec<_>> =
            spans(&source, &classes, Lang::Rust, State::Normal).map(|span| markers(&source[span]).map(|(_, kind)| kind).collect()).collect();
        assert_eq!(kinds, [vec![Kind::Todo], vec![Kind::Fix], vec![Kind::Fix, Kind::Todo]]);
    }
}
