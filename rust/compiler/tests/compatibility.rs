#![forbid(unsafe_code)]

use loom_compiler::{Document, Options, Trust, compile, libraries::Libraries};

fn compile_page(source: &str) -> Result<Document, String> {
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    compile(source, &options).map(|c| c.document).map_err(|e| e.to_string())
}

#[test]
fn recursive_components_finish_reading_the_visible_branch_before_checking_it() {
    for body in [
        r#"if n > 0 { Text("\(n)") Steps(n - 1) }"#,
        r#"if n == 0 { Text("0") } else { Text("\(n)") Steps(n - 1) }"#,
    ] {
        compile_page(&format!("component Steps(n) {{ {body} }}\nVStack {{ Steps(3) }}")).unwrap();
    }
}
