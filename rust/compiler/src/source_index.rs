use crate::{CompileError, Lexer, TokenKind};

pub fn scan(
    source: &str,
    mut found: impl FnMut(&str, u32),
    mut imported: impl FnMut(&str),
) -> Result<(), CompileError> {
    let tokens = Lexer::new(source, 0, 1).tokens()?;
    for pair in tokens.windows(2) {
        if let (TokenKind::Ident(name), TokenKind::Ident(library)) = (&pair[0].kind, &pair[1].kind)
            && name == "import"
        {
            imported(library);
        }
    }
    let mut stack = vec![(tokens, 0)];
    while let Some((tokens, cursor)) = stack.last_mut() {
        let i = *cursor;
        let Some(token) = tokens.get(i) else {
            stack.pop();
            continue;
        };
        *cursor += 1;
        if let TokenKind::String(text) = &token.kind {
            let inner = text
                .split('\u{1}')
                .skip(1)
                .zip(&token.interpolations)
                .filter_map(|(part, loc)| {
                    let expr = part.split('\u{2}').next()?;
                    Lexer::new(expr, 0, loc.line).tokens().ok().map(|t| (t, 0))
                })
                .collect::<Vec<_>>();
            stack.extend(inner.into_iter().rev());
            continue;
        }
        let TokenKind::Ident(name) = &token.kind else {
            continue;
        };
        if !matches!(name.as_str(), "l10n" | "tr" | "l10nPlural")
            || i > 0 && tokens[i - 1].kind == TokenKind::Symbol(".")
        {
            continue;
        }
        let mut args = &tokens[i + 1..];
        let mut opens = 0;
        while args.first().is_some_and(|t| t.kind == TokenKind::Symbol("(")) {
            opens += 1;
            args = &args[1..];
        }
        let Some((literal, rest)) = args.split_first() else {
            continue;
        };
        let TokenKind::String(key) = &literal.kind else {
            continue;
        };
        if opens == 0
            || key.contains('\u{1}')
            || rest.len() < opens
            || !rest[..opens - 1].iter().all(|t| t.kind == TokenKind::Symbol(")"))
            || !matches!(rest[opens - 1].kind, TokenKind::Symbol(")" | ","))
        {
            continue;
        }
        let plural;
        let key = if name == "l10nPlural" && !key.ends_with("_other") {
            plural = format!("{key}_other");
            &plural
        } else {
            key
        };
        found(key, token.loc.line);
    }
    Ok(())
}

#[test]
fn grouped_localization_keys_are_still_literals() {
    let source = r#"Text(l10n(("Missing")))
Text(tr((("Done"))))
Text(l10nPlural(("Files"), count))
Text(l10n(("Prefix") + suffix))
Text(l10n((key)))
Text(host.tr(("Skip")))"#;
    let mut keys = Vec::new();
    scan(source, |key, line| keys.push((key.to_owned(), line)), |_| {}).unwrap();
    assert_eq!(keys, [("Missing".into(), 1), ("Done".into(), 2), ("Files_other".into(), 3)]);
}
