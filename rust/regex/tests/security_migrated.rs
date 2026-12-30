#![forbid(unsafe_code)]

use loom_regex::{extract, find_all, matches};
use std::collections::HashSet;
use std::time::{Duration, Instant};

#[test]
fn regex_work_budget_never_returns_a_cut_off_match() {
    let input = "a".repeat(3000);
    let pattern = "a*".repeat(8);
    assert_eq!(extract(&input, &pattern, 0), Some(input.as_str()));
    assert_eq!(find_all(&input, &pattern, 64, 0), Some(vec![input.as_str(), ""]));
    assert_eq!(extract("aaaa", &pattern, 0), Some("aaaa"));

    let repeated = "x<".repeat(1500);
    let found = find_all(&repeated, "<.*>|x", 64, 0).unwrap();
    let unique: HashSet<&str> = found.iter().copied().collect();
    assert_eq!(unique, HashSet::from(["x"]));
    assert!(found.len() < 64);
}

#[test]
fn regex_worst_cases_are_linear() {
    let input = format!("{}!", "a".repeat(4000));
    let started = Instant::now();
    for pattern in ["^(a+)+$", "^(a|a)*$", "(a*)*b", "^(a|aa)+$", "^((a?)*)*$"] {
        assert_eq!(matches(&input, pattern), Some(false), "{pattern}");
    }
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(matches(&input, &"(".repeat(200)), None);
    assert_eq!(matches(&"a".repeat(5000), "a"), None);

    let started_extract = Instant::now();
    assert_eq!(extract(&input, "(a+)+b", 0), None);
    assert_eq!(find_all(&input, "(a+)+b", 16, 0), Some(vec![]));
    assert!(started_extract.elapsed() < Duration::from_secs(1));
    assert_eq!(find_all(&"a".repeat(5000), "a", 64, 0), None);
}
