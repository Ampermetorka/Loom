use super::{Issue, Report};
use std::{
    collections::{BTreeSet, HashMap},
    path::Path,
};

pub(super) fn check(
    source: &str,
    file: &Path,
    strings: &HashMap<String, String>,
    report: &mut Report,
) {
    unknown(source, strings, |text, line| {
        let mut issue = Issue::new(file, "error", text);
        issue.line = Some(line);
        report.issues.push(issue);
    });
    if strings.is_empty() || !(source.contains("l10n") || source.contains("tr")) {
        return;
    }
    let mut found = Vec::new();
    let _ = loom_compiler::source_index::scan_calls(
        source,
        |key, values, line| {
            let Some(text) = strings.get(key) else { return };
            let needed = values_needed(text);
            if values > 0 && values < needed {
                let mut issue = Issue::new(
                    file,
                    "warning",
                    format!(
                        "the text of \"{key}\" needs {needed} values, but this call gives {values}, so it does not show in full"
                    ),
                );
                issue.line = Some(line);
                issue.check = Some("localization-arguments");
                found.push(issue);
            }
        },
        |_| {},
    );
    report.issues.extend(found);
}

fn values_needed(text: &str) -> usize {
    let mut positions = BTreeSet::new();
    let (mut index, mut unnumbered, mut highest) = (0usize, 0usize, 0usize);
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        rest = &rest[start + 1..];
        if let Some(after) = rest.strip_prefix('%') {
            rest = after;
            continue;
        }
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let (number, conversion) = match rest[digits..].strip_prefix('$') {
            Some(conversion) => (rest[..digits].parse::<usize>().ok(), conversion),
            None => (None, rest),
        };
        if !conversion.starts_with(['@', 'd', 'f']) {
            continue;
        }
        if number.is_none() {
            unnumbered += 1;
        }
        positions.insert(number.unwrap_or(index));
        highest = highest.max(number.unwrap_or(unnumbered));
        index += 1;
        rest = &conversion[1..];
    }
    positions.len().min(highest)
}

pub(crate) fn unknown(
    source: &str,
    strings: &HashMap<String, String>,
    mut found: impl FnMut(String, u32),
) {
    if strings.is_empty() || !(source.contains("l10n") || source.contains("tr")) {
        return;
    }
    let _ = loom_compiler::source_index::scan(
        source,
        |key, line| {
            if !strings.contains_key(key) {
                found(format!("unknown localization key {key}"), line);
            }
        },
        |_| {},
    );
}
