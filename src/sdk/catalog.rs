// Shared parser for the official generated TypeScript declarations and offline index.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Deserialize, Serialize)]
pub struct Entry {
    pub signature: String,
    pub link: String,
    pub summary: String,
    pub minimum: Option<String>,
    pub deprecated: Option<String>,
}

pub fn version(value: &str) -> bool {
    let parts: Vec<_> = value.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.len() <= 6 && p.bytes().all(|b| b.is_ascii_digit()))
}

fn link(value: &str) -> bool {
    value.starts_with("https://developers.weixin.qq.com/miniprogram/dev/")
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b":/._-#".contains(&b))
}

// Keep documentation display bounded, and only retain links to official docs.
// Nothing from a project's typings is executed.
fn documentation(value: &str) -> String {
    if value.len() > 8192 {
        return String::new();
    }
    let mut out = String::new();
    let mut tail = value;
    while let Some(i) = tail.find('[') {
        out.push_str(&escaped(&tail[..i]));
        tail = &tail[i..];
        if let Some((title, rest)) = tail.strip_prefix('[').and_then(|t| t.split_once("]("))
            && let Some((url, next)) = rest.split_once(')')
            && !title.contains(['[', ']', '\n'])
        {
            if link(url) {
                out.push_str(&format!(
                    "[{}]({url})",
                    escaped(title).replace("&#46;", ".").replace("&#64;", "@")
                ));
            } else {
                out.push_str(&escaped(title));
            }
            tail = next;
        } else {
            out.push_str("\\[");
            tail = &tail[1..];
        }
    }
    // Escape HTML and raw Markdown links/images outside the validated links.
    out.push_str(&escaped(tail));
    if out.len() > 8192 {
        return String::new();
    }
    out
}

// Prevent project-controlled text from creating arbitrary Markdown links,
// images, HTML, or autolinks. Reinsert only validated official links above.
fn escaped(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars().take(1300) {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            ':' => out.push_str("&#58;"),
            '.' => out.push_str("&#46;"),
            '@' => out.push_str("&#64;"),
            '[' | ']' | '\\' | '`' | '*' | '_' | '!' | '~' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

pub(super) fn plain(value: &str, limit: usize) -> String {
    let mut tail = value;
    let mut out = String::new();
    while let Some((prefix, rest)) = tail.split_once('[') {
        out.push_str(prefix);
        if let Some((title, url)) = rest.split_once("](")
            && let Some((_, after)) = url.split_once(')')
        {
            out.push_str(title);
            tail = after;
        } else {
            tail = rest;
        }
    }
    out.push_str(tail);
    out.replace(['\r', '\n', char::from(96), '[', ']'], " ")
        .chars()
        .take(limit)
        .collect()
}

fn parse_entry(part: &str, include: &impl Fn(&str) -> bool) -> Option<(String, Entry)> {
    let (comment, declaration) = part.split_once("*/")?;
    let mut lines = comment
        .lines()
        .map(|line| line.trim().trim_start_matches('*').trim());
    let header = lines.next()?;
    let (signature, rest) = header.strip_prefix('[')?.rsplit_once("](")?;
    let url = rest.strip_suffix(')')?;
    if !link(url) || signature.len() > 512 {
        return None;
    }
    let (_, rest) = signature.split_once("wx.")?;
    let name: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if name.is_empty()
        || !include(&name)
        || !declaration
            .trim_start()
            .strip_prefix(&name)?
            .starts_with(['(', '<', ':'])
    {
        return None;
    }
    let mut minimum = None;
    let mut deprecated = None;
    let mut summary = String::new();
    let mut fenced = false;
    for line in lines {
        if line.starts_with("```") {
            fenced = !fenced;
        }
        if let Some(value) = line.strip_prefix("需要基础库：")
            && let Some(value) = value
                .trim()
                .strip_prefix('`')
                .and_then(|s| s.strip_suffix('`'))
            && version(value)
        {
            minimum = Some(value.into());
        } else if let Some(value) = line.strip_prefix("@deprecated") {
            if !fenced {
                deprecated = Some(documentation(value.trim()));
            }
        } else if summary.is_empty()
            && !line.is_empty()
            && !["在插件中使用", "需要基础库", "@", "**", "```"]
                .iter()
                .any(|prefix| line.starts_with(prefix))
        {
            summary = documentation(line);
        }
    }
    Some((
        name,
        Entry {
            signature: plain(signature, 240),
            link: url.into(),
            summary,
            minimum,
            deprecated,
        },
    ))
}

pub fn parse(source: &str, only: Option<&str>) -> BTreeMap<String, Entry> {
    parse_matching(source, |name| only.is_none_or(|filter| name == filter))
}

/// Extract only requested wx methods; one pass even for many references.
pub fn parse_matching(source: &str, include: impl Fn(&str) -> bool) -> BTreeMap<String, Entry> {
    let Some((_, mut body)) = source.split_once("\n    interface Wx {\n") else {
        return BTreeMap::new();
    };
    let mut entries = BTreeMap::new();
    // Find the interface boundary only outside documentation comments: code
    // examples can contain a line indented exactly like the closing brace.
    while let Some((before, comment)) = body.split_once("/**") {
        if before.contains("\n    }\n") || before.starts_with("    }\n") {
            break;
        }
        let Some((_, after)) = comment.split_once("*/") else {
            break;
        };
        if let Some((name, entry)) = parse_entry(comment, &include) {
            entries.entry(name).or_insert(entry);
        }
        body = after;
    }
    entries
}
