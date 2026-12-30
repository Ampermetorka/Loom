use super::Issue;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub(crate) const NAMES: &[&str] = &[
    "fixed-text",
    "frame-work",
    "animated-layout",
    "eager-loop",
    "unscrolled-list",
    "row-height",
    "row-effect",
    "unsized-picture",
    "frame-padding",
    "dropped-modifiers",
    "invisible-button",
    "text-transition",
    "idle-clock",
    "timeline-end",
    "repeated-search",
    "string-escape",
    "bad-constant",
    "terrain-static",
    "svg",
];

pub(crate) const FORM: &str = "// loom check: allow <check>: <reason>";
const MARKER: &str = "loom check:";

struct Exemption {
    line: u32,
    column: u32,
    name: String,
    reason: String,
    own_line: bool,
}

impl Exemption {
    fn is_valid(&self) -> bool {
        !self.reason.is_empty() && NAMES.contains(&self.name.as_str())
    }
}

fn scan(text: &str) -> Vec<Exemption> {
    if !text.contains(MARKER) {
        return Vec::new();
    }
    let mut found = Vec::new();
    for (index, line) in text.split('\n').enumerate() {
        let Some(mark) = line.find(MARKER) else {
            continue;
        };
        let Some(slashes) = line[..mark].rfind("//") else {
            continue;
        };
        if !line[slashes + 2..mark].bytes().all(|b| b == b' ' || b == b'\t') {
            continue;
        }
        let before = &line[..slashes];
        if before.bytes().filter(|&b| b == b'"').count() % 2 != 0 {
            continue;
        }
        let column = (before.len() + 1) as u32;
        let rest = line[mark + MARKER.len()..].trim();
        let mut name = String::new();
        let mut reason = String::new();
        if let Some(after) = rest.strip_prefix("allow")
            && matches!(after.as_bytes().first(), Some(b' ' | b'\t'))
        {
            let after = after.trim();
            if let Some((left, right)) = after.split_once(':') {
                name = left.trim().to_owned();
                reason = right.trim().to_owned();
            } else {
                name = after.to_owned();
            }
        }
        found.push(Exemption {
            line: (index + 1) as u32,
            column,
            name,
            reason,
            own_line: before.bytes().all(|b| b == b' ' || b == b'\t'),
        });
    }
    found
}

pub(crate) fn apply(
    issues: Vec<Issue>,
    file: &Path,
    text: Option<&str>,
    mut source: impl FnMut(&Path) -> Option<String>,
) -> Vec<Issue> {
    let own = text.map(scan).unwrap_or_default();
    if own.is_empty() && !issues.iter().any(|i| i.check.is_some() && i.file != file) {
        return issues;
    }
    let mut others: HashMap<PathBuf, Vec<Exemption>> = HashMap::new();
    let mut used = HashSet::new();
    let mut kept = Vec::new();
    for issue in issues {
        if issue.severity != "warning" {
            kept.push(issue);
            continue;
        }
        let (Some(name), Some(line)) = (issue.check, issue.line) else {
            kept.push(issue);
            continue;
        };
        let same_file = issue.file == file;
        let list: &[Exemption] = if same_file {
            &own
        } else {
            others
                .entry(issue.file.clone())
                .or_insert_with(|| source(&issue.file).map(|s| scan(&s)).unwrap_or_default())
        };
        let hit = list.iter().position(|e| {
            e.is_valid() && e.name == name && (e.line == line || (e.own_line && e.line + 1 == line))
        });
        if let Some(hit) = hit {
            if same_file {
                used.insert(hit);
            }
        } else {
            kept.push(issue);
        }
    }
    for (index, exemption) in own.into_iter().enumerate() {
        if used.contains(&index) {
            continue;
        }
        let message = if !exemption.name.is_empty() && exemption.reason.is_empty() {
            format!(
                "This exemption has no reason. Say why the place is right on purpose: {FORM} (loom docs troubleshooting)"
            )
        } else if exemption.name.is_empty() {
            format!("This exemption is not written as {FORM} (loom docs troubleshooting)")
        } else if !NAMES.contains(&exemption.name.as_str()) {
            format!(
                "This exemption names {}, which is not a check that has a place. The checks are {} (loom docs troubleshooting)",
                exemption.name,
                NAMES.join(", ")
            )
        } else {
            format!(
                "This exemption matches no {} warning on its line{}, so it can go (loom docs troubleshooting)",
                exemption.name,
                if exemption.own_line { " or the next" } else { "" }
            )
        };
        kept.push(Issue {
            file: file.to_path_buf(),
            severity: "warning",
            message,
            line: Some(exemption.line),
            column: Some(exemption.column),
            fix: None,
            check: None,
        });
    }
    kept
}
