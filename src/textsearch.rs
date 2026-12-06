//! Поиск и замена текста по файлам проекта: параметры запроса, совпадения
//! в строке (с учётом регистра или без, целыми словами) и маска имён файлов.

/// Параметры «Найти / Заменить в файлах» (последние запоминаются средой).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchOptions {
    /// Что искать.
    pub text: String,
    /// Чем заменить (для «Заменить в файлах»).
    pub replace: String,
    /// Маска имён файлов: `*.rs *.toml` (через пробел, запятую или `;`);
    /// пусто — все текстовые файлы проекта.
    pub mask: String,
    /// Учитывать регистр.
    pub case: bool,
    /// Только целые слова.
    pub whole: bool,
}

/// Символ слова (для поиска целых слов).
fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Совпадения запроса в строке: байтовые диапазоны, без перекрытий.
pub fn find_in_line(line: &str, o: &SearchOptions) -> Vec<(usize, usize)> {
    if o.text.is_empty() {
        return Vec::new();
    }
    // Без учёта регистра сравниваем посимвольно: длина строчной буквы в
    // байтах бывает другой, поэтому позиции считаем по исходной строке.
    let fold = |c: char| if o.case { c } else { c.to_lowercase().next().unwrap_or(c) };
    let pat: Vec<char> = o.text.chars().map(fold).collect();
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i + pat.len() <= chars.len() {
        let hit = (0..pat.len()).all(|k| fold(chars[i + k].1) == pat[k]);
        let start = chars[i].0;
        let end = chars.get(i + pat.len()).map(|c| c.0).unwrap_or(line.len());
        let bounded = !o.whole || ((i == 0 || !is_word(chars[i - 1].1)) && chars.get(i + pat.len()).is_none_or(|c| !is_word(c.1)));
        if hit && bounded {
            out.push((start, end));
            i += pat.len();
        } else {
            i += 1;
        }
    }
    out
}

/// Строка с заменой всех совпадений и их число.
pub fn replace_in_line(line: &str, o: &SearchOptions) -> (String, usize) {
    let hits = find_in_line(line, o);
    if hits.is_empty() {
        return (line.to_string(), 0);
    }
    let mut s = String::with_capacity(line.len());
    let mut at = 0;
    for &(a, b) in &hits {
        s.push_str(&line[at..a]);
        s.push_str(&o.replace);
        at = b;
    }
    s.push_str(&line[at..]);
    (s, hits.len())
}

/// Текст целиком с заменой (переводы строк сохраняются как были).
pub fn replace_in_text(text: &str, o: &SearchOptions) -> (String, usize) {
    let mut total = 0;
    let out: Vec<String> = text
        .split('\n')
        .map(|l| {
            let (s, n) = replace_in_line(l, o);
            total += n;
            s
        })
        .collect();
    (out.join("\n"), total)
}

/// Совпадает ли имя с маской: `*` — любые символы, `?` — один символ.
fn wildcard(pat: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = (pat.chars().collect(), name.chars().collect());
    let (mut pi, mut ni, mut star, mut mark) = (0, 0, None, 0);
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            pi += 1;
            mark = ni;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ni = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|c| *c == '*')
}

/// Подходит ли имя файла под маску (`*.rs *.toml`; пусто — любое).
pub fn mask_matches(mask: &str, file_name: &str) -> bool {
    let pats: Vec<&str> = mask.split([' ', ',', ';']).filter(|p| !p.is_empty()).collect();
    pats.is_empty() || pats.iter().any(|p| wildcard(&p.to_lowercase(), &file_name.to_lowercase()))
}

#[cfg(test)]
mod tests;
