#![forbid(unsafe_code)]

use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, Trust, compile};

#[test]
fn clock_advice_matches_the_time_functions_available_to_the_page() {
    let libraries = Libraries::standard();
    let messages = |source: &str, trust| {
        let options = Options {
            trust,
            prelude: None,
            libraries: &libraries,
            resolver: None,
            source_id: None,
            lints: true,
            pixels: false,
        };
        compile(&format!("import time\n{source}"), &options)
            .map(|page| page.warnings.into_iter().map(|w| w.message).collect::<Vec<_>>())
    };
    let now = "state clock = 0 from time.now(1000)\nText(\"a\")";
    let tick = "state clock = 0 from time.tick(1000)\nText(\"a\")";
    let start = " keeps waking the app for as long as the screen is open and uses its battery, but nothing on the screen reads the state clock. ";
    let end = ", with true as the condition if it is right on purpose";
    assert_eq!(
        messages(now, Trust::App).unwrap(),
        [format!(
            "time.now{start}If your host has a current-time function, read it in the action and remove this state (time.media() for an elapsed time). Otherwise pass when the clock should run, by position: time.now(interval, condition){end}"
        )]
    );
    assert_eq!(
        messages(tick, Trust::App).unwrap(),
        [format!(
            "time.tick{start}For an elapsed time read time.media() in the action and remove this state. Otherwise pass when the clock should run, by position: time.tick(interval, 0, 0, condition){end}"
        )]
    );
    assert_eq!(
        messages(now, Trust::User).unwrap(),
        [format!(
            "time.now{start}If your host has a current-time function, read it in the action and remove this state. Otherwise pass when the clock should run, by position: time.now(interval, condition){end}"
        )]
    );
    assert_eq!(
        messages(tick, Trust::User).unwrap(),
        [format!(
            "time.tick{start}Pass when the clock should run, by position: time.tick(interval, 0, 0, condition){end}"
        )]
    );
    let error = messages("state at = 0\non save() { at = time.media() }\nText(\"a\")", Trust::User).unwrap_err();
    assert_eq!(error.to_string(), "3:18: time.media needs app access; this document is user");
}

#[test]
fn the_first_example_of_the_guide_warns_and_the_second_does_not() {
    let guide = include_str!("../../../Sources/LoomCompiler/Docs/state.md").replace("\r\n", "\n");
    let section = guide.split_once("### A clock nothing reads").unwrap().1;
    let libraries = Libraries::standard();
    let options =
        Options { trust: Trust::App, prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: true, pixels: false };
    let blocks = section.split("```loom\n").skip(1).map(|block| block.split_once("```").unwrap().0);
    assert_eq!(blocks.map(|block| compile(block, &options).unwrap().warnings.len()).collect::<Vec<_>>(), [1, 0]);
}
