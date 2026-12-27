use openidea_plugin::syntax::{Highlight as H, Token};

// All offsets are UTF-8 byte indices. Advance by a complete char or a matched
// ASCII delimiter. Modes only descend markup -> attribute -> script.
pub fn scan(text: &str) -> Vec<Token> {
    let mut l = Lexer {
        text,
        pos: 0,
        out: Vec::new(),
    };
    while !l.rest().is_empty() {
        if l.at("<!--") {
            l.comment("<!--", "-->");
        } else if l.at("{{") {
            l.binding(None);
        } else if l.tag_start() {
            l.tag();
        } else {
            l.bump();
        }
    }
    l.out
}

struct Lexer<'a> {
    text: &'a str,
    pos: usize,
    out: Vec<Token>,
}
fn id_start(c: char) -> bool {
    c == '_' || c == '$' || c.is_alphabetic()
}
fn name_char(c: char) -> bool {
    id_start(c) || c.is_ascii_digit() || matches!(c, ':' | '-' | '.' | '@')
}

impl<'a> Lexer<'a> {
    fn rest(&self) -> &'a str {
        &self.text[self.pos..]
    }
    fn at(&self, s: &str) -> bool {
        self.rest().starts_with(s)
    }
    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }
    fn bump(&mut self) {
        if let Some(c) = self.peek() {
            self.pos += c.len_utf8();
        }
    }
    fn skip(&mut self, pred: impl Fn(char) -> bool) {
        while self.peek().is_some_and(&pred) {
            self.bump();
        }
    }
    fn emit(&mut self, start: usize, kind: H) {
        // Mirror the host's MAX_SYNTAX_ITEMS before allocating more tokens.
        if start < self.pos && self.out.len() < 200_000 {
            self.out.push(Token {
                range: start..self.pos,
                kind,
            });
        }
    }
    fn take(&mut self, s: &str, kind: H) -> bool {
        if !self.at(s) {
            return false;
        }
        let start = self.pos;
        self.pos += s.len();
        self.emit(start, kind);
        true
    }
    fn tag_start(&self) -> bool {
        self.rest()
            .strip_prefix('<')
            .is_some_and(|s| s.starts_with('/') || s.starts_with('!') || s.starts_with(id_start))
    }
    fn comment(&mut self, open: &str, close: &str) {
        let start = self.pos;
        self.pos += open.len();
        self.pos += self
            .rest()
            .find(close)
            .map_or(self.rest().len(), |n| n + close.len());
        self.emit(start, H::Comment);
    }
    fn tag(&mut self) {
        let closing = self.take("</", H::Punctuation);
        if !closing {
            self.take("<", H::Punctuation);
        }
        let name = self.pos;
        self.skip(name_char);
        let inline = !closing && &self.text[name..self.pos] == "wxs";
        self.emit(name, H::Tag);
        loop {
            self.skip(char::is_whitespace);
            if self.peek().is_none() || self.at("<") || self.take("/>", H::Punctuation) {
                return;
            }
            if self.take(">", H::Punctuation) {
                if inline {
                    self.script(false, None);
                }
                return;
            }
            let attr = self.pos;
            self.skip(name_char);
            if attr == self.pos {
                self.bump();
                continue;
            }
            self.emit(attr, H::Attribute);
            self.skip(char::is_whitespace);
            if self.take("=", H::Operator) {
                self.skip(char::is_whitespace);
                self.value();
            }
        }
    }
    fn value(&mut self) {
        let mut start = self.pos;
        let quote = self.peek().filter(|c| matches!(c, '\'' | '"'));
        if quote.is_some() {
            self.bump();
        }
        while let Some(c) = self.peek() {
            if Some(c) == quote {
                self.bump();
                break;
            }
            if self.tag_start()
                || (quote.is_none() && (c.is_whitespace() || c == '>' || self.at("/>")))
            {
                break;
            }
            if self.at("{{") {
                self.emit(start, H::String);
                self.binding(quote);
                start = self.pos;
            } else {
                self.bump();
                if c == '\\' {
                    self.bump();
                }
            }
        }
        self.emit(start, H::String);
    }
    fn binding(&mut self, quote: Option<char>) {
        self.take("{{", H::Punctuation);
        self.script(true, quote);
    }
    // Only leave an unfinished binding on positive markup evidence. In
    // particular, '=' anywhere before the next '>' can be part of '=='.
    fn markup_boundary(&self) -> bool {
        let Some(tail) = self.rest().strip_prefix('<') else {
            return false;
        };
        if tail.starts_with('/') || tail.starts_with("!--") {
            return true;
        }
        if !tail.starts_with(id_start) {
            return false;
        }
        let after_name = tail.trim_start_matches(name_char);
        let after_space = after_name.trim_start();
        if after_space.starts_with("/>") {
            return true;
        }
        if let Some(body) = after_space.strip_prefix('>') {
            // a<b>c is legal. Prefer it when the binding closes in this text run.
            let (run, following) = body.split_once('<').unwrap_or((body, ""));
            if run.contains("{{") {
                return true;
            }
            if run.contains("}}") {
                return false;
            }
            return following.is_empty()
                || following.starts_with('/')
                || following.starts_with('!');
        }
        if after_space.len() == after_name.len() {
            return false;
        }
        // One or more boolean attributes may precede the first assignment.
        let mut attrs = after_space;
        while attrs.starts_with(id_start) {
            let end = attrs.trim_start_matches(name_char);
            let next = end.trim_start();
            if next.starts_with('=') {
                return !next.starts_with("==") && !next.starts_with("=>");
            }
            if next.starts_with("/>") || next.starts_with('>') {
                return true;
            }
            if end.len() == next.len() {
                break;
            }
            attrs = next;
        }
        false
    }
    fn wxs_end(&self) -> bool {
        self.rest()
            .strip_prefix("</wxs")
            .is_some_and(|s| s.trim_start().starts_with('>'))
    }
    fn script_comment(&mut self, binding: bool) {
        let line = self.at("//");
        let start = self.pos;
        self.pos += 2;
        while let Some(c) = self.peek() {
            if !binding && self.wxs_end() {
                break;
            }
            if line && matches!(c, '\r' | '\n' | '\u{2028}' | '\u{2029}') {
                break;
            }
            if !line && self.at("*/") {
                self.pos += 2;
                break;
            }
            self.bump();
        }
        self.emit(start, H::Comment);
    }
    // Distinguish a literal in operand position from division after a value.
    fn regexp_allowed(&self, script_start: usize) -> bool {
        let Some(prev) = self.out.iter().rev().find(|t| t.kind != H::Comment) else {
            return true;
        };
        if prev.range.end <= script_start {
            return true;
        }
        let text = &self.text[prev.range.clone()];
        match prev.kind {
            H::Operator => !matches!(text, "++" | "--" | "?."),
            H::Punctuation => matches!(text, "(" | "[" | "{" | "," | ";"),
            H::Keyword => matches!(
                text,
                "return" | "throw" | "case" | "typeof" | "void" | "delete"
            ),
            _ => false,
        }
    }
    fn regexp(&mut self) {
        let start = self.pos;
        self.bump();
        let mut class = false;
        while let Some(c) = self.peek() {
            if matches!(c, '\n' | '\r') || self.wxs_end() {
                break;
            }
            self.bump();
            match c {
                '\\' => self.bump(),
                '[' => class = true,
                ']' => class = false,
                '/' if !class => {
                    self.skip(|c| c.is_ascii_alphabetic());
                    break;
                }
                _ => {}
            }
        }
        self.emit(start, H::Regexp);
    }

    fn string(&mut self, quote: char, binding: bool) {
        let mut recovery = None;
        let start = self.pos;
        self.bump();
        while let Some(c) = self.peek() {
            // A complete string owns delimiters inside it. On a missing
            // closing quote, resume at the first possible raw end tag.
            if !binding && self.wxs_end() {
                recovery.get_or_insert(self.pos);
            }
            if quote != '`' && matches!(c, '\r' | '\n') {
                break;
            }
            self.bump();
            if c == quote {
                // A quote opening a following markup attribute cannot
                // close an unterminated script literal.
                if let Some(end) = recovery {
                    let before = &self.text[end..self.pos - 1];
                    if before.trim_end().ends_with('=') && before[1..].contains('<') {
                        break;
                    }
                }
                recovery = None;
                break;
            }
            if c == '\\' {
                self.bump();
            }
        }
        if let Some(end) = recovery {
            self.pos = end;
        }
        self.emit(start, H::String);
    }
    fn number(&mut self) {
        let start = self.pos;
        if self.at("0x") || self.at("0X") {
            self.pos += 2;
            self.skip(|c| c.is_ascii_hexdigit());
        } else {
            self.skip(|c| c.is_ascii_digit());
            if self.at(".") {
                self.bump();
                self.skip(|c| c.is_ascii_digit());
            }
            if self.at("e") || self.at("E") {
                self.bump();
                if self.at("-") || self.at("+") {
                    self.bump();
                }
                self.skip(|c| c.is_ascii_digit());
            }
        }
        self.emit(start, H::Number);
    }
    fn script(&mut self, binding: bool, quote: Option<char>) {
        let script_start = self.pos;
        let mut braces = 0usize;
        let mut member = false;
        let mut function = false;
        while let Some(c) = self.peek() {
            if self.out.len() >= 200_000 {
                self.pos = self.text.len();
                return;
            }
            if binding {
                if braces == 0 && self.take("}}", H::Punctuation) {
                    return;
                }
                // Recover at the surrounding attribute or a new markup boundary.
                if Some(c) == quote || self.markup_boundary() {
                    return;
                }
            } else if self.wxs_end() {
                return;
            }
            if c.is_whitespace() {
                self.bump();
                continue;
            }
            if self.at("/*") || self.at("//") {
                self.script_comment(binding);
                continue;
            }
            if !binding && c == '/' && self.regexp_allowed(script_start) {
                self.regexp();
                continue;
            }
            let start = self.pos;
            if id_start(c) {
                self.skip(|ch| id_start(ch) || ch.is_ascii_digit());
                let word = &self.text[start..self.pos];
                let call = self.rest().trim_start().starts_with('(');
                let kind = match word {
                    _ if function => H::Function,
                    _ if member && !call => H::Property,
                    "function" | "var" | "let" | "const" | "if" | "else" | "for" | "while"
                    | "do" | "break" | "continue" | "return" | "typeof" | "new" | "in"
                    | "instanceof" | "switch" | "case" | "default" | "throw" | "try" | "catch"
                    | "finally" | "delete" | "void" => H::Keyword,
                    "true" | "false" | "null" | "undefined" | "NaN" => H::Atom,
                    "this" => H::SelfVariable,
                    _ if call => H::FunctionCall,
                    "module" | "exports" | "arguments" => H::Builtin,
                    _ => H::Variable,
                };
                self.emit(start, kind);
                function = word == "function" && !member;
                member = false;
                continue;
            }
            member = false;
            function = false;
            if matches!(c, '\'' | '"' | '`') {
                self.string(c, binding);
                continue;
            }
            if c.is_ascii_digit()
                || (c == '.'
                    && self
                        .rest()
                        .as_bytes()
                        .get(1)
                        .is_some_and(u8::is_ascii_digit))
            {
                self.number();
                continue;
            }
            if c == '{' {
                braces += 1;
            }
            if c == '}' {
                braces = braces.saturating_sub(1);
            }
            if [
                "&amp;&amp;",
                "&amp;",
                "&lt;",
                "&gt;",
                "...",
                "===",
                "!==",
                ">>>",
                "&&",
                "||",
                "??",
                "==",
                "!=",
                "<=",
                ">=",
                "++",
                "--",
                "+=",
                "-=",
                "=>",
                "<<",
                ">>",
            ]
            .iter()
            .any(|op| self.take(op, H::Operator))
            {
                continue;
            }
            member = c == '.' || self.at("?.");
            if self.take("?.", H::Operator) {
                continue;
            }
            self.bump();
            self.emit(
                start,
                if "(){}[],;.".contains(c) {
                    H::Punctuation
                } else {
                    H::Operator
                },
            );
        }
    }
}

pub(crate) fn script_tokens(text: &str) -> Vec<Token> {
    let mut lexer = Lexer {
        text,
        pos: 0,
        out: Vec::new(),
    };
    lexer.script(false, None);
    lexer.out
}
