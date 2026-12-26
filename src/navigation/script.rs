use openidea_plugin::syntax::Highlight as H;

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
        let mut result = None;
        let mut first = true;
        for i in self.level(object + 1, self.0[object].end) {
            let word = self.word(i);
            if first {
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
        Ok(result)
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
        self.member(obj, name)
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

pub(super) fn find(source: &str, name: &str, method: bool) -> Option<usize> {
    let parts = Parts::parse(source)?;
    let mut calls = parts.level(0, parts.0.len()).filter(|&i| {
        matches!(parts.word(i), "Page" | "Component")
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
        let data = parts.field(root, "data", name).ok()?;
        let prop = if component {
            parts.field(root, "properties", name).ok()?
        } else {
            None
        };
        let i = match (data, prop) {
            (Some(i), None) | (None, Some(i)) => i,
            _ => return None,
        };
        if parts.word(i + 1) != ":" {
            return None;
        }
        i
    };
    Some(parts.0[key].pos + usize::from(parts.word(key).starts_with(['\'', '"'])))
}
