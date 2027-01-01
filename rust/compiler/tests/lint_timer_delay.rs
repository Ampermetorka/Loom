#![forbid(unsafe_code)]
use loom_compiler::{Options, Trust, check, libraries::Libraries};

fn warnings(timer: &str, trust: Trust) -> Vec<String> {
    let libraries = Libraries::standard();
    let options = Options { trust, prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: true, pixels: false };
    let source = format!("state shown = 0\nstate wait = 1\nButton(\"Go\") {{\n    {timer} {{ shown += 1 }}\n}}");
    let compiled = check(&source, &options, &mut || {}).unwrap();
    compiled.warnings.into_iter().map(|w| w.message).collect()
}

fn problem(name: &str, limit: u32, seconds: &str) -> String {
    format!("{name} takes 0 to {limit} seconds, so with {seconds} its block never runs")
}

#[test]
fn a_delay_outside_the_limit_is_reported() {
    for (timer, expected) in [
        ("after(-1)", problem("after", 3600, "-1")),
        ("after(5000)", problem("after", 3600, "5000")),
        ("every(-0.5)", problem("every", 3600, "-0.5")),
        ("debounce(\"k\", 10000)", problem("debounce", 3600, "10000")),
        ("throttle(\"k\", -2)", problem("throttle", 3600, "-2")),
    ] {
        assert_eq!(warnings(timer, Trust::App), [expected], "{timer}");
    }
    assert_eq!(warnings("after(600)", Trust::User), [problem("after", 300, "600")]);
}

#[test]
fn a_delay_that_can_run_is_not_reported() {
    for timer in ["after(0)", "after(0.5)", "every(0)", "after(3600)", "after(wait)", "after(wait - 5)", "after(-wait)", "after(wait > 0 ? wait : -1)"] {
        let found = warnings(timer, Trust::App);
        assert!(found.is_empty(), "{timer}: {found:?}");
    }
    assert!(warnings("after(300)", Trust::User).is_empty());
}
