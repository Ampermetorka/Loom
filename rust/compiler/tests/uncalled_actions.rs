#![forbid(unsafe_code)]

use loom_compiler::libraries::Libraries;
use loom_compiler::{CompileError, Compiled, Options, compile};

fn checked(source: &str) -> Result<Compiled, CompileError> {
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

#[test]
fn a_func_that_nothing_calls_is_checked_as_a_called_one() {
    for body in ["n = nope", "nope = 1", "coount([1])", "dismis()"] {
        let unused = format!("state n = 0\nfunc later() {{ {body} }}\nText(\"ok\")");
        let used = format!("state n = 0\nfunc later() {{ {body} }}\nButton(\"b\") {{ later() }}");
        let unused = checked(&unused).err().unwrap_or_else(|| panic!("{body}"));
        let used = checked(&used).err().unwrap();
        assert_eq!((unused.message, unused.line), (used.message, used.line));
    }
}

#[test]
fn a_correct_func_that_nothing_calls_leaves_the_document_alone() {
    for (start, body) in [("0", "n = n + x"), ("\"\"", "n = focusedField")] {
        let source = format!("state n = {start}\nfunc later(x: int) {{ {body} }}\nText(\"ok\")");
        let plain = checked(&format!("state n = {start}\nText(\"ok\")")).unwrap();
        let found = checked(&source).unwrap().document.encoded().unwrap();
        assert_eq!(found, plain.document.encoded().unwrap(), "{body}");
    }
}

#[test]
fn a_pixel_length_in_a_func_that_nothing_calls_leaves_the_document_alone() {
    let libraries = Libraries::standard();
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: true,
        pixels: true,
    };
    let plain = compile("state n: px = 0\nText(\"ok\")", &options).unwrap();
    let found = compile("state n: px = 0\nfunc later() { n = 7px }\nText(\"ok\")", &options).unwrap();
    assert_eq!(found.document.encoded().unwrap(), plain.document.encoded().unwrap());
}

#[test]
fn many_funcs_that_nothing_calls_do_not_use_up_the_generated_actions() {
    let funcs: String = (0..5000).map(|i| format!("func f{i}() {{ n = n + 1 }}\n")).collect();
    checked(&format!("state n = 0\n{funcs}Text(\"ok\")")).unwrap();
}
