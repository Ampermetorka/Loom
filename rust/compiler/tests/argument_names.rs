#![forbid(unsafe_code)]

use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, compile};

fn message(source: &str) -> String {
    let libraries = Libraries::standard();
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    compile(source, &options).err().map_or_else(String::new, |error| error.message)
}

#[test]
fn a_misspelled_argument_is_named_with_its_near_name() {
    for (source, expected) in [
        ("VStack(spacng: 4) { Text(\"a\") }", "unknown argument spacng (did you mean spacing:?)"),
        ("HStack(alignmnt: \"top\") { Text(\"a\") }", "unknown argument alignmnt (did you mean alignment:?)"),
        ("CheckBox(mixd: true)", "unknown argument mixd (did you mean mixed:?)"),
        ("Rect().frame(widht: 20)", "unknown modifier argument .frame(widht:) (did you mean width:?)"),
        ("Rect().padding(horizontl: 2)", "unknown modifier argument .padding(horizontl:) (did you mean horizontal:?)"),
        ("Rect().font(wieght: \"bold\")", "unknown modifier argument .font(wieght:) (did you mean weight:?)"),
        ("Rect().frame(minHeigth: 2)", "unknown modifier argument .frame(minHeigth:) (did you mean minHeight:?)"),
        ("Rect().padding(width: 2)", "unknown modifier argument .padding(width:)"),
        ("Rect().offset(heigth: 2)", "unknown modifier argument .offset(heigth:)"),
        ("Rect().border(widht: 2)", "unknown modifier argument .border(widht:) (did you mean width:?)"),
        ("Rect().border(radus: 2)", "unknown modifier argument .border(radus:)"),
        ("Rect().frame(zzq: 2)", "unknown modifier argument .frame(zzq:)"),
        ("VStack(qqqq: 4) { Text(\"a\") }", "unknown argument qqqq"),
        ("Text(st: 1)", "unknown argument st"),
    ] {
        assert_eq!(message(source), expected, "{source}");
    }
}
