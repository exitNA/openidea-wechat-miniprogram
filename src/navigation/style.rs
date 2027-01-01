// Tokenize only what is needed for quoted imports and plain class selectors.
// Strings (including escapes) and comments cannot contribute selectors.
fn tokens(css: &str) -> Option<Vec<(usize, &str)>> {
    let mut out = Vec::new();
    let mut rest = css;
    while !rest.is_empty() {
        let start = css.len() - rest.len();
        let c = rest.chars().next()?;
        if rest.starts_with("/*") {
            rest = rest.split_once("*/")?.1;
            continue;
        }
        rest = &rest[c.len_utf8()..];
        match c {
            ' ' | '\t' | '\r' | '\n' | '\u{000c}' => continue,
            '\'' | '"' => {
                let mut chars = rest.chars();
                loop {
                    match chars.next()? {
                        '\\' => {
                            chars.next()?;
                        }
                        q if q == c => break,
                        _ => {}
                    }
                }
                rest = chars.as_str();
            }
            '\\' => return None,
            c if name(c) => rest = rest.trim_start_matches(name),
            _ => {}
        }
        out.push((start, &css[start..css.len() - rest.len()]));
        if out.len() > 200_000 {
            return None;
        }
    }
    Some(out)
}
fn name(c: char) -> bool {
    // CSS names include every non-ASCII code point, including combining
    // marks and emoji. Do not resolve a prefix of such an identifier.
    c.is_ascii_alphanumeric() || !c.is_ascii() || matches!(c, '-' | '_')
}

pub(super) fn import(css: &str, cursor: usize) -> Option<&str> {
    let list = tokens(css)?;
    let mut depth = 0usize;
    for (i, &(pos, s)) in list.iter().enumerate() {
        match s {
            "{" => depth += 1,
            "}" => depth = depth.checked_sub(1)?,
            "@" if depth == 0 && list.get(i + 1) == Some(&(pos + 1, "import")) => {
                let mut j = i + 2;
                if list.get(j)?.1 == "url" && list.get(j + 1)?.1 == "(" {
                    j += 2
                }
                let &(p, q) = list.get(j)?;
                if q.starts_with(['\'', '"']) && (p + 1..p + q.len() - 1).contains(&cursor) {
                    return Some(&q[1..q.len() - 1]);
                }
            }
            _ => {}
        }
    }
    None
}
pub(super) fn class<'a>(css: &'a str, target: &str) -> Option<super::imports::Symbols<'a>> {
    let list = tokens(css)?;
    let mut out = super::imports::Symbols::default();
    let mut start = 0;
    for (i, &(_, word)) in list.iter().enumerate() {
        if word == "@" && list.get(i + 1).is_some_and(|t| t.1 == "import") {
            let mut j = i + 2;
            if list.get(j)?.1 == "url" && list.get(j + 1)?.1 == "(" {
                j += 2
            }
            let q = list.get(j)?.1;
            if !q.starts_with(['\'', '"']) {
                return None;
            }
            out.add(&q[1..q.len() - 1])?;
        }
        if word == "{" && list[start].1 != "@" {
            for pair in list[start..i].windows(2) {
                if pair[0].1 == "." && pair[1] == (pair[0].0 + 1, target) {
                    out.record(pair[1].0)?
                }
            }
        }
        if matches!(word, "{" | "}" | ";") {
            start = i + 1
        }
    }
    Some(out)
}
