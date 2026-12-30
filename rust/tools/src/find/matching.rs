use loom_strings::{canonical, characters, order};
use std::collections::HashMap;

fn boundary(text: &str, at: usize) -> bool {
    if at == 0 || at == text.len() || text.is_ascii() && !text.contains('\r') {
        return true;
    }
    let mut end = 0;
    characters(text).any(|character| {
        end += character.len();
        end == at
    })
}

fn contains(text: &str, word: &str) -> bool {
    if text.is_ascii() && !text.contains('\r') {
        return text.contains(word);
    }
    let (mut start, mut end) = (0, 0);
    let mut ends = characters(text);
    for character in characters(text) {
        if text[start..].starts_with(word) {
            let target = start + word.len();
            while end < target {
                let Some(character) = ends.next() else { return false };
                end += character.len();
            }
            if end == target {
                return true;
            }
        }
        start += character.len();
    }
    false
}

fn words(text: &str) -> Vec<&str> {
    let mut result = Vec::new();
    let (mut start, mut at) = (0, 0);
    for character in characters(text) {
        if matches!(character, " " | ".") {
            if start < at {
                result.push(&text[start..at]);
            }
            start = at + character.len();
        }
        at += character.len();
    }
    if start < at {
        result.push(&text[start..at]);
    }
    result
}

pub fn matching<'a>(
    query: &str,
    table: &'a HashMap<String, String>,
    limit: usize,
) -> Vec<(&'a str, &'a str)> {
    let compact = canonical(&query.to_lowercase()).into_owned();
    let words = words(&compact);
    if words.is_empty() || limit == 0 {
        return vec![];
    }
    let mut strong = 0;
    let mut matches = vec![];
    'entry: for (name, text) in table {
        let lower = name.to_lowercase();
        let key = canonical(&lower);
        let prefix = key.starts_with(&compact) && boundary(&key, compact.len());
        let mut value = None;
        for &word in &words {
            if !contains(&key, word) {
                if strong >= limit && !prefix {
                    continue 'entry;
                }
                let body =
                    value.get_or_insert_with(|| canonical(&text.to_lowercase()).into_owned());
                if !contains(body, word) {
                    continue 'entry;
                }
            }
        }
        let rank = if prefix {
            0
        } else if value.is_none() {
            1
        } else {
            2
        };
        if rank < 2 {
            strong += 1
        }
        matches.push((
            rank,
            characters(name).count(),
            name.as_str(),
            text.as_str(),
        ))
    }
    let by_rank = |a: &(usize, usize, &str, &str), b: &(usize, usize, &str, &str)| {
        // Canonically equivalent keys can have different bytes in a Rust map.
        (a.0, a.1).cmp(&(b.0, b.1)).then_with(|| order(a.2, b.2)).then_with(|| a.2.cmp(b.2))
    };
    if matches.len() > limit {
        matches.select_nth_unstable_by(limit, by_rank);
        matches.truncate(limit)
    }
    matches.sort_unstable_by(by_rank);
    matches.into_iter().map(|(_, _, k, v)| (k, v)).collect()
}
