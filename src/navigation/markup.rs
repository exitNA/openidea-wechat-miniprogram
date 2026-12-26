use super::Target;
use openidea_plugin::syntax::Highlight as H;

fn ident(s: &str) -> bool {
    let first = |c: char| c.is_alphabetic() || matches!(c, '_' | '$');
    s.starts_with(first) && s.chars().all(|c| first(c) || c.is_ascii_digit())
}
fn event(attr: &str) -> bool {
    [
        "bind",
        "catch",
        "capture-bind:",
        "capture-catch:",
        "mut-bind:",
    ]
    .iter()
    .any(|prefix| {
        attr.strip_prefix(prefix).is_some_and(|name| {
            let name = name.strip_prefix(':').unwrap_or(name);
            !name.is_empty() && !name.contains(':')
        })
    })
}

pub(super) fn target(text: &str, cursor: usize) -> Option<Target<'_>> {
    let tokens = crate::lexer::scan(text);
    let word = |i: usize| &text[tokens[i].range.clone()];
    let i = tokens.iter().position(|t| t.range.contains(&cursor))?;
    let name = word(i);
    match tokens[i].kind {
        H::Tag => Some(Target::Tag(name)),
        H::Variable
            if i > 0
                && word(i - 1) == "{{"
                && matches!(
                    tokens.get(i + 1).map(|_| word(i + 1)),
                    Some("}}" | "." | "?.")
                ) =>
        {
            // Don't resolve a possible loop local, template parameter or WXS alias
            // to a page field. Prefer a missed result over the wrong scope.
            // All interpolations in the same event attribute are dynamic.
            // Tag delimiters are punctuation, unlike comparison operators.
            for j in (0..i).rev() {
                match tokens[j].kind {
                    H::Attribute if event(word(j)) => return None,
                    H::Attribute | H::Tag => break,
                    H::Punctuation if matches!(word(j), ">" | "/>") => break,
                    _ => {}
                }
            }
            for (j, t) in tokens.iter().enumerate() {
                if t.kind == H::Tag && word(j) == "template" {
                    return None;
                }
                if t.kind != H::Attribute {
                    continue;
                }
                match word(j) {
                    "wx:for" if matches!(name, "item" | "index") => return None,
                    "wx:for-item" | "wx:for-index" | "module" => {
                        let value = quoted(text, tokens.get(j + 2)?)?;
                        if value == name {
                            return None;
                        }
                    }
                    _ => {}
                }
            }
            Some(Target::Data(name))
        }
        H::String if i >= 2 && word(i - 1) == "=" && tokens[i - 2].kind == H::Attribute => {
            let attr = word(i - 2);
            let raw = quoted(text, &tokens[i])?;
            let value = raw.trim();
            let start = tokens[i].range.start + 1 + raw.len() - raw.trim_start().len();
            if !(start..start + value.len()).contains(&cursor) {
                return None;
            }
            if event(attr) && ident(value) {
                return Some(Target::Method(value));
            }
            if attr == "class" {
                let offset = cursor - start;
                let a = value[..offset]
                    .trim_end_matches(|c: char| !c.is_whitespace())
                    .len();
                let class = value[a..].split_whitespace().next()?;
                if offset < a + class.len() && !value[offset..].starts_with(char::is_whitespace) {
                    return Some(Target::Class(class));
                }
            }
            if attr == "src" && raw == value {
                let tag = (0..i).rev().find(|&j| tokens[j].kind == H::Tag)?;
                let ext = match word(tag) {
                    "include" | "import" => ".wxml",
                    "wxs" => ".wxs",
                    _ => return None,
                };
                return Some(Target::File(value, ext));
            }
            None
        }
        _ => None,
    }
}

fn quoted<'a>(text: &'a str, token: &openidea_plugin::syntax::Token) -> Option<&'a str> {
    let value = &text[token.range.clone()];
    let quote = value.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
    value.strip_prefix(quote)?.strip_suffix(quote)
}
