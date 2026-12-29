#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust as CompileTrust, compile, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    controls::page::ControlPage,
    document::decode,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{PageLayout, TextHost, TextItem},
    },
    model::Trust,
    session::Session,
};

struct ZeroMeasure;

impl TextHost for ZeroMeasure {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: Size::default(), reusable: true }
    }
    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

fn is_interactive(view: &str) -> bool {
    let libraries = Libraries::standard();
    let options = Options {
        trust: CompileTrust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let source = format!(
        r#"state v = 0.5
state on = false
state pick = 0
state shown = ["a"]
state range = [0.0, 1.0]
state days = [1.0, 2.0]
state lines = [["id": "a", "name": "A", "values": [1.0, 2.0]]]
VStack {{ {view} }}"#
    );
    let bytes = compile(&source, &options).unwrap().document.encoded().unwrap();
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let mut layout = PageLayout::default();
    session
        .show(&mut layout, &mut ZeroMeasure, Size { width: 400.0, height: 400.0 })
        .unwrap();
    let mut controls = ControlPage::default();
    controls.sync(&session, &mut layout).unwrap();
    let child = session
        .instances()
        .iter()
        .position(|i| i.parent == Some(0))
        .unwrap() as u32;
    controls.answers(child)
}

#[test]
fn a_view_is_interactive_when_it_has_something_to_do() {
    let handlers = [
        "",
        ".onTap { on = true }",
        ".onChange { on = true }",
        ".onLongPress { on = true }",
    ];
    let always = [true, true, true, true];
    let never = [false, false, false, false];
    let only_tap = [false, true, false, false];
    let table: &[(&str, [bool; 4], [bool; 4])] = &[
        ("Rect()", [false, true, false, true], only_tap),
        ("Button(\"Go\")", always, never),
        ("Toggle(value: on)", [false, true, true, false], only_tap),
        ("Toggle($on)", always, only_tap),
        ("Slider(v)", [false, false, true, false], never),
        ("Slider(value: $v)", always, only_tap),
        ("StepSlider(value: pick, steps: [\"a\", \"b\"])", [false, false, true, false], never),
        ("Segments(titles: [\"a\", \"b\"], selected: 0)", always, never),
        ("PieChart([[\"value\": 1]])", always, only_tap),
        ("Chart(type: .line, series: lines, x: days)", always, never),
        ("ChartPreview(type: .line, series: lines, x: days, range: $range)", always, never),
        ("ChartLegend(series: lines, visible: $shown)", always, never),
    ];
    for &(view, enabled, disabled) in table {
        let actual_enabled = handlers.map(|h| is_interactive(&format!("{view}{h}")));
        let actual_disabled = handlers.map(|h| is_interactive(&format!("{view}{h}.disabled(true)")));
        assert_eq!(actual_enabled, enabled, "{view}");
        assert_eq!(actual_disabled, disabled, "{view} disabled");
    }
}
