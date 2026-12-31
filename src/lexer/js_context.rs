// A small, bounded lexical-goal classifier. A closing delimiter can end
// either a statement (the next slash begins a regex) or a value (division).
// Unrecognized/incomplete constructions return None, rather than guessing
// that the characters inside a possible regular expression are executable.
use openidea_plugin::syntax::{Highlight as H, Token};

const HISTORY: usize = 4096;

#[derive(Clone, Copy, PartialEq)]
enum Brace {
    Statement,
    ValueBody,
    Object,
}

struct Context<'a> {
    source: &'a str,
    tokens: Vec<&'a Token>,
    complete: bool,
    template: bool,
}

// Tokens are emitted in increasing byte-range order. Stop at the current
// script/interpolation boundary before skipping comments: filtering the
// boundary instead would scan every preceding interpolation on exhaustion.
pub(super) fn recent_tokens(
    tokens: &[Token],
    script_start: usize,
) -> impl Iterator<Item = &Token> + Clone {
    tokens
        .iter()
        .rev()
        .take_while(move |token| token.range.end > script_start)
        .filter(|token| token.kind != H::Comment)
}

pub(super) fn regex_after_group(
    source: &str,
    tokens: &[Token],
    script_start: usize,
    template: bool,
) -> Option<bool> {
    let mut recent = recent_tokens(tokens, script_start);
    // A parenthesized value only needs its matching opener and the two
    // preceding tokens; avoid copying the whole history for ordinary
    // function-call division. Braces may need declaration context.
    let limit = if recent
        .clone()
        .next()
        .is_some_and(|t| &source[t.range.clone()] == ")")
    {
        matching_offset(
            recent
                .clone()
                .take(HISTORY)
                .map(|t| &source[t.range.clone()]),
        )?
        .saturating_add(3)
        .min(HISTORY)
    } else {
        HISTORY
    };
    let mut tokens: Vec<_> = recent.by_ref().take(limit).collect();
    let complete = recent.next().is_none();
    tokens.reverse();
    let c = Context {
        source,
        tokens,
        complete,
        template,
    };
    let close = c.tokens.len().checked_sub(1)?;
    let open = c.open(close)?;
    match c.word(close) {
        ")" => Some(c.control(open)),
        "}" => Some(c.brace(open, 0)? == Brace::Statement),
        _ => None,
    }
}

// Both the fast parenthesis path and brace classification use the same
// balanced-token walk. A mismatched group is an ambiguous lexical goal.
fn matching_offset<'a>(words: impl Iterator<Item = &'a str>) -> Option<usize> {
    let mut stack = Vec::new();
    for (offset, word) in words.enumerate() {
        match word {
            ")" => stack.push("("),
            "]" => stack.push("["),
            "}" => stack.push("{"),
            "(" | "[" | "{" => {
                if stack.pop()? != word {
                    return None;
                }
                if stack.is_empty() {
                    return Some(offset);
                }
            }
            _ => {}
        }
    }
    None
}

impl Context<'_> {
    fn word(&self, i: usize) -> &str {
        self.tokens
            .get(i)
            .map_or("", |t| &self.source[t.range.clone()])
    }

    fn before(&self, i: usize) -> &str {
        i.checked_sub(1).map_or("", |j| self.word(j))
    }

    fn newline(&self, i: usize) -> bool {
        i > 0
            && self.source[self.tokens[i - 1].range.end..self.tokens[i].range.start]
                .contains(['\r', '\n', '\u{2028}', '\u{2029}'])
    }

    fn open(&self, close: usize) -> Option<usize> {
        close.checked_sub(matching_offset((0..=close).rev().map(|i| self.word(i)))?)
    }

    fn control(&self, open: usize) -> bool {
        let before = self.before(open);
        if open
            .checked_sub(2)
            .is_some_and(|i| matches!(self.word(i), "." | "?."))
        {
            return false;
        }
        matches!(before, "if" | "while" | "for" | "with" | "switch" | "catch")
            || (before == "await" && open.checked_sub(2).is_some_and(|i| self.word(i) == "for"))
    }

    // The lexical position at which a function/class/label begins. A
    // newline following a complete value permits ASI; an operator or
    // opening delimiter instead requires an expression.
    fn statement_position(&self, i: usize, depth: usize) -> Option<bool> {
        if depth > 12 {
            return None;
        }
        let Some(prev) = i.checked_sub(1) else {
            return self.complete.then_some(!self.template);
        };
        match self.word(prev) {
            ";" => Some(true),
            "{" => Some(self.brace(prev, depth + 1)? != Brace::Object),
            "}" => Some(
                self.brace(self.open(prev)?, depth + 1)? == Brace::Statement || self.newline(i),
            ),
            ")" if self.control(self.open(prev)?) => Some(true),
            "else" | "do" | "try" | "finally" => Some(true),
            "return" => Some(self.newline(i)),
            "(" | "[" | "," | ":" | "throw" | "yield" | "await" => Some(false),
            _ if self.tokens[prev].kind == H::Operator => Some(false),
            _ if self.newline(i) => Some(true),
            _ => None,
        }
    }

    // Find the function/class introducing a body, walking across balanced
    // parameter lists, generics/return types, and class extends expressions.
    // Stop at a statement/initializer boundary instead of scanning an
    // unrelated earlier declaration.
    fn constructor(&self, open: usize) -> Option<usize> {
        let mut i = open;
        while let Some(prev) = i.checked_sub(1) {
            match self.word(prev) {
                "function" | "class" if !matches!(self.before(prev), "." | "?.") => {
                    return Some(prev);
                }
                ")" | "]" => i = self.open(prev)?,
                ";" | "{" | "}" | "=" | "=>" | "," => break,
                _ => i = prev,
            }
        }
        None
    }

    fn declaration_body(&self, keyword: usize, depth: usize) -> Option<Brace> {
        let mut start = keyword;
        if self.word(keyword) == "function" && self.before(start) == "async" {
            start -= 1;
        }
        if self.before(start) == "default" {
            start -= 1;
        }
        if self.before(start) == "export" {
            return Some(Brace::Statement);
        }
        Some(if self.statement_position(start, depth + 1)? {
            Brace::Statement
        } else {
            Brace::ValueBody
        })
    }

    fn brace(&self, open: usize, depth: usize) -> Option<Brace> {
        if depth > 12 || self.word(open) != "{" {
            return None;
        }
        let before = self.before(open);
        if matches!(before, "else" | "do" | "try" | "finally" | "catch" | ";") {
            return Some(Brace::Statement);
        }
        if before == "=>" {
            return Some(Brace::ValueBody);
        }
        if before == ")" && self.control(self.open(open - 1)?) {
            return Some(Brace::Statement);
        }
        if matches!(before, "(" | "[" | "," | "throw" | "yield" | "await") {
            return Some(Brace::Object);
        }
        if before == "return" {
            return Some(if self.newline(open) {
                Brace::Statement
            } else {
                Brace::Object
            });
        }
        if before == ":" {
            // A label in statement position introduces a block; a
            // property or conditional expression introduces a value.
            let label = open.checked_sub(2)?;
            if self.word(label) == "default"
                || self.statement_position(label, depth + 1) == Some(true)
            {
                return Some(Brace::Statement);
            }
            if self.statement_position(label, depth + 1) == Some(false) {
                return Some(Brace::Object);
            }
            return None;
        }
        if before == "}" {
            return self
                .statement_position(open, depth + 1)?
                .then_some(Brace::Statement);
        }
        if let Some(keyword) = self.constructor(open) {
            return self.declaration_body(keyword, depth + 1);
        }
        if open > 0 && self.tokens[open - 1].kind == H::Operator {
            // A trailing type-parameter/type-argument angle bracket can
            // also precede a TS declaration body. Unknown is safer.
            if matches!(before, ">" | ">>" | ">>>") {
                return None;
            }
            return Some(Brace::Object);
        }
        // Starting a script, following a complete statement, or nesting
        // in a known body can introduce a bare statement block.
        match self.statement_position(open, depth + 1)? {
            true => Some(Brace::Statement),
            false if before.is_empty() => Some(Brace::Object), // template expression start
            false => None,
        }
    }
}
