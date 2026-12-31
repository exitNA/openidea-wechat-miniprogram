// A page's declared data contract can provide a source location even when
// its runtime values arrive through a snapshot. Never execute the spread.
use super::{Definition, Parts};

impl<'a> Parts<'a> {
    fn local_shape(&self, name: &str, exported: bool) -> Option<usize> {
        let mut definitions = self.level(0, self.0.len()).filter(|&i| {
            matches!(self.word(i), "type" | "interface" | "class" | "enum")
                && self.word(i + 1) == name
        });
        let i = definitions.next()?;
        if definitions.next().is_some() || (exported && (i == 0 || self.word(i - 1) != "export")) {
            return None;
        }
        let mut body = i + 2;
        match self.word(i) {
            "interface" => {
                // Only own fields. A list of named bases cannot introduce
                // a second own declaration, but is not searched for keys.
                if self.word(body) == "extends" {
                    body += 1;
                    while !self.word(body).is_empty()
                        && self
                            .word(body)
                            .chars()
                            .all(|c| c.is_alphanumeric() || "_$.,".contains(c))
                    {
                        body += 1;
                    }
                }
            }
            "type" if self.word(body) == "=" => {
                body += 1;
                if self.word(body) != "{"
                    || matches!(self.word(self.0[body].end + 1), "|" | "&" | "[" | "extends")
                {
                    return None;
                }
            }
            _ => return None,
        }
        (self.word(body) == "{").then_some(body)
    }

    fn newline_after(&self, index: usize, source: &str) -> bool {
        let end = self.0[index].pos + self.word(index).len();
        self.0
            .get(index + 1)
            .is_some_and(|next| source[end..next.pos].contains(['\n', '\r']))
    }

    fn declared_field(&self, body: usize, name: &str, source: &str) -> Option<(usize, usize)> {
        let mut found = None;
        let mut start = true;
        let mut angles = 0u32;
        let mut prev = body;
        for i in self.level(body + 1, self.0[body].end) {
            let word = self.word(i);
            // A conditional type can have a newline after '?'. Its true
            // branch is not a property even when followed by a colon.
            let line_break = self.newline_after(prev, source)
                && !matches!(
                    self.word(prev),
                    "?" | ":"
                        | "|"
                        | "&"
                        | "."
                        | "extends"
                        | "readonly"
                        | "keyof"
                        | "typeof"
                        | "=>"
                );
            prev = self.0[i].end;
            if word == "<" {
                angles += 1;
            }
            if matches!(word, ">" | ">>" | ">>>") {
                angles = angles.checked_sub(word.len() as u32)?;
            }
            if angles > 0 {
                continue;
            }
            if matches!(word, ";" | ",") {
                start = true;
                continue;
            }
            if !start && !line_break {
                continue;
            }
            start = false;
            let key = i + usize::from(word == "readonly" && !matches!(self.word(i + 1), ":" | "?"));
            if self.word(key) == "[" && matches!(self.word(self.0[key].end + 1), ":" | "?") {
                return None;
            }
            let text = self.word(key);
            if text.contains('\\') {
                return None;
            }
            if text.trim_matches(['\'', '"']) != name {
                continue;
            }
            let colon = key + 1 + usize::from(self.word(key + 1) == "?");
            if self.word(colon) != ":" || found.is_some() {
                return None;
            }
            found = Some((key, colon + 1));
        }
        if angles != 0 {
            return None;
        }
        found
    }

    pub(super) fn key_pos(&self, key: usize) -> usize {
        self.0[key].pos + usize::from(self.word(key).starts_with(['\'', '"']))
    }

    pub(super) fn page_field(
        &self,
        call: usize,
        chain: &[&str],
        source: &str,
    ) -> Option<Definition<'a>> {
        if self.word(call + 1) != "<"
            || !matches!(self.word(call + 3), "," | ">")
            || chain.len() > 12
        {
            return None;
        }
        let name = self.0[call + 2].word;
        self.shape_field(name, chain, source, false)
    }

    // A type may be the page itself or a nested property. Resolve at most
    // one explicit module boundary, never a transitive barrel or value import.
    fn type_module(&self, name: &str) -> Option<Option<&'a str>> {
        let mut import = None;
        for i in self
            .level(0, self.0.len())
            .filter(|&i| self.word(i) == "import")
        {
            let types = self.word(i + 1) == "type";
            let group = i + 1 + usize::from(types);
            if self.word(group) != "{" {
                continue;
            }
            let end = self.0[group].end;
            for key in self.level(group + 1, end).filter(|&k| self.word(k) == name) {
                if self.word(key - 1) == "as"
                    || !matches!(self.word(key + 1), "," | "}")
                    || (!types && self.word(key - 1) != "type")
                    || self.word(end + 1) != "from"
                    || import.is_some()
                {
                    return None;
                }
                let raw = self.0.get(end + 2)?.word;
                let q = raw.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
                import = Some(raw[1..].strip_suffix(q)?);
            }
        }
        if let Some(module) = import {
            if self.level(0, self.0.len()).any(|i| {
                matches!(self.word(i), "interface" | "type" | "class" | "enum")
                    && self.word(i + 1) == name
            }) {
                return None;
            }
            return Some(Some(module));
        }
        Some(None)
    }

    pub(super) fn shape_field(
        &self,
        name: &'a str,
        chain: &[&str],
        source: &str,
        exported: bool,
    ) -> Option<Definition<'a>> {
        if let Some(module) = self.type_module(name)? {
            return Some(Definition::Import {
                module,
                name,
                skip: 0,
            });
        }
        let mut body = self.local_shape(name, exported)?;
        let mut steps = chain.iter().peekable();
        while let Some(name) = steps.next() {
            let (key, ty) = self.declared_field(body, name, source)?;
            if steps.peek().is_none() {
                return Some(Definition::Here(self.key_pos(key)));
            }
            let part = self.0.get(ty)?;
            let mut next = part.end + 1;
            if steps.next_if_eq(&&super::super::ELEMENT).is_some() {
                if self.word(next) != "[" || self.0[next].end != next + 1 {
                    return None;
                }
                next += 2;
            }
            let next_key = next + usize::from(self.word(next) == "readonly");
            let next_member = self.newline_after(next - 1, source)
                && (matches!(self.word(next_key + 1), ":")
                    || (self.word(next_key + 1) == "?" && self.word(next_key + 2) == ":"));
            if !matches!(self.word(next), ";" | "," | "}") && !next_member {
                return None;
            }
            body = if part.word == "{" {
                ty
            } else {
                if let Some(module) = self.type_module(part.word)? {
                    return Some(Definition::Import {
                        module,
                        name: part.word,
                        skip: chain.len() - steps.len(),
                    });
                }
                self.local_shape(part.word, false)?
            };
        }
        None
    }
}
