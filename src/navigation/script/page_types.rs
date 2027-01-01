// A page's declared data contract can provide a source location even when
// its runtime values arrive through a snapshot. Never execute the spread.
use super::{Definition, Parts};

fn identifier(word: &str) -> bool {
    let first = |c: char| c.is_alphabetic() || matches!(c, '_' | '$');
    word.starts_with(first) && word.chars().all(|c| first(c) || c.is_ascii_digit())
}

impl<'a> Parts<'a> {
    fn local_declarations<'b>(&'b self, name: &'b str) -> impl Iterator<Item = usize> + 'b {
        self.level(0, self.0.len()).filter(move |&i| {
            matches!(self.word(i), "type" | "interface" | "class" | "enum")
                && self.word(i + 1) == name
        })
    }

    fn local_shape(&self, name: &str, exported: bool, component: bool) -> Option<usize> {
        let mut definitions = self.local_declarations(name);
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
                    body = self.heritage_end(body + 1)?;
                }
            }
            "type" if self.word(body) == "=" => {
                body += 1;
                // A single named base intersected with one explicit shape can
                // declare its own fields. Never infer the base's members.
                if component && identifier(self.word(body)) && self.word(body + 1) == "&" {
                    body += 2;
                }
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

    // Skip explicit named bases (including balanced generic arguments), never
    // search inherited fields. A malformed or computed heritage is not evidence.
    fn heritage_end(&self, mut i: usize) -> Option<usize> {
        loop {
            if !identifier(self.word(i)) {
                return None;
            }
            i += 1;
            while self.word(i) == "." {
                if !identifier(self.word(i + 1)) {
                    return None;
                }
                i += 2;
            }
            if self.word(i) == "<" {
                let mut depth = 0usize;
                loop {
                    let part = self.0.get(i)?;
                    match part.word {
                        "<" => depth += 1,
                        ">" | ">>" | ">>>" => depth = depth.checked_sub(part.word.len())?,
                        _ => {}
                    }
                    i = part.end + 1;
                    if depth == 0 {
                        break;
                    }
                }
            }
            match self.word(i) {
                "{" => return Some(i),
                "," => i += 1,
                _ => return None,
            }
        }
    }

    fn native_component(&self) -> bool {
        // A local value binding would make the apparent native Component or
        // Object descriptor unreliable. Refuse rather than infer through it.
        let mut components = 0;
        for i in self.level(0, self.0.len()) {
            let word = self.word(i);
            if word == "Object" {
                return false;
            }
            if word == "Component" {
                components += 1;
            }
            if i > 0
                && matches!(word, "{" | "[")
                && matches!(
                    self.word(i - 1),
                    "import" | "type" | "const" | "let" | "var" | ","
                )
                && self.0[i + 1..self.0[i].end]
                    .iter()
                    .any(|part| matches!(part.word, "Object" | "Component"))
            {
                return false;
            }
        }
        components == 1
    }

    // A Component data initializer may state a named type explicitly. Keep
    // direct literal members as the first choice; only an absent member can
    // fall back to the declared type, and only for an intact assertion.
    pub(super) fn component_data_field(
        &self,
        key: usize,
        chain: &[&str],
        source: &str,
    ) -> Option<Definition<'a>> {
        if chain.len() < 2
            || chain.len() > 12
            || !self.native_component()
            || self.word(key + 1) != ":"
            || self.word(key + 2) != "{"
        {
            return None;
        }
        let object = key + 2;
        let tail = self.0[object].end + 1;
        if self.word(tail) != "as"
            || !identifier(self.word(tail + 1))
            || !matches!(self.word(tail + 2), "," | "}")
        {
            return None;
        }
        if let Some(field) = self.member(object, chain[1]).ok()? {
            let key = self.literal_field(field, &chain[2..])?;
            return Some(Definition::Here(self.key_pos(key)));
        }
        self.component_shape_field(self.word(tail + 1), chain, source)
    }

    // The observer's one explicitly typed parameter is a narrow contract for
    // an Object property. The descriptor's metadata is never runtime data.
    pub(super) fn component_property_field(
        &self,
        root: usize,
        property: usize,
        chain: &[&str],
        source: &str,
    ) -> Option<Definition<'a>> {
        if chain.len() < 2 || chain.len() > 12 || self.word(property + 1) != ":" {
            return None;
        }
        if !self.native_component() {
            return None;
        }
        let descriptor = property + 2;
        if self.word(descriptor) != "{"
            || !matches!(self.word(self.0[descriptor].end + 1), "," | "}")
            || self.member(descriptor, "observer").ok()?.is_some()
        {
            return None;
        }
        let ty = self.member(descriptor, "type").ok()??;
        if self.word(ty + 1) != ":"
            || self.word(ty + 2) != "Object"
            || !matches!(self.word(ty + 3), "," | "}")
        {
            return None;
        }
        let observers = self.object(root, "observers").ok()??;
        let key = self.member(observers, chain[0]).ok()??;
        // Composite/wildcard paths can overlap an exact observer. Do not guess.
        let mut first = true;
        for i in self.level(observers + 1, self.0[observers].end) {
            let word = self.word(i);
            if first && word.contains([',', '.', '*']) {
                return None;
            }
            first = word == ",";
        }
        let params = if self.word(key + 1) == ":" && self.word(key + 2) == "function" {
            key + 3
        } else {
            key + 1
        };
        if self.word(params) != "("
            || self.0[params].end != params + 4
            || !identifier(self.word(params + 1))
            || self.word(params + 2) != ":"
            || !identifier(self.word(params + 3))
            || self.word(params + 5) != "{"
            || !matches!(self.word(self.0[params + 5].end + 1), "," | "}")
        {
            return None;
        }
        self.component_shape_field(self.word(params + 3), chain, source)
    }

    fn component_shape_field(
        &self,
        name: &'a str,
        chain: &[&str],
        source: &str,
    ) -> Option<Definition<'a>> {
        match self.shape_field(name, &chain[1..], source, false, true)? {
            Definition::Import {
                module, name, skip, ..
            } => Some(Definition::Import {
                module,
                name,
                skip: skip + 1,
                component_contract: true,
            }),
            hit => Some(hit),
        }
    }

    fn newline_after(&self, index: usize, source: &str) -> bool {
        let end = self.0[index].pos + self.word(index).len();
        self.0
            .get(index + 1)
            .is_some_and(|next| source[end..next.pos].contains(['\n', '\r']))
    }

    fn declared_field(
        &self,
        body: usize,
        name: &str,
        source: &str,
        reject_computed: bool,
    ) -> Result<Option<(usize, usize)>, ()> {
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
                angles = angles.checked_sub(word.len() as u32).ok_or(())?;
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
            if self.word(key) == "["
                && (reject_computed || matches!(self.word(self.0[key].end + 1), ":" | "?"))
            {
                return Err(());
            }
            let text = self.word(key);
            if text.contains('\\') {
                return Err(());
            }
            if text.trim_matches(['\'', '"']) != name {
                continue;
            }
            let colon = key + 1 + usize::from(self.word(key + 1) == "?");
            if self.word(colon) != ":" || found.is_some() {
                return Err(());
            }
            found = Some((key, colon + 1));
        }
        if angles != 0 {
            return Err(());
        }
        Ok(found)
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
        self.shape_field(name, chain, source, false, false)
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

    // A known local base must positively exclude the same member. Unknown
    // inheritance, index signatures, merged declarations and complex aliases
    // cannot establish that exclusion. Do not chase external/inherited bases.
    fn local_base_excludes(&self, base: &str, field: &str, source: &str) -> bool {
        let mut declarations = self.local_declarations(base);
        let Some(i) = declarations.next() else {
            // Only an explicit type import establishes an external named base.
            return matches!(self.type_module(base), Some(Some(_)));
        };
        if declarations.next().is_some() || self.type_module(base).is_none() {
            return false;
        }
        let expected = match self.word(i) {
            "type" if self.word(i + 2) == "=" => i + 3,
            "interface" => i + 2,
            _ => return false,
        };
        self.local_shape(base, false, false).is_some_and(|body| {
            body == expected && matches!(self.declared_field(body, field, source, true), Ok(None))
        })
    }

    pub(super) fn shape_field(
        &self,
        name: &'a str,
        chain: &[&str],
        source: &str,
        exported: bool,
        component: bool,
    ) -> Option<Definition<'a>> {
        if let Some(module) = self.type_module(name)? {
            return Some(Definition::Import {
                module,
                name,
                skip: 0,
                component_contract: false,
            });
        }
        let mut body = self.local_shape(name, exported, component)?;
        let mut steps = chain.iter().peekable();
        while let Some(name) = steps.next() {
            let (key, ty) = self.declared_field(body, name, source, false).ok()??;
            if component
                && body >= 2
                && self.word(body - 1) == "&"
                && !self.local_base_excludes(self.word(body - 2), name, source)
            {
                return None;
            }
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
                        component_contract: false,
                    });
                }
                self.local_shape(part.word, false, component)?
            };
        }
        None
    }
}
