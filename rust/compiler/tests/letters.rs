#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust, compile, libraries::Libraries};

#[test]
fn letters_take_only_the_arguments_they_know() {
    let libraries = Libraries::standard();
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: true,
        pixels: false,
    };
    let compiles = |arguments: &str| compile(&format!("Physics {{ Text(\"x\").letters({arguments}) }}"), &options).is_ok();
    assert!(!compiles("bounce: 1"));
    assert!(compiles("hertz: 4, damping: 0.3, gravityScale: 0.5, collide: true"));
}
