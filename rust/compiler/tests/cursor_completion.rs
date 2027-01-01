#![forbid(unsafe_code)]

use loom_compiler::{
    Options, Trust, compile,
    documentation::catalog,
    language::{Hints, completion::Data, entries::Entry, index::Index, symbols::Symbols, units::Units},
    libraries::Libraries,
};

fn complete(marked: &str) -> Vec<String> {
    let (before, after) = marked.split_once('‸').unwrap();
    let source = format!("{before}{after}");
    let libraries = Libraries::standard();
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    compile(&source, &options).unwrap();
    let units = Units::new(&source);
    let entries = catalog::with(|raw| raw.iter().map(Entry::bundled).collect());
    let data = Data {
        source: &source,
        units: &units,
        symbols: &Symbols::new(&source, &units),
        index: &Index::new("", "", "", [], entries),
        hints: &Hints::default(),
        localized_keys: &|| &[],
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        modules: &Default::default(),
        resolver: &|_, _| unreachable!(),
        has_modules: false,
        source_id: None,
        cursor: before.encode_utf16().count(),
    };
    data.complete().1.into_iter().map(|item| item.label).collect()
}

#[test]
fn a_loop_over_a_call_offers_loop_modifiers() {
    let view = "List { for i in range(3) { HStack(spacing: 4) { Text(str(i)) }.paddingL‸eading(8) } }";
    assert!(complete(view).iter().any(|label| label == "paddingLeading"));
    for rows in ["[0, 1, 2]", "range(3)", "range(\n    3\n)"] {
        let page = format!("List {{ for i in {rows} {{ Text(str(i)) }}.row‸Height(44) }}");
        assert_eq!(complete(&page), ["rowHeight"], "{page}");
    }
}

#[test]
fn a_comment_in_a_span_chain_keeps_span_modifiers() {
    for gap in ["", " // Emphasize the code\n    ", " /* emphasis */ "] {
        let page = format!(r#"Text {{ Span("Code"){gap}.bold().spo‸iler() }}"#);
        assert_eq!(complete(&page), ["spoiler"], "{page}");
    }
}

#[test]
fn a_comment_before_a_font_label_keeps_weight_choices() {
    for gap in ["", " // Title size\n    ", " /* points */ "] {
        let page = format!(r#"Text("Title").font(size: 15,{gap} weight: .sem‸ibold)"#);
        assert_eq!(complete(&page), ["semibold"], "{page}");
    }
}
