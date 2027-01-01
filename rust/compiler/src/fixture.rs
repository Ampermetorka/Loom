pub mod expression;
use crate::{CompileError, Lexer, Parser, Token, TokenKind, syntax::Expr, Value};
use std::collections::HashSet;

pub const COMMANDS: &[&str] = &[
    "scenario",
    "set",
    "tap",
    "select",
    "menu",
    "type",
    "focus",
    "key",
    "scroll",
    "swipe",
    "move",
    "handle",
    "advance",
    "expect",
    "expectEvent",
    "expectCall",
];

#[derive(Debug)]
pub struct Step {
    pub name: String,
    pub line: u32,
    pub arguments: Vec<(Option<String>, Expr)>,
}

#[derive(Debug)]
pub struct Block {
    pub name: String,
    pub line: u32,
    pub steps: Vec<Step>,
}

struct Cursor {
    tokens: Vec<Token>,
    pos: usize,
}

impl Cursor {
    fn token(&self) -> &Token {
        &self.tokens[self.pos]
    }
    fn error(&self, text: impl Into<String>) -> CompileError {
        self.error_at(self.pos, text)
    }
    fn error_at(&self, pos: usize, text: impl Into<String>) -> CompileError {
        let loc = self.tokens[pos].loc;
        CompileError::new(text, loc.line, loc.column)
    }
    fn name(&mut self) -> Result<String, CompileError> {
        let TokenKind::Ident(name) = &self.token().kind else {
            return Err(self.error("expected identifier"));
        };
        let name = name.clone();
        self.pos += 1;
        Ok(name)
    }

    fn starts_block(&self, keyword: &str) -> bool {
        matches!(&self.token().kind, TokenKind::Ident(name) if name == keyword)
            && matches!(self.tokens.get(self.pos + 1), Some(Token { kind: TokenKind::String(_), .. }))
    }

    fn step(&mut self, keyword: &str) -> Result<Step, CompileError> {
        let start = self.pos;
        let line = self.token().loc.line;
        let name = self.name()?;
        if self.token().kind != TokenKind::Symbol("(") {
            if matches!(name.as_str(), "let" | "var" | "if" | "for" | "while" | "func" | "else") {
                return Err(self.error_at(start, format!("a {keyword} takes only command calls such as set(…), tap(…) and expect(…); `{name}` is not supported. Write the value inside expect(…), for example expect(count(state(\"items\")) == 3)")));
            }
            return Err(self.error(format!("expected '(' after {name}: each step of a {keyword} is a command call such as tap(\"id\") or expect(…)")));
        }
        self.pos += 1;
        let mut depth = 0usize;
        let mut starts_argument = true;
        let mut labels = Vec::new();
        let mut seen = HashSet::new();
        while self.token().kind != TokenKind::Eof {
            if depth == 0 && self.token().kind == TokenKind::Symbol(")") {
                self.pos += 1;
                break;
            }
            if starts_argument {
                let label = match &self.token().kind {
                    TokenKind::Ident(label)
                        if self
                            .tokens
                            .get(self.pos + 1)
                            .is_some_and(|t| t.kind == TokenKind::Symbol(":")) =>
                    {
                        Some(label.clone())
                    }
                    _ => None,
                };
                if let Some(label) = &label
                    && !seen.insert(loom_strings::canonical(label).into_owned())
                {
                    self.pos += 2;
                    return Err(self.error(format!("duplicate argument {label}")));
                }
                labels.push(label);
            }
            starts_argument = false;
            match self.token().kind {
                TokenKind::Symbol("(" | "[" | "{") => depth += 1,
                TokenKind::Symbol(")" | "]" | "}") => depth = depth.saturating_sub(1),
                TokenKind::Symbol(",") if depth == 0 => starts_argument = true,
                _ => {}
            }
            self.pos += 1;
        }
        let mut tokens = self.tokens[start..self.pos].to_vec();
        tokens[0].kind = TokenKind::Ident("fixtureArguments".into());
        let mut end = self.token().clone();
        end.kind = TokenKind::Eof;
        tokens.push(end);
        let Expr::Call(_, args, _) = Parser::new(tokens, false).expr()? else {
            return Err(self.error("expected command arguments"));
        };
        if labels.len() != args.len() {
            return Err(self.error("expected ',' or ')'"));
        }
        Ok(Step {
            name,
            line,
            arguments: labels.into_iter().zip(args).collect(),
        })
    }
}

pub fn parse(source: &str, keyword: &str) -> Result<Vec<Block>, CompileError> {
    let mut lexer = Lexer::new(source, 0, 1);
    let result = lexer.tokens().and_then(|tokens| blocks(tokens, keyword));
    result.map_err(|error| {
        match lexer.broken_string.filter(|at| (at.line, at.column) <= (error.line, error.column)) {
            Some(at) => CompileError::new("unterminated string", at.line, at.column),
            None => error,
        }
    })
}

fn blocks(tokens: Vec<Token>, keyword: &str) -> Result<Vec<Block>, CompileError> {
    let mut cursor = Cursor { tokens, pos: 0 };
    let mut blocks = Vec::new();
    let mut names = HashSet::new();
    while cursor.token().kind != TokenKind::Eof {
        let start = cursor.pos;
        let line = cursor.token().loc.line;
        if cursor.name()? != keyword {
            return Err(cursor.error_at(start, format!("expected {keyword}")));
        }
        let name = match &cursor.token().kind {
            TokenKind::String(_) if !cursor.token().interpolations.is_empty() => {
                return Err(cursor.error(format!("{keyword} name must be plain text")));
            }
            TokenKind::String(s) if !s.is_empty() => s.clone(),
            _ => return Err(cursor.error("expected a quoted name")),
        };
        if !names.insert(loom_strings::canonical(&name).into_owned()) {
            return Err(cursor.error(format!("duplicate {keyword} {name}")));
        }
        cursor.pos += 1;
        if cursor.token().kind != TokenKind::Symbol("{") {
            return Err(cursor.error("expected '{'"));
        }
        let open = cursor.pos;
        cursor.pos += 1;
        let mut steps = Vec::new();
        while cursor.token().kind != TokenKind::Symbol("}") {
            if cursor.token().kind == TokenKind::Eof || cursor.starts_block(keyword) {
                return Err(cursor.error_at(open, "expected '}': this { is never closed"));
            }
            steps.push(cursor.step(keyword)?)
        }
        cursor.pos += 1;
        blocks.push(Block { name, line, steps });
    }
    Ok(blocks)
}

pub const TEXT_EXPECT: &str =
    "expect needs a condition, not a text; write the condition without quotes";

pub fn is_text(expr: &Expr) -> bool {
    matches!(expr, Expr::Literal(Value::String(_)) | Expr::Interpolation(_))
}

pub fn check(block: &Block) -> impl Iterator<Item = (u32, String)> + '_ {
    block.steps.iter().enumerate().filter_map(|(i, step)| {
        let name = step.name.as_str();
        if matches!(name, "fixture" | "scenario") {
            (i != 0).then(|| {
                (
                    step.line,
                    format!("{name} must be the first step of a test"),
                )
            })
        } else if name == "expect"
            && matches!(step.arguments.as_slice(), [(None, e)] if is_text(e))
        {
            Some((step.line, TEXT_EXPECT.into()))
        } else if !COMMANDS.contains(&name) {
            Some((
                step.line,
                format!(
                    "unknown test command {name}; commands: {}",
                    COMMANDS.join(", ")
                ),
            ))
        } else {
            None
        }
    })
}

#[test]
fn fixture_errors_point_to_the_rejected_keyword() {
    for (keyword, wrong) in [("test", "scenario"), ("scenario", "test")] {
        let source = format!("\n  {wrong}\n    \"night\" {{}}");
        let error = parse(&source, keyword).unwrap_err();
        assert_eq!((error.line, error.column), (2, 3));
        assert_eq!(error.message, format!("expected {keyword}"));
        let source = format!("{keyword} \"night\" {{\n    let\n        w = 3\n}}");
        let error = parse(&source, keyword).unwrap_err();
        assert_eq!((error.line, error.column), (2, 5));
        assert!(error.message.contains("`let` is not supported"));
        let source = format!("{keyword} \"night\" {{\n    tap\n        \"row\"\n}}");
        let error = parse(&source, keyword).unwrap_err();
        assert_eq!((error.line, error.column), (3, 9));
        assert!(error.message.starts_with("expected '(' after tap"));
    }
}

#[test]
fn fixture_names_cannot_contain_interpolations() {
    for keyword in ["test", "scenario"] {
        let source = format!(r#"{keyword} "🌍 \(name)" {{}}"#);
        let error = parse(&source, keyword).unwrap_err();
        assert_eq!(error.message, format!("{keyword} name must be plain text"));
        assert_eq!((error.line, error.column), (1, keyword.len() as u32 + 2));
        let escaped = format!(r#"{keyword} "🌍 \\(name)" {{}}"#);
        assert_eq!(parse(&escaped, keyword).unwrap()[0].name, r"🌍 \(name)");
    }
}

#[test]
fn an_unclosed_block_or_string_is_reported_where_it_opens() {
    let next = "test \"b\" {\n    tap(\"x\")\n}\n";
    for (source, message, at) in [
        (format!("test \"a\" {{\n    tap(\"x\")\n\n{next}"), "expected '}': this { is never closed", (1, 10)),
        ("test \"a\" {\n    tap(\"x\")\n".into(), "expected '}': this { is never closed", (1, 10)),
        (format!("test \"a\" {{\n    tap(\"x)\n}}\n{next}"), "unterminated string", (2, 9)),
        (format!("test \"a\" {{\n    tap(x\")\n}}\n{next}"), "unterminated string", (2, 10)),
        (format!("test \"a {{\n    tap(\"x\")\n}}\n{next}"), "unterminated string", (1, 6)),
    ] {
        let error = parse(&source, "test").unwrap_err();
        assert_eq!((error.message.as_str(), (error.line, error.column)), (message, at), "{source}");
    }
    let lines = format!("test \"a\" {{\n    type(\"x\", \"one\ntwo\")\n}}\n{next}");
    assert_eq!(parse(&lines, "test").unwrap().len(), 2);
}
