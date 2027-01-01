use super::Target;
use openidea_plugin::syntax::{Highlight as H, Token};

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
    if tokens.len() >= 200_000 {
        return None;
    }
    let word = |i: usize| &text[tokens[i].range.clone()];
    let i = tokens.iter().position(|t| t.range.contains(&cursor))?;
    let name = word(i);
    let quote = (tokens[i].kind == H::String)
        .then(|| class_quote(text, &tokens, i))
        .flatten();
    match tokens[i].kind {
        H::Tag => Some(Target::Tag(name)),
        H::Variable | H::Property | H::FunctionCall => {
            let mut first = i;
            while first >= 2 && matches!(word(first - 1), "." | "?.") {
                first -= 2;
            }
            if tokens[first].kind != H::Variable {
                return None;
            }
            let root = word(first);
            let open = (0..=first).rev().find(|&j| {
                matches!(word(j), "{{" | "}}") || matches!(tokens[j].kind, H::Attribute | H::Tag)
            })?;
            if word(open) != "{{" {
                return None;
            }
            let close = (i + 1..tokens.len()).find(|&j| {
                matches!(word(j), "{{" | "}}") || matches!(tokens[j].kind, H::Attribute | H::Tag)
            })?;
            // An exact trailing `|| []` is an empty collection fallback,
            // not a computed property. Other array/subscript syntax remains
            // outside the static lookup contract.
            let bracket_end = if close >= open + 5
                && word(close - 3) == "||"
                && word(close - 2) == "["
                && word(close - 1) == "]"
            {
                close - 2
            } else {
                close
            };
            let brackets = (open + 1..bracket_end).any(|j| matches!(word(j), "[" | "]"));
            let subscript = first == i
                && first == open + 3
                && close == i + 2
                && ident(word(open + 1))
                && word(i - 1) == "["
                && word(i + 1) == "]";
            if word(close) != "}}"
                || (brackets && !subscript)
                || (open + 1..close).any(|j| matches!(word(j), "=>" | "="))
            {
                return None;
            }
            // A colon after an identifier can also belong to a conditional.
            // Only a property head begins a binding, object or comma-separated entry.
            let prev = (open..first)
                .rev()
                .find(|&j| tokens[j].kind != H::Comment)?;
            let next = (first + 1..=close).find(|&j| tokens[j].kind != H::Comment)?;
            if matches!(word(prev), "{{" | "{" | ",") && word(next) == ":" {
                return None;
            }
            let mut chain: Vec<_> = (first..=i).step_by(2).map(word).collect();
            let local = page_scope(text, &tokens, open, &mut chain)?;
            if subscript && local.is_none() {
                return None;
            }
            let mut module = None;
            for (j, t) in tokens.iter().enumerate() {
                if t.kind != H::Attribute {
                    continue;
                }
                if word(j) == "module" {
                    let value = quoted(text, tokens.get(j + 2)?)?;
                    if value != root && value != chain[0] {
                        continue;
                    }
                    if local.is_some()
                        || chain[0] != root
                        || module.is_some()
                        || i > first + 2
                        || !matches!(word(first + 1), "." | "?.")
                    {
                        return None;
                    }
                    let tag = (0..j).rev().find(|&k| tokens[k].kind == H::Tag)?;
                    if word(tag) != "wxs" {
                        return None;
                    }
                    module = Some(attr(text, &tokens, tag, "src")??.0);
                }
            }
            if let Some(src) = module {
                if i == first {
                    return Some(Target::File(src, ".wxs"));
                }
                return Some(Target::Export(src, name));
            }
            if tokens[i].kind == H::FunctionCall {
                return None;
            }
            Some(local.unwrap_or(Target::Data(chain)))
        }
        H::String if quote.is_some() => {
            // Static words separated from interpolations remain navigable.
            // Never interpret fragments of "btn-{{size}}" as class names.
            let offset = cursor - tokens[i].range.start;
            let boundary = |c: char| c.is_whitespace() || Some(c) == quote;
            let start = name[..offset].trim_end_matches(|c| !boundary(c)).len();
            let word = name[start..].split(boundary).next()?;
            if (start == 0 && !name.starts_with(quote?))
                || start + word.len() == name.len()
                || offset >= start + word.len()
            {
                return None;
            }
            Some(Target::Class(word))
        }
        H::String if i >= 2 && word(i - 1) == "=" && tokens[i - 2].kind == H::Attribute => {
            let attribute = word(i - 2);
            let raw = quoted(text, &tokens[i])?;
            let value = raw.trim();
            let start = tokens[i].range.start + 1 + raw.len() - raw.trim_start().len();
            if !(start..start + value.len()).contains(&cursor) {
                return None;
            }
            if event(attribute) && ident(value) {
                return Some(Target::Method(value));
            }
            if attribute == "url" && raw == value {
                let tag = (0..i).rev().find(|&j| tokens[j].kind == H::Tag)?;
                if word(tag) != "navigator" || attr(text, &tokens, tag, "url")??.0 != value {
                    return None;
                }
                if let Some((kind, _)) = attr(text, &tokens, tag, "open-type")?
                    && !matches!(kind, "navigate" | "redirect" | "reLaunch" | "switchTab")
                {
                    return None;
                }
                if let Some((target, _)) = attr(text, &tokens, tag, "target")?
                    && target != "self"
                {
                    return None;
                }
                return Some(Target::Route(super::route_path(value, cursor - start)?));
            }
            if attribute == "is" && raw == value {
                let tag = (0..i).rev().find(|&j| tokens[j].kind == H::Tag)?;
                if word(tag) == "template" && attr(text, &tokens, tag, "is")??.0 == value {
                    return Some(Target::Template(value));
                }
            }
            if raw == value && matches!(attribute, "src" | "poster") {
                let tag = (0..i).rev().find(|&j| tokens[j].kind == H::Tag)?;
                if matches!(
                    (word(tag), attribute),
                    ("image" | "cover-image", "src") | ("video", "poster")
                ) {
                    if attr(text, &tokens, tag, attribute)??.0 != value {
                        return None;
                    }
                    return Some(Target::Image(value));
                }
                let ext = match (word(tag), attribute) {
                    ("include" | "import", "src") => ".wxml",
                    ("wxs", "src") => ".wxs",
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

// Distinguish absent from dynamic, duplicate or unfinished attributes.
fn attr<'a>(
    text: &'a str,
    tokens: &[Token],
    tag: usize,
    key: &str,
) -> Option<Option<(&'a str, usize)>> {
    let mut found = None;
    for (i, t) in tokens.iter().enumerate().skip(tag + 1) {
        let word = &text[t.range.clone()];
        if t.kind == H::Punctuation && matches!(word, ">" | "/>") {
            return Some(found);
        }
        if t.kind == H::Tag {
            return None;
        }
        if t.kind == H::Attribute && word == key {
            if found.is_some() || &text[tokens.get(i + 1)?.range.clone()] != "=" {
                return None;
            }
            let value = tokens.get(i + 2)?;
            if value.kind != H::String {
                return None;
            }
            found = Some((quoted(text, value)?, value.range.start + 1));
        }
    }
    None
}
pub(super) fn templates<'a>(
    text: &'a str,
    name: &str,
    direct: bool,
) -> Option<super::imports::Symbols<'a>> {
    let mut out = super::imports::Symbols::default();
    let tokens = crate::lexer::scan(text);
    if tokens.len() >= 200_000 {
        return None;
    }
    for (i, t) in tokens.iter().enumerate() {
        if t.kind != H::Tag || i == 0 || &text[tokens[i - 1].range.clone()] != "<" {
            continue;
        }
        match &text[t.range.clone()] {
            "template" => {
                if let Some((declared, pos)) = attr(text, &tokens, i, "name")?
                    && declared == name
                {
                    out.record(pos)?
                }
            }
            "import" if direct => out.add(attr(text, &tokens, i, "src")??.0)?,
            _ => {}
        }
    }
    Some(out)
}

// The lexer emits a separate string token on each side of an interpolation.
// Ignore JS string literals inside the expression itself.
fn class_quote(text: &str, tokens: &[Token], i: usize) -> Option<char> {
    let mut binding = false;
    for (j, t) in tokens[..i].iter().enumerate().rev() {
        let s = &text[t.range.clone()];
        match t.kind {
            H::Punctuation if s == "}}" => binding = true,
            H::Punctuation if s == "{{" && !binding => return None,
            H::Punctuation if s == "{{" => binding = false,
            H::Punctuation if matches!(s, ">" | "/>") => return None,
            H::Attribute if s == "class" => {
                let first = tokens.get(j + 2)?;
                if first.kind != H::String || &text[tokens.get(j + 1)?.range.clone()] != "=" {
                    return None;
                }
                return text[first.range.clone()]
                    .chars()
                    .next()
                    .filter(|c| matches!(c, '\'' | '"'));
            }
            H::Attribute | H::Tag => return None,
            _ => {}
        }
    }
    None
}

// Track only elements containing the binding. A sibling loop cannot shadow it.
// Inspect the entire opening tag because aliases may follow the current attribute.
fn page_scope<'a>(
    text: &'a str,
    tokens: &[Token],
    open: usize,
    chain: &mut Vec<&'a str>,
) -> Option<Option<Target<'a>>> {
    let word = |i: usize| &text[tokens[i].range.clone()];
    let mut stack: Vec<(usize, usize)> = Vec::new();
    for (tag, t) in tokens[..open].iter().enumerate() {
        if t.kind != H::Tag {
            continue;
        }
        if tag > 0 && word(tag - 1) == "</" {
            if word(stack.pop()?.0) != word(tag) {
                return None;
            }
            continue;
        }
        let end = (tag + 1..tokens.len()).find(|&j| {
            tokens[j].kind == H::Tag
                || (tokens[j].kind == H::Punctuation && matches!(word(j), ">" | "/>"))
        })?;
        if tokens[end].kind == H::Tag {
            return None;
        }
        if end > open {
            let key = word(
                (tag + 1..open)
                    .rev()
                    .find(|&j| tokens[j].kind == H::Attribute)?,
            );
            if event(key)
                || matches!(key, "module" | "wx:for-item" | "wx:for-index")
                || (key == "src" && matches!(word(tag), "import" | "include" | "wxs"))
                || (word(tag) == "template"
                    && (key == "is" || attr(text, tokens, tag, "name")?.is_some()))
            {
                return None;
            }
            // The collection is evaluated in the outer scope.
            if !matches!(key, "wx:for" | "wx:for-items") {
                stack.push((tag, end))
            }
            break;
        }
        if word(end) == ">" {
            stack.push((tag, end))
        }
    }
    // Resolve from the innermost loop outwards. Its collection belongs to
    // the enclosing scope. The same alias may be reused on a nested loop.
    for &(tag, _) in &stack {
        if word(tag) == "template" && attr(text, tokens, tag, "name")?.is_some() {
            return None;
        }
    }
    for (tag, end) in stack.into_iter().rev() {
        let mut loops = (tag + 1..end).filter(|&i| {
            tokens[i].kind == H::Attribute && matches!(word(i), "wx:for" | "wx:for-items")
        });
        let directive = loops.next();
        let item = attr(text, tokens, tag, "wx:for-item")?;
        let index = attr(text, tokens, tag, "wx:for-index")?;
        let name = item.map_or("item", |a| a.0);
        let idx = index.map_or("index", |a| a.0);
        if !ident(name) || !ident(idx) || name == idx || loops.next().is_some() {
            return None;
        }
        let root = chain[0];
        if directive.is_none() {
            if item.is_some_and(|a| a.0 == root) || index.is_some_and(|a| a.0 == root) {
                return None;
            }
            continue;
        }
        if root != name && root != idx {
            continue;
        }
        let source = loop_source(text, tokens, directive?, end)?;
        if chain.len() == 1
            && let Some((alias, pos)) = if root == name { item } else { index }
        {
            return Some(Some(Target::Local(alias, pos)));
        }
        if root == idx {
            return None;
        }
        let mut path: Vec<_> = source.split('.').map(str::trim).collect();
        if chain.len() > 1 {
            path.push(super::ELEMENT);
            path.extend_from_slice(&chain[1..]);
        }
        if path.len() > 12 {
            return None;
        }
        *chain = path;
    }
    Some(None)
}

// Only a single quoted binding containing a static member chain identifies
// a collection. Never use an arbitrary attribute value as a declaration.
fn loop_source<'a>(
    text: &'a str,
    tokens: &[Token],
    directive: usize,
    end: usize,
) -> Option<&'a str> {
    let word = |i: usize| &text[tokens[i].range.clone()];
    let last = (directive + 1..end)
        .find(|&j| tokens[j].kind == H::Attribute)
        .unwrap_or(end)
        .checked_sub(1)?;
    if last <= directive + 4
        || word(directive + 1) != "="
        || word(directive + 3) != "{{"
        || tokens[directive + 4].kind != H::Variable
    {
        return None;
    }
    let value = &text[tokens[directive + 2].range.start..tokens[last].range.end];
    let q = value.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
    let body = value
        .strip_prefix(q)?
        .strip_suffix(q)?
        .strip_prefix("{{")?
        .strip_suffix("}}")?
        .trim();
    (body.split('.').take(13).all(|s| ident(s.trim())) && body.split('.').count() <= 12)
        .then_some(body)
}
