mod page_types;
use openidea_plugin::syntax::Highlight as H;

#[derive(Clone, Copy, PartialEq)]
enum Lookup {
    Strict,
    ComponentData,
    PageData,
}

struct Part<'a> {
    word: &'a str,
    pos: usize,
    end: usize,
}

// Collapse balanced groups into one item when iterating a level. A method in
// a nested helper, local object or callback cannot satisfy a top-level lookup.
struct Parts<'a>(Vec<Part<'a>>);
impl<'a> Parts<'a> {
    fn parse(source: &'a str) -> Option<Self> {
        let tokens = crate::lexer::script_tokens(source);
        if tokens.len() >= 200_000 || !source[tokens.last()?.range.end..].trim().is_empty() {
            return None;
        }
        let mut parts: Vec<Part> = Vec::new();
        let mut stack = Vec::new();
        for token in tokens {
            if token.kind == H::Comment {
                continue;
            }
            let word = &source[token.range.clone()];
            let i = parts.len();
            match word {
                "(" | "{" | "[" => stack.push(i),
                ")" | "}" | "]" => {
                    let start = stack.pop()?;
                    if !matches!(
                        (parts[start].word, word),
                        ("(", ")") | ("{", "}") | ("[", "]")
                    ) {
                        return None;
                    }
                    parts[start].end = i;
                }
                _ => {}
            }
            parts.push(Part {
                word,
                pos: token.range.start,
                end: i,
            })
        }
        stack.is_empty().then_some(Self(parts))
    }
    fn level(&self, mut i: usize, end: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::from_fn(move || {
            if i >= end {
                return None;
            }
            let j = i;
            i = self.0[j].end + 1;
            Some(j)
        })
    }
    fn word(&self, i: usize) -> &'a str {
        self.0.get(i).map_or("", |p| p.word)
    }
    fn member(&self, object: usize, name: &str) -> Result<Option<usize>, ()> {
        self.lookup(object, name, Lookup::Strict)
    }
    fn lookup(&self, object: usize, name: &str, data: Lookup) -> Result<Option<usize>, ()> {
        let mut result = None;
        let mut spread = false;
        let mut overridden = false;
        let mut first = true;
        for i in self.level(object + 1, self.0[object].end) {
            let word = self.word(i);
            if first {
                // A later explicit field overrides all preceding spreads.
                // An absent field may still be supplied by a spread.
                if data != Lookup::Strict && word == "..." {
                    if result.is_some() {
                        if data != Lookup::PageData {
                            return Err(());
                        }
                        overridden = true;
                    }
                    spread = true;
                    first = false;
                    continue;
                }
                if matches!(word, "..." | "[") || word.contains('\\') {
                    return Err(());
                }
                if matches!(word, "get" | "set")
                    && !matches!(self.word(i + 1), "(" | ":" | "," | "}")
                {
                    return Err(());
                }
                // Count generator keys when checking for duplicates, including
                // async generators. A generator itself is not a static handler.
                if word == "*" {
                    continue;
                }
                if word == "async" && !matches!(self.word(i + 1), "(" | ":") {
                    continue;
                }
                let key = if word.starts_with(['\'', '"']) {
                    let quote = word.chars().next().ok_or(())?;
                    word[1..].strip_suffix(quote).ok_or(())?
                } else {
                    word
                };
                if key == name && result.replace(i).is_some() {
                    return Err(());
                }
            }
            first = word == ",";
        }
        if spread && result.is_none() && data != Lookup::PageData {
            return Err(());
        }
        Ok(if overridden { None } else { result })
    }
    fn object(&self, root: usize, key: &str) -> Result<Option<usize>, ()> {
        let Some(i) = self.member(root, key)? else {
            return Ok(None);
        };
        if self.word(i + 1) != ":" || self.word(i + 2) != "{" {
            return Err(());
        }
        if !matches!(self.word(self.0[i + 2].end + 1), "," | "}") {
            return Err(());
        }
        Ok(Some(i + 2))
    }
    fn field(&self, root: usize, key: &str, name: &str) -> Result<Option<usize>, ()> {
        let Some(obj) = self.object(root, key)? else {
            return Ok(None);
        };
        self.lookup(
            obj,
            name,
            if key == "data" {
                Lookup::ComponentData
            } else {
                Lookup::Strict
            },
        )
    }
    fn literal_field(&self, mut key: usize, fields: &[&str]) -> Option<usize> {
        for field in fields {
            if self.word(key + 1) != ":"
                || self.word(key + 2) != "{"
                || !matches!(self.word(self.0[key + 2].end + 1), "," | "}")
            {
                return None;
            }
            key = self.member(key + 2, field).ok()??;
        }
        (self.word(key + 1) == ":").then_some(key)
    }
    fn callable(&self, i: usize) -> bool {
        if i > 0 && self.word(i - 1) == "*" {
            return false;
        }
        let mut j = i + 1;
        let assigned = self.word(j) == ":";
        if assigned {
            j += 1;
            if self.word(j) == "async" {
                j += 1
            }
            if self.word(j) == "function" {
                j += 1;
                if self.word(j) != "(" {
                    j += 1
                }
            } else {
                if self.word(j) == "(" {
                    j = self.0[j].end
                }
                return self.word(j + 1) == "=>";
            }
        }
        if self.word(j) != "(" {
            return false;
        }
        let after = self.0[j].end + 1;
        let body = if self.word(after) == ":" {
            after + 2
        } else {
            after
        };
        // A call, property access or operator after a function body changes
        // the assigned value. Only accept a complete property definition.
        self.word(body) == "{" && matches!(self.word(self.0[body].end + 1), "," | "}")
    }
}

// Recognize the named page factory convention only on a registered page.
// Do not follow import aliases or execute arbitrary wrappers.
fn page_factory_import(parts: &Parts<'_>) -> Option<usize> {
    let mut imports = parts.level(0, parts.0.len()).filter(|&i| {
        parts.word(i) == "import"
            && parts.word(i + 1) == "{"
            && parts.word(i + 2) == "createPage"
            && parts.word(i + 3) == "}"
            && parts.word(i + 4) == "from"
            && matches!(parts.word(i + 5).as_bytes().first(), Some(b'\'' | b'"'))
            && parts
                .word(i + 5)
                .trim_matches(['\'', '"'])
                .ends_with("/create-page")
    });
    let end = imports.next()? + 5;
    imports.next().is_none().then_some(end)
}
pub(super) enum Definition<'a> {
    Here(usize),
    Import {
        module: &'a str,
        name: &'a str,
        skip: usize,
        component_contract: bool,
    },
}
pub(super) fn imported_field(
    source: &str,
    name: &str,
    chain: &[&str],
    component: bool,
) -> Option<usize> {
    match Parts::parse(source)?.shape_field(name, chain, source, true, component)? {
        Definition::Here(i) => Some(i),
        Definition::Import { .. } => None,
    }
}
pub(super) fn find<'a>(
    source: &'a str,
    chain: &[&str],
    method: bool,
    typescript: bool,
    registered: impl FnOnce() -> bool,
) -> Option<Definition<'a>> {
    let name = *chain.first()?;
    let parts = Parts::parse(source)?;
    let factory = source
        .contains("createPage")
        .then(|| page_factory_import(&parts))
        .flatten();
    let mut calls = parts.level(0, parts.0.len()).filter(|&i| {
        (matches!(parts.word(i), "Page" | "Component")
            || (parts.word(i) == "createPage" && factory.is_some_and(|end| end < i)))
            && (i == 0
                || !matches!(
                    parts.word(i - 1),
                    "." | "?." | "new" | "function" | "=>" | "return" | "="
                ))
            && matches!(parts.word(i + 1), "(" | "<")
    });
    let call = calls.next()?;
    if calls.next().is_some() {
        return None;
    }
    if parts.word(call) == "createPage" {
        // Accept a standalone statement after a terminator or a newline
        // following the import or a simple initializer, never an if guard.
        let prev = call.checked_sub(1)?;
        let line_break = source[parts.0[prev].pos + parts.word(prev).len()..parts.0[call].pos]
            .contains(['\n', '\r']);
        let initializer = line_break
            && parts.word(prev) == ")"
            && parts.level(0, call).last().is_some_and(|open| {
                open >= 4
                    && parts.word(open) == "("
                    && parts.word(open - 2) == "="
                    && matches!(parts.word(open - 4), "const" | "let" | "var")
            });
        if !(matches!(parts.word(prev), ";" | "}")
            || (Some(prev) == factory && line_break)
            || initializer)
            || !registered()
        {
            return None;
        }
    }
    let mut open = call + 1;
    if parts.word(open) == "<" {
        // Simple TypeScript type arguments, e.g. Page<State, Actions>(…).
        open += 1;
        while !parts.word(open).is_empty()
            && parts
                .word(open)
                .chars()
                .all(|c| c.is_alphanumeric() || "_$., ".contains(c))
        {
            open += 1
        }
        if parts.word(open) != ">" {
            return None;
        }
        open += 1;
    }
    let root = open + 1;
    if parts.word(open) != "(" || parts.word(root) != "{" {
        return None;
    }
    let tail = parts.0[root].end + 1;
    if parts.word(tail) != ")" && !(parts.word(tail) == "," && parts.word(tail + 1) == ")") {
        return None;
    }
    if parts.word(call) == "createPage" {
        let after = tail + 1 + usize::from(parts.word(tail) == ",");
        if !matches!(parts.word(after), "" | ";") {
            return None;
        }
    }
    let component = parts.word(call) == "Component";
    let key = if method {
        let object = if component {
            parts.object(root, "methods").ok()??
        } else {
            root
        };
        let i = parts.member(object, name).ok()??;
        if !parts.callable(i) {
            return None;
        }
        i
    } else {
        let data = if component {
            parts.field(root, "data", name).ok()?
        } else {
            let object = parts.object(root, "data").ok()??;
            parts.lookup(object, name, Lookup::PageData).ok()?
        };
        if chain.contains(&super::ELEMENT) {
            if !typescript || component {
                return None;
            }
            return parts.page_field(call, chain, source);
        }
        let prop = if component {
            parts.field(root, "properties", name).ok()?
        } else {
            None
        };
        let i = match (data, prop) {
            (None, None) if !component && typescript => {
                return parts.page_field(call, chain, source);
            }
            (Some(i), None) => i,
            (None, Some(i)) if chain.len() == 1 => i,
            (None, Some(i)) if typescript => {
                return parts.component_property_field(root, i, chain, source);
            }
            _ => return None,
        };
        if component
            && typescript
            && chain.len() > 1
            && parts.word(i + 2) == "{"
            && parts.word(parts.0[i + 2].end + 1) == "as"
        {
            return parts.component_data_field(i, chain, source);
        }
        // A component property descriptor is metadata, never API data.
        parts.literal_field(i, &chain[1..])?
    };
    Some(Definition::Here(parts.key_pos(key)))
}

// Only unshadowed direct calls to the WXS loader with one literal argument.
pub(super) fn require(source: &str, cursor: usize) -> Option<&str> {
    let parts = Parts::parse(source)?;
    let mut result = None;
    for (i, t) in parts.0.iter().enumerate() {
        if t.word != "require" {
            continue;
        }
        if (i > 0 && matches!(parts.word(i - 1), "." | "?." | "function" | "new"))
            || parts.word(i + 1) != "("
        {
            return None;
        }
        let arg = parts.0.get(i + 2)?;
        if !(arg.pos..arg.pos + arg.word.len()).contains(&cursor) {
            continue;
        }
        if parts.word(i + 3) != ")" {
            return None;
        }
        let quote = arg
            .word
            .chars()
            .next()
            .filter(|c| matches!(c, '\'' | '"'))?;
        let path = arg.word[1..].strip_suffix(quote)?;
        if !path.starts_with("./") && !path.starts_with("../") {
            return None;
        }
        result = Some(path)
    }
    result
}

// WXS bindings refer to exported keys. Never follow an arbitrary expression
// or a local identifier that happens to have the same name.
pub(super) fn export(source: &str, name: &str) -> Option<usize> {
    let parts = Parts::parse(source)?;
    let mut uses = parts
        .0
        .iter()
        .enumerate()
        .filter(|(_, t)| t.word == "module");
    let (i, _) = uses.next()?;
    if uses.next().is_some()
        || !parts.level(0, parts.0.len()).any(|j| j == i)
        || (i != 0 && !matches!(parts.word(i - 1), ";" | "}"))
        || parts.word(i + 1) != "."
        || parts.word(i + 2) != "exports"
        || parts.word(i + 3) != "="
        || parts.word(i + 4) != "{"
        || !matches!(parts.word(parts.0[i + 4].end + 1), "" | ";")
    {
        return None;
    }
    let key = parts.member(i + 4, name).ok()??;
    if parts.word(key + 1) != ":" {
        return None;
    }
    Some(parts.0[key].pos + usize::from(parts.word(key).starts_with(['\'', '"'])))
}

// Leave general JS/TS navigation to the IDE. Only direct calls on the wx
// global with a single literal options object can name a page here.
pub(super) fn route(source: &str, cursor: usize) -> Option<&str> {
    if !source.contains("wx") || !source.contains("url") {
        return None;
    }
    let parts = Parts::parse(source)?;
    let mut hit = None;
    for (i, t) in parts.0.iter().enumerate() {
        if t.word != "wx" {
            continue;
        }
        let prev = i.checked_sub(1).map_or("", |j| parts.word(j));
        let next = parts.word(i + 1);
        if matches!(prev, "." | "?." | "new") || next == "?." {
            continue;
        }
        if next != "." {
            // Simple reads cannot introduce a local wx binding. A parameter,
            // import, declaration or write can, so skip uncertain cases.
            if prev == "typeof"
                || (prev == "{" && next == ":")
                || (prev == "=" && matches!(next, ";" | "," | ""))
            {
                continue;
            }
            return None;
        }
        if matches!(
            parts.word(i + 2),
            "navigateTo" | "redirectTo" | "switchTab" | "reLaunch"
        ) && parts.word(i + 3) == "="
        {
            return None;
        }
        if !matches!(
            parts.word(i + 2),
            "navigateTo" | "redirectTo" | "switchTab" | "reLaunch"
        ) || parts.word(i + 3) != "("
            || parts.word(i + 4) != "{"
        {
            continue;
        }
        let object = i + 4;
        let end = parts.0[object].end;
        if cursor <= t.pos || cursor >= parts.0[end].pos {
            continue;
        }
        if parts.word(end + 1) != ")" && !(parts.word(end + 1) == "," && parts.word(end + 2) == ")")
        {
            continue;
        }
        let Some(key) = parts.member(object, "url").ok()? else {
            continue;
        };
        if parts.word(key + 1) != ":" || !matches!(parts.word(key + 3), "," | "}") {
            continue;
        }
        let value = parts.0.get(key + 2)?;
        let Some(quote) = value
            .word
            .chars()
            .next()
            .filter(|c| matches!(c, '\'' | '"'))
        else {
            continue;
        };
        let url = value.word[1..].strip_suffix(quote)?;
        if let Some(offset) = cursor.checked_sub(value.pos + 1)
            && let Some(path) = super::route_path(url, offset)
        {
            hit = Some(path)
        }
    }
    hit
}
