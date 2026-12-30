#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust, libraries::Libraries};
use loom_runtime::{document::decode_with_trust, model};

fn nested(levels: usize) -> String {
    format!(
        "{}Rect()\n{}",
        "ZStack {\n".repeat(levels),
        "}\n".repeat(levels)
    )
}

fn checked(levels: usize, trust: Trust) -> Result<(), String> {
    let libraries = Libraries::standard();
    let compiled = loom_compiler::compile(
        &nested(levels),
        &Options {
            trust,
            prelude: None,
            libraries: &libraries,
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        },
    )
    .map_err(|error| error.to_string())?;
    let bytes = compiled
        .document
        .encoded()
        .map_err(|error| error.to_string())?;
    let runtime_trust = match trust {
        Trust::App => model::Trust::App,
        Trust::User => model::Trust::User,
        Trust::Untrusted => model::Trust::Untrusted,
    };
    decode_with_trust(&bytes, runtime_trust)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[test]
fn only_app_documents_may_exceed_the_standard_tree_depth() {
    std::thread::Builder::new()
        .name("in-process-depth".into())
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            let standard_depth = 64;
            let deep = standard_depth + 10;
            assert!(deep < 128);
            assert!(checked(deep, Trust::App).is_ok());
            for trust in [Trust::User, Trust::Untrusted] {
                assert!(checked(20, trust).is_ok());
                assert!(checked(deep, trust).unwrap_err().contains("tree too deep"));
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
