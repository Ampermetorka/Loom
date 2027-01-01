use crate::CompileError;
use crate::lexer::{Lexer, Token, TokenKind};

struct Page<'a> {
    line: &'a str,
    tokens: Vec<Token>,
    at: usize,
}

impl Page<'_> {
    fn word(&self, index: usize) -> Option<&str> {
        match &self.tokens.get(index)?.kind {
            TokenKind::Ident(word) => Some(word),
            _ => None,
        }
    }

    fn sign(&self, index: usize) -> Option<&'static str> {
        match self.tokens.get(index)?.kind {
            TokenKind::Symbol(sign) => Some(sign),
            _ => None,
        }
    }

    fn on_line(&self, index: usize) -> bool {
        self.tokens.get(index).is_some_and(|token| token.loc.line == self.tokens[self.at].loc.line)
    }

    fn touches(&self, index: usize) -> bool {
        self.tokens.get(index + 1).is_some_and(|next| next.loc.offset == self.tokens[index].end)
    }

    fn text(&self, first: usize, last: usize) -> String {
        let (start, end) = (&self.tokens[first], &self.tokens[last]);
        let after = end.loc.column as usize - 1 + (end.end - end.loc.offset) as usize;
        self.line.chars().take(after).skip(start.loc.column as usize - 1).collect()
    }

    fn assigned(&self, sign: usize) -> Option<String> {
        let last = sign.checked_sub(1)?;
        let mut first = last;
        loop {
            while self.sign(first) == Some("]") {
                let mut depth = 0usize;
                first = (0..=first).rev().find(|&i| {
                    match self.sign(i) {
                        Some("]") => depth += 1,
                        Some("[") => depth -= 1,
                        _ => {}
                    }
                    depth == 0
                })?;
                first = first.checked_sub(1)?;
            }
            self.word(first)?;
            if first < 2 || self.sign(first - 1) != Some(".") {
                break;
            }
            first -= 2;
        }
        let follows = first.checked_sub(1).filter(|&before| self.on_line(before));
        let starts = follows.is_none_or(|before| match &self.tokens[before].kind {
            TokenKind::Symbol(sign) => matches!(*sign, "{" | "}" | ")" | ";"),
            TokenKind::Ident(word) => word == "in",
            _ => false,
        });
        (starts && self.on_line(first)).then(|| self.text(first, last))
    }

    fn assignment(&self) -> Option<String> {
        let at = self.at;
        if let Some(sign @ ("/" | "%" | "??")) = self.sign(at)
            && self.sign(at + 1) == Some("=")
            && self.touches(at)
        {
            let target = self.assigned(at)?;
            let mut last = at + 2;
            while self.sign(last + 1) == Some(".") && self.word(last + 2).is_some() {
                last += 2;
            }
            let single = matches!(self.tokens.get(at + 2)?.kind, TokenKind::Ident(_) | TokenKind::Number(..))
                && self.on_line(last)
                && (!self.on_line(last + 1) || self.sign(last + 1) == Some("}"));
            let value = if single { self.text(at + 2, last) } else { "(...)".into() };
            return Some(format!("there is no {sign}=: write {target} = {target} {sign} {value}"));
        }
        let sign = self.sign(at).filter(|sign| matches!(*sign, "+" | "*"))?;
        let equals = at.checked_sub(1).filter(|&equals| self.sign(equals) == Some("=") && self.touches(equals))?;
        self.assigned(equals)?;
        Some(format!("write {sign}= instead of ={sign}"))
    }

    fn comma(&self) -> Option<String> {
        let last = self.at.checked_sub(1)?;
        let unfinished = matches!(self.sign(last), Some("," | "." | ":")) || matches!(self.word(last), Some("let" | "var" | "for"));
        if self.sign(self.at) != Some(",") || unfinished {
            return None;
        }
        let mut depth = 0usize;
        let open = (0..self.at).rev().find(|&i| {
            match self.sign(i) {
                Some(")" | "]" | "}") => depth += 1,
                Some("(" | "[" | "{") if depth > 0 => depth -= 1,
                Some("(" | "[" | "{") => return true,
                _ => {}
            }
            false
        })?;
        let declared = open.checked_sub(2).and_then(|i| self.word(i)).is_some_and(|word| matches!(word, "type" | "enum"));
        (self.sign(open) == Some("{") && open < last && !declared)
            .then(|| "a block takes no comma between its lines: remove this comma".into())
    }

    fn named(&self, name: &str) -> String {
        let declared = (1..self.tokens.len())
            .any(|i| self.word(i) == Some(name) && matches!(self.word(i - 1), Some("type" | "enum")));
        let known = crate::codegen::foreign_type(&name.to_lowercase()).filter(|_| !declared);
        known.unwrap_or(name).to_owned()
    }

    fn loom_type(&self, first: usize, depth: usize) -> Option<(String, usize)> {
        if depth > 8 {
            return None;
        }
        let mut next = first + 1;
        let mut written = if self.sign(first) == Some("[") {
            let (mut inner, mut end) = self.loom_type(next, depth + 1)?;
            if self.sign(end) == Some(":") {
                let (value, after) = self.loom_type(end + 1, depth + 1)?;
                inner = format!("{inner}: {value}");
                end = after;
            }
            next = end + 1;
            (self.sign(end) == Some("]")).then(|| format!("[{inner}]"))?
        } else if self.sign(next) == Some("<") {
            let mut inner = Vec::new();
            while matches!(self.sign(next), Some("<" | ",")) {
                let (argument, end) = self.loom_type(next + 1, depth + 1)?;
                inner.push(argument);
                next = end;
            }
            if !matches!(self.sign(next), Some(">" | ">=")) {
                return None;
            }
            next += 1;
            match (self.word(first)?.to_lowercase().as_str(), inner.as_slice()) {
                ("array" | "list", [item]) => format!("[{item}]"),
                ("dictionary" | "map" | "record", [key, value]) => format!("[{key}: {value}]"),
                ("optional", [value]) => format!("{}?", value.trim_end_matches('?')),
                _ => return None,
            }
        } else {
            self.named(self.word(first)?)
        };
        loop {
            match self.sign(next) {
                Some("[") if self.sign(next + 1) == Some("]") => {
                    written = format!("[{written}]");
                    next += 2;
                }
                Some("?") => {
                    written.push('?');
                    next += 1;
                }
                _ => return Some((written, next)),
            }
        }
    }

    fn declared_type(&self) -> Option<String> {
        let at = self.at;
        if !matches!(self.sign(at), Some("[" | "<")) {
            return None;
        }
        let colons = (0..at).rev().take_while(|&i| self.on_line(i)).filter(|&i| matches!(self.sign(i), Some(":" | "->")));
        let (first, written, end) = colons
            .filter_map(|colon| self.loom_type(colon + 1, 0).map(|(written, end)| (colon + 1, written, end)))
            .find(|(.., end)| *end > at)?;
        if !self.on_line(end - 1) {
            return None;
        }
        let foreign = self.text(first, end - 1);
        let foreign = foreign.trim_end_matches('=');
        Some(if self.sign(at) == Some("[") {
            format!("a list type has its brackets outside: write {written} instead of {foreign}")
        } else {
            format!("write {written} instead of {foreign}")
        })
    }
}

pub(super) fn foreign(source: &str, error: &CompileError) -> Option<String> {
    if !error.message.starts_with("expected ") {
        return None;
    }
    let tokens = Lexer::new(source, 0, 1).read_tokens(true).ok()?;
    let at = tokens.iter().position(|t| (t.loc.line, t.loc.column) == (error.line, error.column))?;
    let line = source.lines().nth((error.line as usize).checked_sub(1)?)?;
    let page = Page { line, tokens, at };
    page.assignment()
        .or_else(|| (error.message == "expected identifier").then(|| page.comma()).flatten())
        .or_else(|| page.declared_type())
}
