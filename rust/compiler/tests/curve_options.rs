#![forbid(unsafe_code)]

use loom_compiler::libraries::Libraries;
use loom_compiler::{CompileError, Compiled, Options, compile};

fn compiled(source: &str) -> Result<Compiled, CompileError> {
    let libraries = Libraries::standard();
    compile(
        source,
        &Options {
            trust: loom_compiler::Trust::App,
            prelude: None,
            libraries: &libraries,
            resolver: None,
            source_id: None,
            lints: true,
            pixels: false,
        },
    )
}

fn warnings(curve: &str) -> Vec<String> {
    let source = format!("state on = false\nText(\"a\").opacity(on ? 1 : 0).animation({curve}, value: on)");
    compiled(&source).unwrap().warnings.into_iter().map(|w| w.message).collect()
}

#[test]
fn a_misspelled_curve_argument_is_reported() {
    for (curve, label) in [(".easeInOut(duraton: 0.2)", "duraton"), (".spring(respons: 2)", "respons")] {
        let found = warnings(curve);
        assert!(found.iter().any(|w| w.contains(&format!("has no {label}:"))), "{curve}: {found:?}");
    }
    for curve in [".easeInOut(duration: 0.2, delay: 0.1)", ".spring(response: 0.4, bounce: 0.2)", ".spring(0.4)"] {
        assert!(warnings(curve).is_empty(), "{curve}: {:?}", warnings(curve));
    }
}
