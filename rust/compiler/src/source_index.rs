use crate::{CompileError, Lexer, TokenKind};

pub fn scan(
    source: &str,
    mut found: impl FnMut(&str, u32),
    imported: impl FnMut(&str),
) -> Result<(), CompileError> {
    scan_calls(source, |key, _, line| found(key, line), imported)
}

pub fn scan_calls(
    source: &str,
    mut found: impl FnMut(&str, usize, u32),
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
            if opens == 1
                && let [label, colon, rest @ ..] = args
                && matches!(label.kind, TokenKind::Ident(_))
                && colon.kind == TokenKind::Symbol(":")
            {
                args = rest;
            }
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
        found(key, argument_count(rest, opens), token.loc.line);
    }
    Ok(())
}

fn argument_count(rest: &[crate::Token], opens: usize) -> usize {
    if rest[opens - 1].kind != TokenKind::Symbol(",") {
        return 0;
    }
    let mut depth = 0usize;
    let mut count = 1usize;
    let mut filled = false;
    for token in &rest[opens..] {
        if depth == 0 {
            if token.kind == TokenKind::Symbol(")") {
                break;
            }
            if token.kind == TokenKind::Symbol(",") {
                count += 1;
                filled = false;
                continue;
            }
        }
        match token.kind {
            TokenKind::Symbol("(" | "[" | "{") => depth += 1,
            TokenKind::Symbol(")" | "]" | "}") => depth = depth.saturating_sub(1),
            _ => {}
        }
        filled = true;
    }
    if filled { count } else { count - 1 }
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

#[test]
fn labeled_localization_keys_keep_their_call_lines_and_arguments() {
    let source = r#"state key = "Settings.Title"
VStack {
    Text(l10n(key: "Settings.Titel"))
    Text("📋 \(tr(key: "Menu.Open"))")
    Text(l10nPlural(
        key: ("Chat.Members"), count: 2))
    Text(l10n(key: key))
    Text(l10n(key: "Prefix." + key))
}"#;
    let mut calls = Vec::new();
    scan_calls(source, |key, count, line| calls.push((key.to_owned(), count, line)), |_| {}).unwrap();
    assert_eq!(
        calls,
        [("Settings.Titel".into(), 0, 3), ("Menu.Open".into(), 0, 4), ("Chat.Members_other".into(), 1, 5)]
    );
}
