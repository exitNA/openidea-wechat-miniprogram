mod catalog;
use openidea_plugin::{
    Diagnostic, Error, FileKind, Position, Project, Range, Severity,
    diagnostics::DiagnosticsProvider,
    host,
    hover::{Hover, HoverProvider},
    providers::Document,
    syntax::Highlight as H,
    text,
};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

const BUNDLED_VERSION: &str = "5.3.2";
const MAX_SOURCE: usize = 1024 * 1024;
const MAX_TYPINGS: usize = 4 * 1024 * 1024;
static BUNDLED: LazyLock<BTreeMap<String, catalog::Entry>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("index.json")).expect("generated WeChat SDK index")
});

fn read(project: &Project, path: &str, limit: usize) -> Result<Option<String>, Error> {
    let stat = match project.stat(path) {
        Ok(stat) => stat,
        Err(Error::NotFound(_)) => return Ok(None),
        Err(error) => return Err(error),
    };
    if stat.kind != FileKind::File || stat.size > limit as u64 {
        return Ok(None);
    }
    let source = project.read_file(path)?;
    Ok((source.len() <= limit).then_some(source))
}

#[derive(Deserialize)]
struct Package {
    name: String,
    version: String,
}

fn installed_source(doc: &Document) -> Option<(String, Option<String>)> {
    let project = host::project_of(&doc.path)?;
    let root = project.root().ok()?;
    let root = root.trim_end_matches('/');
    let mut dir = doc.path.rsplit_once('/')?.0;
    let rel = dir.strip_prefix(root)?;
    if !rel.is_empty()
        && (!rel.starts_with('/')
            || rel[1..]
                .split('/')
                .any(|p| p.is_empty() || p.starts_with('.') || p.contains(['\\', ':'])))
    {
        return None;
    }
    // Search only conventional package locations, nearest first, stopping at project root.
    for _ in 0..16 {
        let prefix = format!("{dir}/node_modules/miniprogram-api-typings");
        if let Some(raw) = read(&project, &format!("{prefix}/package.json"), 16 * 1024).ok()? {
            let package: Package = serde_json::from_str(&raw).ok()?;
            if package.name != "miniprogram-api-typings" || !catalog::version(&package.version) {
                return None;
            }
            let source = read(
                &project,
                &format!("{prefix}/types/wx/lib.wx.api.d.ts"),
                MAX_TYPINGS,
            )
            .ok()
            .flatten();
            return Some((package.version, source));
        }
        if dir == root {
            break;
        }
        dir = dir.rsplit_once('/')?.0;
    }
    None
}

// An escaped binding can name wx without having a literal wx token. Decode
// only the contiguous identifier around the escape, not unrelated escapes.
fn escaped_wx(source: &str, at: usize) -> bool {
    let mut start = at;
    while let Some(ch) = source[..start].chars().next_back()
        && (ch.is_alphanumeric() || matches!(ch, '_' | '$'))
    {
        start -= ch.len_utf8();
    }
    let mut tail = &source[start..];
    let mut decoded = String::new();
    while let Some(ch) = tail.chars().next() {
        if ch.is_alphanumeric() || matches!(ch, '_' | '$') {
            decoded.push(ch);
            tail = &tail[ch.len_utf8()..];
        } else if let Some(rest) = tail.strip_prefix("\\u") {
            let (hex, next) = if let Some(rest) = rest.strip_prefix('{') {
                let Some((hex, next)) = rest.split_once('}') else {
                    return false;
                };
                (hex, next)
            } else {
                let Some(hex) = rest.get(..4) else {
                    return false;
                };
                (hex, &rest[4..])
            };
            if hex.is_empty() || hex.len() > 6 {
                return false;
            }
            let Some(ch) = u32::from_str_radix(hex, 16).ok().and_then(char::from_u32) else {
                return false;
            };
            decoded.push(ch);
            tail = next;
        } else {
            break;
        }
        if decoded.len() > 2 {
            return false;
        }
    }
    decoded == "wx"
}

fn assignment(word: &str) -> bool {
    matches!(
        word,
        "=" | "+="
            | "-="
            | "*="
            | "/="
            | "%="
            | "**="
            | "<<="
            | ">>="
            | ">>>="
            | "&="
            | "|="
            | "^="
            | "&&="
            | "||="
            | "??="
    )
}

fn mutation(word: &str) -> bool {
    assignment(word) || matches!(word, "++" | "--")
}

// Recognize declaration/assignment contexts without treating ordinary reads
// (typeof wx, return wx, or passing wx to a function) as local bindings.
fn shadowed(source: &str, tokens: &[openidea_plugin::syntax::Token]) -> bool {
    let word = |i: usize| tokens.get(i).map_or("", |t| &source[t.range.clone()]);
    let previous = |i: usize| i.checked_sub(1).map_or("", word);
    let mut parents = vec![None; tokens.len()];
    let mut ends = vec![None; tokens.len()];
    let mut stack = Vec::new();
    for (i, parent) in parents.iter_mut().enumerate() {
        *parent = stack.last().copied();
        match word(i) {
            "(" | "[" | "{" => stack.push(i),
            ")" | "]" | "}" => {
                if let Some(open) = stack.pop()
                    && matches!((word(open), word(i)), ("(", ")") | ("[", "]") | ("{", "}"))
                {
                    ends[open] = Some(i);
                }
            }
            _ => {}
        }
    }
    for (i, token) in tokens.iter().enumerate() {
        if token.kind == H::Operator && word(i) == "\\" && escaped_wx(source, token.range.start) {
            return true;
        }
        if word(i) != "wx" || matches!(previous(i), "." | "?.") {
            continue;
        }
        let next = word(i + 1);
        if matches!(
            previous(i),
            "const"
                | "let"
                | "var"
                | "function"
                | "class"
                | "import"
                | "as"
                | "namespace"
                | "enum"
                | "++"
                | "--"
        ) || mutation(next)
            || next == "=>"
            || (next == "!" && mutation(word(i + 2)))
        {
            return true;
        }
        if previous(i) == "*" && i.checked_sub(2).is_some_and(|j| word(j) == "function") {
            return true;
        }
        // Recognize an uninitialized binding in a comma-separated declaration.
        if previous(i) == "," && matches!(next, "" | ";" | "," | ":") {
            for j in (i.saturating_sub(256)..i)
                .rev()
                .filter(|&j| parents[j] == parents[i])
            {
                if matches!(word(j), ";" | "return" | "throw") {
                    break;
                }
                if matches!(word(j), "var" | "let" | "const") {
                    return true;
                }
            }
        }
        if matches!(next, "." | "?.") {
            continue;
        }
        if matches!(previous(i), "typeof" | "return" | "void" | "throw" | "=") {
            continue;
        }
        // The source name of a renamed import is not a local binding.
        if next == "as"
            && parents[i].is_some_and(|open| {
                word(open) == "{" && ends[open].is_some_and(|end| word(end + 1) == "from")
            })
        {
            continue;
        }
        // An explicitly named object/destructuring key does not bind wx.
        if next == ":" && parents[i].is_some_and(|open| word(open) == "{") {
            continue;
        }
        let mut ancestor = parents[i];
        let mut depth = 0;
        while let Some(open) = ancestor {
            depth += 1;
            if depth > 64 {
                return true;
            }
            let before = previous(open);
            let after = ends[open].map_or("", |end| word(end + 1));
            if matches!(word(open), "{" | "[") {
                if matches!(before, "const" | "let" | "var" | "import")
                    || assignment(after)
                    || matches!(after, "of" | "in")
                {
                    return true;
                }
                // A named import after the default import: import x, { wx } ...
                if word(open) == "{" && after == "from" {
                    return true;
                }
            } else if word(open) == "(" {
                let for_header = |group: usize| {
                    previous(group) == "for"
                        || (previous(group) == "await"
                            && group.checked_sub(2).is_some_and(|j| word(j) == "for"))
                };
                let iteration_target = (for_header(open) && matches!(next, "of" | "in"))
                    || (matches!(after, "of" | "in") && parents[open].is_some_and(for_header));
                let declaration = matches!(before, "function" | "catch")
                    || open.checked_sub(2).is_some_and(|j| word(j) == "function");
                let parameter_group = matches!(after, "=>" | "{" | ":")
                    && !matches!(before, "if" | "while" | "for" | "switch" | "with");
                if declaration
                    || parameter_group
                    || mutation(after)
                    || matches!(before, "++" | "--")
                    || iteration_target
                {
                    return true;
                }
                // The nearest ordinary invocation is a value-read context.
                if !before.is_empty()
                    && !matches!(
                        before,
                        "(" | "[" | "{" | "=" | "," | "return" | "typeof" | "void" | "!" | "?"
                    )
                {
                    break;
                }
            }
            ancestor = parents[open];
        }
    }
    false
}

fn sdk_document(doc: &Document) -> bool {
    matches!(
        (
            doc.language.as_str(),
            doc.path.rsplit_once('.').map(|p| p.1)
        ),
        ("javascript", Some("js")) | ("typescript", Some("ts"))
    )
}

fn api_references(source: &str) -> Option<Vec<(&str, std::ops::Range<usize>)>> {
    if source.len() > MAX_SOURCE {
        return None;
    }
    let tokens: Vec<_> = crate::lexer::js_script_tokens(source)?
        .into_iter()
        .filter(|t| t.kind != H::Comment)
        .collect();
    if tokens.len() >= 200_000 {
        return None;
    }
    let word = |i| {
        tokens
            .get(i)
            .map_or("", |t: &openidea_plugin::syntax::Token| {
                &source[t.range.clone()]
            })
    };
    let member = |i: usize| i >= 1 && matches!(word(i - 1), "." | "?.");
    let refs: Vec<_> = (2..tokens.len())
        .filter_map(|i| {
            if !member(i) || word(i - 2) != "wx" || member(i - 2) {
                return None;
            }
            let name = word(i);
            if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                return None;
            }
            Some((name, tokens[i].range.clone()))
        })
        .collect();
    if !refs.is_empty() && shadowed(source, &tokens) {
        return None;
    }
    Some(refs)
}

fn api_at(source: &str, cursor: usize) -> Option<(&str, std::ops::Range<usize>)> {
    api_references(source)?
        .into_iter()
        .find(|(_, range)| range.contains(&cursor))
}

impl HoverProvider for crate::Wechat {
    fn hover(&mut self, doc: &Document, at: Position) -> Option<Hover> {
        if !sdk_document(doc) {
            return None;
        }
        let cursor = text::offset(&doc.text, at)?;
        if text::position(&doc.text, cursor) != at {
            return None;
        }
        let (name, range) = api_at(&doc.text, cursor)?;
        let installed = installed_source(doc).map(|(version, source)| {
            (
                version,
                source.and_then(|source| catalog::parse(&source, Some(name)).remove(name)),
            )
        });
        let (entry, origin) = match &installed {
            Some((v, Some(entry))) => (
                entry,
                format!("项目 SDK / Project SDK: miniprogram-api-typings {v}"),
            ),
            Some((v, None)) => (
                BUNDLED.get(name)?,
                format!(
                    "内置 SDK / Bundled SDK: miniprogram-api-typings {BUNDLED_VERSION}；项目 {v} 中未核实此 API"
                ),
            ),
            None => (
                BUNDLED.get(name)?,
                format!(
                    "内置 SDK / Bundled SDK: miniprogram-api-typings {BUNDLED_VERSION}（未核实项目版本 / Project version unverified）"
                ),
            ),
        };
        let base = entry.minimum.as_deref().unwrap_or("未注明 / Not specified");
        let mut markdown = format!(
            "**wx.{name}**\n\n`{}`\n\n{}\n\n最低基础库 / Minimum base library: **{base}**",
            entry.signature, entry.summary
        );
        if let Some(deprecated) = &entry.deprecated {
            markdown.push_str(&format!("\n\n⚠ **已废弃 / Deprecated**: {deprecated}"));
        }
        markdown.push_str(&format!(
            "\n\n[微信官方文档 / Official documentation]({})\n\n{origin}",
            entry.link
        ));
        Some(Hover::new(markdown).range(Range {
            start: text::position(&doc.text, range.start),
            end: text::position(&doc.text, range.end),
        }))
    }
}

// Report the host's ordinary yellow Warning, without an LSP Deprecated tag:
// this is an advisory, not a claim that an API has been removed or disabled.
impl DiagnosticsProvider for crate::Wechat {
    fn diagnostics(&mut self, doc: &Document) -> Vec<Diagnostic> {
        if !sdk_document(doc) {
            return vec![];
        }
        let Some(refs) = api_references(&doc.text) else {
            return vec![];
        };
        if refs.is_empty() {
            return vec![];
        }
        let names: BTreeSet<_> = refs.iter().map(|(name, _)| *name).collect();
        let installed = installed_source(doc);
        let local = installed
            .as_ref()
            .and_then(|(_, source)| source.as_ref())
            .map(|source| catalog::parse_matching(source, |name| names.contains(name)));
        let (entries, origin) = match (&installed, &local) {
            (Some((version, _)), Some(entries)) => {
                (entries, format!("SDK {version}（项目 / Project）"))
            }
            (Some((version, _)), None) => (
                &*BUNDLED,
                format!(
                    "SDK {BUNDLED_VERSION}（内置 / Bundled；项目 {version} 未核实 / Project unverified）"
                ),
            ),
            _ => (
                &*BUNDLED,
                format!(
                    "SDK {BUNDLED_VERSION}（内置 / Bundled；项目版本未核实 / Project version unverified）"
                ),
            ),
        };
        // Format each API's advisory once even when a file uses it many times.
        let messages: BTreeMap<_, _> = names
            .into_iter()
            .filter_map(|name| {
                let deprecated = entries.get(name)?.deprecated.as_ref()?;
                let official = catalog::plain(deprecated, 1000)
                    .replace("&#46;", ".")
                    .replace("&#64;", "@")
                    .replace("&#58;", ":")
                    .replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .replace("&amp;", "&");
                let mut message = format!(
                    "wx.{name} 已废弃（不代表已移除） / Deprecated (not necessarily removed)."
                );
                if !official.is_empty() {
                    message.push('\n');
                    message.push_str(&official);
                }
                message.push('\n');
                message.push_str(&origin);
                Some((name, message))
            })
            .collect();
        let mut out = Vec::new();
        let mut byte = 0;
        let mut position = Position::new(0, 0);
        for (name, range) in refs {
            let Some(message) = messages.get(name) else {
                continue;
            };
            // References are yielded in source order. Translate only the
            // intervening text once, never the entire prefix for each range.
            let skipped = &doc.text[byte..range.start];
            let delta = text::position(skipped, skipped.len());
            position.line += delta.line;
            position.character = if delta.line == 0 {
                position.character + delta.character
            } else {
                delta.character
            };
            let start = position;
            position.character += name.len() as u32; // API names are ASCII
            byte = range.end;
            out.push(
                Diagnostic::new(
                    Range {
                        start,
                        end: position,
                    },
                    Severity::Warning,
                    message.clone(),
                )
                .code("wechat-sdk-deprecated"),
            );
            if out.len() == 5000 {
                break;
            }
        }
        out
    }
}
