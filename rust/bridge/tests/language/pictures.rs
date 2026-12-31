use crate::page::*;
use loom_compiler::{NodeKind, Options, PropKey, PropValue, ThemeVocabulary, libraries::Libraries};
use loom_runtime::{
    access::AccessHost,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{PageLayout, TextHost, TextItem},
    },
};

const FILES: &[(&str, &str)] =
    &[("icons/check.svg", r#"<svg viewBox="0 0 4 4"><script/><path d="M0 0L4 4" stroke="currentColor"/></svg>"#), ("../secret.svg", "<svg/>")];

fn with_files(source: &str) -> Result<loom_compiler::Compiled, loom_compiler::CompileError> {
    let libraries = Libraries::standard();
    let read = |path: &str| FILES.iter().find(|(name, _)| *name == path).map(|(_, text)| text.to_string());
    loom_compiler::compile_with_resources(source, &Options { lints: true, ..options(&libraries) }, &read, None, false)
}

#[test]
fn a_picture_written_in_a_document_is_stored_once() {
    let document = compile(r##"Svg("""<svg viewBox="0 0 24 24"><path d="M2 2h20v20H2z" fill="#f00"/></svg>""").id("icon")"##);
    assert_eq!(document.vectors().len(), 1);
    assert_eq!(document.nodes[document.root as usize].kind, NodeKind::Svg);
    assert_eq!(document.encoded().unwrap()[4], 5);
    let page = Page::of(&document);
    assert_eq!((page.kinds(NodeKind::Svg), page.find("icon")), (vec![0], Some(0)));
    let square = r#"Svg("""<svg viewBox="0 0 2 2"><rect width="2" height="2"/></svg>""")"#;
    assert_eq!(compile(&format!("VStack {{ {square}; {square} }}")).vectors().len(), 1);
    assert_eq!(compile("Text(\"a\")").encoded().unwrap()[4], 4);
}

#[test]
fn a_raw_text_keeps_its_quotes_and_backslashes() {
    let document = compile("Text(\"\"\"\nsay \"hi\" \\(x) \\n\"\"\")");
    let shown = document.nodes[document.root as usize].prop(PropKey::Text);
    assert_eq!(shown, Some(&PropValue::Constant("say \"hi\" \\(x) \\n".into())));
}

#[test]
fn a_picture_is_read_from_the_files_of_the_document() {
    let compiled = with_files("Svg(\"icons/check.svg\").color(.accent)").unwrap();
    assert_eq!((compiled.document.vectors().len(), compiled.warnings.len()), (1, 1));
    for source in [
        "Svg(\"missing.svg\")",
        "Svg(\"../secret.svg\")",
        "state x = \"a.svg\"\nSvg(x)",
        r#"Svg("""<svg><rect></svg>""")"#,
        r#"Svg("""<html/>""")"#,
    ] {
        assert!(with_files(source).is_err(), "{source}");
    }
    let module = r#"component Badge() { Svg("""<svg viewBox="0 0 4 4"><text>A</text></svg>""") }"#;
    let warnings = built("import \"./icons.loom\"\nBadge()", None, &[("./icons.loom", module)]).unwrap().0.warnings;
    assert_eq!(warnings.iter().map(|warning| (warning.file.as_deref(), warning.line)).collect::<Vec<_>>(), [(Some("./icons.loom"), 1)]);
}

struct Blank;

impl AccessHost for Blank {}

impl TextHost for Blank {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: Size::default(), reusable: true }
    }

    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

#[test]
fn a_picture_has_its_own_size_and_keeps_its_shape() {
    let mut page = Page::new(
        r#"VStack(spacing: 0, alignment: .leading) {
    Svg("""<svg width="40" height="20"><rect width="40" height="20"/></svg>""")
    Svg("""<svg viewBox="0 0 40 20"><rect width="40" height="20"/></svg>""").frame(width: 100)
}"#,
    );
    let mut layout = PageLayout::default();
    page.session.show(&mut layout, &mut Blank, Size { width: 300., height: 300. }).unwrap();
    let sizes = page.kinds(NodeKind::Svg).into_iter().map(|at| layout.layout.n(layout.element(at).unwrap()).frame).map(|frame| [frame.width, frame.height]);
    assert_eq!(sizes.collect::<Vec<_>>(), [[40., 20.], [100., 50.]]);
}

#[test]
fn a_border_with_a_colour_and_no_width_is_one_point_wide() {
    for (modifiers, width) in [
        (".border()", 1.),
        (".border(.red)", 1.),
        (".border(color: .red)", 1.),
        (".border(.red, opacity: 0.5)", 1.),
        (".border(.red, dash: [4, 2])", 1.),
        (".border(light: .red, dark: .blue)", 1.),
        (".border(.red, 3)", 3.),
        (".border(.red, width: 3)", 3.),
        (".border(.red, 0)", 0.),
        (".borderWidth(2).border(.red)", 2.),
        (".border(.red).borderWidth(2)", 2.),
        (".border(.red, leading: 4)", 0.),
        (".border(leading: 4).border(.red)", 0.),
    ] {
        let page = Page::trusted(&format!("Rect(){modifiers}.frame(width: 40, height: 40)"));
        let drawn = page.property(0, PropKey::BorderWidth).and_then(|value| value.as_double()).unwrap_or(0.);
        assert_eq!(drawn, width, "{modifiers}");
    }
}

#[test]
fn a_colour_named_by_the_document_is_known_to_the_theme() {
    let names = |names: &[&str]| names.iter().map(|name| name.to_string()).collect();
    let theme = ThemeVocabulary { colors: names(&["accent", "background", "card", "secondary", "text", "clear"]), fonts: names(&["body"]) };
    let messages = |source: &str| -> Vec<String> { themed(source, &[], Some(&theme)).unwrap().warnings.into_iter().map(|warning| warning.message).collect() };
    for source in [
        "meta tokens = [\"listGray\": \"secondary\", \"highlight\": \"background@0.25\"]\nText(\"Archive\").color(.listGray).background(.highlight)",
        "meta tokensState = \"palette\"\nstate palette = [\"listGray\": \"secondary\"]\nText(\"Archive\").color(.listGray)",
    ] {
        assert!(messages(source).is_empty(), "{source}");
    }
    let unknown = messages("meta tokens = [\"listGray\": \"secondary\"]\nText(\"Archive\").color(.listGrey)");
    assert!(unknown.len() == 1 && unknown[0].starts_with("unknown colour token .listGrey"), "{unknown:?}");
}
