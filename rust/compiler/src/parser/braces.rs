use super::{CompileError, Location, Parser, Result, TokenKind};

#[derive(Default)]
struct Braces {
    open: Vec<(Location, u32)>,
    unclosed: Option<Location>,
    surplus: Option<Location>,
    indent: u32,
}

impl Parser {
    fn braces(&self) -> Braces {
        let mut braces = Braces::default();
        let mut line = 0;
        for token in self.tokens.iter().take(self.p + 1) {
            let starts_line = token.loc.line != line;
            if starts_line {
                line = token.loc.line;
                braces.indent = token.loc.column;
            }
            if token.kind == TokenKind::Symbol("{") {
                braces.open.push((token.loc, braces.indent));
            } else if token.kind == TokenKind::Symbol("}")
                && let Some((at, indent)) = braces.open.pop()
                && starts_line
            {
                if braces.indent < indent {
                    braces.unclosed.get_or_insert(at);
                }
                if braces.indent > indent {
                    braces.surplus.get_or_insert(token.loc);
                }
            }
        }
        braces
    }

    fn declaration_keyword(&self) -> Option<&str> {
        self.peek_ident(1)?;
        let keyword = self.peek_ident(0)?;
        let follows = match keyword {
            "state" | "meta" => self.is_symbol_at("=", 2) || self.is_symbol_at(":", 2),
            "func" => self.is_symbol_at("(", 2) || self.is_symbol_at("<", 2),
            "component" | "on" => self.is_symbol_at("(", 2) || self.is_symbol_at("{", 2),
            "type" | "enum" => self.is_symbol_at("{", 2),
            _ => false,
        };
        follows.then_some(keyword)
    }

    pub(super) fn has_surplus_brace(&self) -> bool {
        self.braces().surplus.is_some()
    }

    pub(super) fn surplus_brace(&self) -> CompileError {
        let at = self.braces().surplus.unwrap_or_else(|| self.loc());
        Self::error_at("unexpected '}': every { is already closed", at)
    }

    pub(super) fn check_block_continues(&mut self) -> Result<()> {
        let keyword = self.declaration_keyword();
        if !self.at_eof() && keyword.is_none() {
            return Ok(());
        }
        let braces = self.braces();
        if let Some(keyword) = keyword
            && (braces.indent != self.loc().column
                || braces.open.last().is_none_or(|(_, indent)| braces.indent > *indent))
        {
            return Err(self.error(format!(
                "{keyword} belongs at the top level of the document, outside views, components and actions"
            )));
        }
        let at = braces.unclosed.or_else(|| braces.open.last().map(|b| b.0)).unwrap_or_else(|| self.loc());
        self.found_unclosed_brace = true;
        Err(Self::error_at("expected '}': this { is never closed", at))
    }
}
