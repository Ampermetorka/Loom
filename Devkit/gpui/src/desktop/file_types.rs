use std::{collections::HashMap, fs, path::Path};

#[derive(Clone, Debug)]
struct Rule {
    weight: i64,
    length: usize,
    kind: String,
    database: usize,
}

fn best<'a>(first: Option<&'a Rule>, second: Option<&'a Rule>) -> Option<&'a Rule> {
    match (first, second) {
        (Some(first), Some(second)) => {
            let higher = (first.weight, first.length, second.database) < (second.weight, second.length, first.database);
            Some(if higher { second } else { first })
        }
        _ => first.or(second),
    }
}

fn keep(rules: &mut HashMap<String, Rule>, key: String, rule: Rule) {
    if let Some(winner) = best(rules.get(&key), Some(&rule)).cloned() {
        rules.insert(key, winner);
    }
}

#[derive(Default)]
struct Index {
    names: HashMap<String, Rule>,
    suffixes: HashMap<String, Rule>,
    patterns: Vec<(Vec<char>, Rule)>,
}

impl Index {
    fn add(&mut self, glob: &str, rule: Rule) {
        let wild = |text: &str| text.contains(['*', '?', '[']);
        if !wild(glob) {
            keep(&mut self.names, glob.into(), rule);
        } else if let Some(suffix) = glob.strip_prefix('*').filter(|suffix| suffix.starts_with('.') && !wild(suffix)) {
            keep(&mut self.suffixes, suffix.into(), rule);
        } else {
            self.patterns.push((glob.chars().collect(), rule));
        }
    }

    fn best_glob(&self, name: &str) -> Option<&Rule> {
        let letters: Vec<char> = name.chars().collect();
        let suffixes = name.match_indices('.').map(|(dot, _)| self.suffixes.get(&name[dot..]));
        let patterns = self.patterns.iter().map(|(glob, rule)| matches(glob, &letters).then_some(rule));
        suffixes.chain(patterns).fold(None, best)
    }
}

fn matches(pattern: &[char], name: &[char]) -> bool {
    let (mut glob, mut letter, mut star) = (0, 0, None);
    while letter < name.len() {
        if pattern.get(glob) == Some(&'*') {
            star = Some((glob + 1, letter));
            glob += 1;
        } else if let Some(next) = step(pattern, glob, name[letter]) {
            glob = next;
            letter += 1;
        } else if let Some((after, from)) = star {
            star = Some((after, from + 1));
            glob = after;
            letter = from + 1;
        } else {
            return false;
        }
    }
    pattern[glob..].iter().all(|&rest| rest == '*')
}

fn step(pattern: &[char], at: usize, letter: char) -> Option<usize> {
    match *pattern.get(at)? {
        '?' => Some(at + 1),
        '\\' => (pattern.get(at + 1) == Some(&letter)).then_some(at + 2),
        '[' => match set(pattern, at + 1, letter) {
            Some((found, end)) => found.then_some(end),
            None => (letter == '[').then_some(at + 1),
        },
        other => (other == letter).then_some(at + 1),
    }
}

fn set(pattern: &[char], mut at: usize, letter: char) -> Option<(bool, usize)> {
    let negated = matches!(pattern.get(at), Some('!' | '^'));
    at += usize::from(negated);
    let start = at;
    let mut found = false;
    loop {
        let mut low = *pattern.get(at)?;
        if low == ']' && at > start {
            return Some((found != negated, at + 1));
        }
        if low == '['
            && pattern.get(at + 1) == Some(&':')
            && let Some((name, end)) = class(pattern, at + 2)
        {
            match in_class(&name, letter) {
                Some(has) => found |= has,
                None if !found => return Some((false, at)),
                None => {}
            }
            at = end;
            continue;
        }
        if low == '\\' {
            at += 1;
            low = *pattern.get(at)?;
        }
        match (pattern.get(at + 1), pattern.get(at + 2)) {
            (Some('-'), Some(&'\\')) => {
                let high = *pattern.get(at + 3)?;
                found |= (low..=high).contains(&letter);
                at += 4;
            }
            (Some('-'), Some(&high)) if high != ']' => {
                found |= (low..=high).contains(&letter);
                at += 3;
            }
            _ => {
                found |= low == letter;
                at += 1;
            }
        }
    }
}

fn class(pattern: &[char], at: usize) -> Option<(String, usize)> {
    let end = at + pattern[at..].iter().take_while(|letter| matches!(letter, 'a'..='y')).count();
    pattern[end..].starts_with(&[':', ']']).then(|| (pattern[at..end].iter().collect(), end + 2))
}

fn in_class(class: &str, letter: char) -> Option<bool> {
    Some(match class {
        "alnum" => letter.is_ascii_alphanumeric(),
        "alpha" => letter.is_ascii_alphabetic(),
        "blank" => matches!(letter, ' ' | '\t'),
        "cntrl" => letter.is_ascii_control(),
        "digit" => letter.is_ascii_digit(),
        "graph" => letter.is_ascii_graphic(),
        "lower" => letter.is_ascii_lowercase(),
        "print" => matches!(letter, ' '..='~'),
        "punct" => letter.is_ascii_punctuation(),
        "space" => matches!(letter, ' ' | '\t'..='\r'),
        "upper" => letter.is_ascii_uppercase(),
        "xdigit" => letter.is_ascii_hexdigit(),
        _ => return None,
    })
}

fn glob_fields(line: &str) -> Option<([&str; 3], Option<&str>)> {
    let (weight, rest) = line.split_once(':')?;
    let (kind, pattern) = rest.split_once(':')?;
    let mut rest = pattern;
    while let Some((before, after)) = rest.split_once(':') {
        if before.ends_with('[')
            && let Some((name, tail)) = after.split_once(":]")
            && name.bytes().all(|byte| byte.is_ascii_alphabetic())
        {
            rest = tail;
            continue;
        }
        let glob = &pattern[..pattern.len() - after.len() - 1];
        return Some(([weight, kind, glob], after.split(':').next()));
    }
    Some(([weight, kind, pattern], None))
}

#[derive(Default)]
pub(super) struct FileTypes {
    sensitive: Index,
    insensitive: Index,
}

impl FileTypes {
    pub(super) fn new<'a>(databases: impl IntoIterator<Item = &'a str>) -> Self {
        let mut types = Self::default();
        let mut overridden = Vec::<String>::new();
        for (order, database) in databases.into_iter().enumerate() {
            let Ok(text) = fs::read_to_string(Path::new(database).join("mime/globs2")) else { continue };
            let mut overrides = Vec::new();
            let mut previous_sensitive = None;
            for line in text.split('\n').filter(|line| !line.is_empty() && !line.starts_with('#')) {
                let Some((fields, flags)) = glob_fields(line) else {
                    previous_sensitive = None;
                    continue;
                };
                let case_sensitive = flags.is_some_and(|flags| flags.split(',').any(|flag| flag == "cs"));
                let twin = flags.is_none() && previous_sensitive == Some(fields);
                previous_sensitive = case_sensitive.then_some(fields);
                if twin {
                    continue;
                }
                if fields[2] == "__NOGLOBS__" {
                    overrides.push(fields[1].to_string());
                } else if !overridden.iter().any(|kind| kind == fields[1]) {
                    types.add(&fields, order, case_sensitive);
                }
            }
            overridden.append(&mut overrides);
        }
        types
    }

    pub(super) fn kind(&self, name: &str) -> Option<&str> {
        let folded = name.to_lowercase();
        best(self.sensitive.names.get(name), self.insensitive.names.get(&folded))
            .or_else(|| best(self.sensitive.best_glob(name), self.insensitive.best_glob(&folded)))
            .map(|rule| rule.kind.as_str())
    }

    fn add(&mut self, fields: &[&str], database: usize, case_sensitive: bool) {
        let (Ok(weight), glob) = (fields[0].parse(), fields[2]) else { return };
        if glob.is_empty() {
            return;
        }
        let rule = Rule { weight, length: glob.chars().count(), kind: fields[1].into(), database };
        if case_sensitive {
            self.sensitive.add(glob, rule);
        } else {
            self.insensitive.add(&glob.to_lowercase(), rule);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::test_folder::TestFolder;

    #[test]
    fn file_types_prefer_weight_then_the_longer_pattern() {
        let root = TestFolder::new();
        root.write(
            "user/mime/globs2",
            "# comment\n50:application/gzip:*.gz\n50:application/x-compressed-tar:*.tar.gz\n50:text/x-csrc:*.c\n50:text/x-c++src:*.C:cs\n\
             50:text/x-makefile:makefile\n10:text/x-readme:README*\n50:application/pdf:*.pdf\n60:image/x-special:*.[ab]x\nbroken\n50:text/none:",
        );
        root.write("system/mime/globs2", "50:application/other:*.pdf\n50:text/plain:*.txt\n");
        let folders = ["user", "missing", "system"].map(|name| root.path(name));
        let types = FileTypes::new(folders.iter().map(String::as_str));
        for (name, kind) in [
            ("a.tar.gz", "application/x-compressed-tar"),
            ("b.GZ", "application/gzip"),
            ("x.c", "text/x-csrc"),
            ("x.C", "text/x-c++src"),
            ("Makefile", "text/x-makefile"),
            ("README.txt", "text/plain"),
            ("README", "text/x-readme"),
            ("Отчёт.PDF", "application/pdf"),
            ("q.bx", "image/x-special"),
        ] {
            assert_eq!(types.kind(name), Some(kind), "{name}");
        }
        for name in ["file", "file.unknown", "pdf", ""] {
            assert_eq!(types.kind(name), None, "{name}");
        }
    }

    #[test]
    fn file_types_keep_named_classes_in_the_pattern_before_the_flags() {
        let root = TestFolder::new();
        root.write(
            "data/mime/globs2",
            "50:text/plain:*.txt\n80:text/x-report:Report-[[:digit:][:upper:]].txt:cs\n70:text/x-log:log-[[:digit:]].txt\n",
        );
        let data = root.path("data");
        let types = FileTypes::new([data.as_str()]);
        assert_eq!(types.kind("Report-3.txt"), Some("text/x-report"));
        assert_eq!(types.kind("Report-A.txt"), Some("text/x-report"));
        assert_eq!(types.kind("Report-a.txt"), Some("text/plain"));
        assert_eq!(types.kind("report-3.txt"), Some("text/plain"));
        assert_eq!(types.kind("LOG-5.txt"), Some("text/x-log"));
    }

    #[test]
    fn file_types_ignore_lower_priority_globs_only_for_the_overridden_type() {
        let root = TestFolder::new();
        root.write("user/mime/globs2", "50:text/x-diff:*.local");
        root.write("site/mime/globs2", "0:text/x-diff:__NOGLOBS__\n50:text/x-diff:*.diff\n0:text/x-old:__NOGLOBS__");
        root.write(
            "system/mime/globs2",
            "50:text/x-diff:*.patch\n50:text/x-diff:PATCH:cs\n50:text/x-diff:patch-*\n50:text/x-old:*.old\n40:text/plain:*.old",
        );
        let folders = ["user", "site", "system"].map(|name| root.path(name));
        let types = FileTypes::new(folders.iter().map(String::as_str));
        assert_eq!(types.kind("change.local"), Some("text/x-diff"));
        assert_eq!(types.kind("change.diff"), Some("text/x-diff"));
        assert_eq!(types.kind("change.patch"), None);
        assert_eq!(types.kind("PATCH"), None);
        assert_eq!(types.kind("patch-1"), None);
        assert_eq!(types.kind("notes.old"), Some("text/plain"));
    }

    #[test]
    fn file_types_rank_case_sensitive_and_insensitive_matches_together() {
        let root = TestFolder::new();
        root.write(
            "data/mime/globs2",
            "55:text/plain:*.txt\n50:text/x-cmake:cmakelists.txt\n50:application/gzip:*.gz\n50:application/x-compressed-tar:*.tar.gz\n\
             50:text/x-csrc:*.c\n50:text/x-c++src:*.C:cs\n60:text/x-readme:README-*\n80:application/x-trace:*.TRACE\n\
             90:application/x-special:*.TRACE:cs\n50:application/x-core:core:cs\n50:application/x-core:core\n",
        );
        root.write("system/mime/globs2", "50:text/x-system-cmake:cmakelists.txt:cs\n");
        let folders = ["data", "system"].map(|name| root.path(name));
        let types = FileTypes::new(folders.iter().map(String::as_str));
        for (name, kind) in [
            ("CMakeLists.txt", "text/x-cmake"),
            ("cmakelists.txt", "text/x-cmake"),
            ("backup.TAR.gz", "application/x-compressed-tar"),
            ("main.C", "text/x-c++src"),
            ("main.c", "text/x-csrc"),
            ("readme-guide.txt", "text/x-readme"),
            ("boot.TRACE", "application/x-special"),
            ("boot.Trace", "application/x-trace"),
            ("core", "application/x-core"),
        ] {
            assert_eq!(types.kind(name), Some(kind), "{name}");
        }
        assert_eq!(types.kind("CORE"), None);
    }

    #[test]
    fn a_pattern_matches_as_fnmatch_without_flags() {
        let found = |pattern: &str, name: &str| {
            matches(&pattern.chars().collect::<Vec<_>>(), &name.chars().collect::<Vec<_>>())
        };
        for (pattern, name) in [("*.anim[1-9j]", "a.anim7"), ("*.anim[1-9j]", "a.animj"), ("*.t??", "x/y.tgz"), ("[!a]b", "cb"), ("[]x]", "]"), ("a[", "a["), ("\\*a", "*a"), ("*a*b", "xaxab")] {
            assert!(found(pattern, name), "{pattern} {name}");
        }
        for (pattern, name) in [("*.anim[1-9j]", "a.anim0"), ("?", ""), ("[^a]b", "ab"), ("a*b", "acbc"), ("\\*a", "xa")] {
            assert!(!found(pattern, name), "{pattern} {name}");
        }
    }

    #[test]
    fn a_set_unescapes_the_end_of_a_range() {
        let found = |pattern: &str, name: &str| {
            matches(&pattern.chars().collect::<Vec<_>>(), &name.chars().collect::<Vec<_>>())
        };
        for (pattern, name) in [
            ("*.[a-\\z]", "a.m"),
            ("*.[a-\\z]", "a.z"),
            ("*.[A-\\\\]", "a.B"),
            ("*.[A-\\\\]", "a.\\"),
            ("*.[A-\\]]", "a.]"),
            ("*.[A-\\]]", "a.B"),
            ("*.[\\]-\\_]", "a.^"),
            ("*.[+-\\-]", "a.,"),
            ("[a-\\z", "[a-z"),
        ] {
            assert!(found(pattern, name), "{pattern} {name}");
        }
        for (pattern, name) in [
            ("*.[a-\\z]", "a.\\"),
            ("*.[A-\\\\]", "a.a"),
            ("*.[a-\\\\]", "a.\\"),
            ("*.[A-\\]]", "a.B]"),
            ("*.[a-\\]]", "a.]"),
            ("*.[a-\\]", "a.]"),
            ("*.[a-\\]", "a.a"),
        ] {
            assert!(!found(pattern, name), "{pattern} {name}");
        }
        assert_eq!(set(&['a', '-', '\\'], 0, 'a'), None);
    }

    #[test]
    fn a_set_reads_named_classes_as_fnmatch_does() {
        let found = |pattern: &str, name: &str| {
            matches(&pattern.chars().collect::<Vec<_>>(), &name.chars().collect::<Vec<_>>())
        };
        for (class, inside, outside) in [
            ("alnum", "a7", "_"),
            ("alpha", "aZ", "7"),
            ("blank", " \t", "\n"),
            ("cntrl", "\u{1}\u{7f}", "a"),
            ("digit", "09", "a"),
            ("graph", "a~", " "),
            ("lower", "az", "A"),
            ("print", " ~", "\t"),
            ("punct", "._", "a"),
            ("space", " \t\n\u{b}\r", "a"),
            ("upper", "AZ", "a"),
            ("xdigit", "9fF", "g"),
        ] {
            let (one, not_one) = (format!("[[:{class}:]]"), format!("[![:{class}:]]"));
            for letter in inside.chars().map(String::from) {
                assert!(found(&one, &letter) && !found(&not_one, &letter), "{class} {letter:?}");
            }
            for letter in outside.chars().map(String::from) {
                assert!(!found(&one, &letter) && found(&not_one, &letter), "{class} {letter:?}");
            }
        }
        for (pattern, name) in [
            ("*.[[:digit:][:upper:]_]", "a.7"),
            ("*.[[:digit:][:upper:]_]", "a.Q"),
            ("*.[[:digit:][:upper:]_]", "a._"),
            ("[^[:space:]-]x", "ax"),
            ("[a[:foo:]]", "a"),
            ("[[:zeta:]]", "z]"),
            ("[:alpha:]", "h"),
            ("[[:alpha]", "a"),
        ] {
            assert!(found(pattern, name), "{pattern} {name}");
        }
        for (pattern, name) in [
            ("*.[[:digit:][:upper:]_]", "a.q"),
            ("[^[:space:]-]x", "-x"),
            ("[[:foo:]]", "f"),
            ("[![:foo:]]", "f"),
            ("[[:foo:]a]", "a"),
            ("[[:Alpha:]]", "a"),
            ("[:alpha:]", "b"),
        ] {
            assert!(!found(pattern, name), "{pattern} {name}");
        }
    }
}
