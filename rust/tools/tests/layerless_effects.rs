#![forbid(unsafe_code)]
use loom_compiler::{Options, Trust, compile, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{PageLayout, TextHost, TextItem},
    },
    model::{SlotId, Value},
    session::{Event, Input, Session},
};

struct FixedMeasurer;

impl TextHost for FixedMeasurer {
    fn text(&mut self, item: TextItem<'_>, max_width: f64) -> TextAnswer {
        let width = item.text.chars().count() as f64 * 7.;
        let size = if max_width.is_finite() && width > max_width && max_width > 0. {
            Size {
                width: max_width,
                height: 16. * (width / max_width).ceil(),
            }
        } else {
            Size { width, height: 16. }
        };
        TextAnswer {
            size,
            reusable: true,
        }
    }
    fn image(&mut self, _: &str) -> Size {
        Size {
            width: 20.,
            height: 20.,
        }
    }
}

#[test]
fn layerless_effects() {
    let source = r#"state on = true
state shown = true
state log = []
component Badge() { if on { Text("on") } else { Text("off") } }
component Dots() { for i in [1, 2] key i { Circle() } }
component Pair() { Group { Text("a"); Text("b") } }
VStack {
    if shown {
        Badge().onAppear { log.append("badge in") }.onDisappear { log.append("badge out") }.onChange(of: on) { log.append("badge") }
        Dots().onAppear { log.append("dots in") }.onDisappear { log.append("dots out") }.onChange(of: on) { log.append("dots") }
        Pair().onAppear { log.append("pair in") }.onDisappear { log.append("pair out") }.onChange(of: on) { log.append("pair") }
    }
}"#;
    effects_run_once(source);
    let row = source.replace("VStack {", "ScrollView { List { for row in [1] key row { VStack {");
    effects_run_once(&format!("{row} }} }} }}.frame(height: 100)"));
}

fn effects_run_once(source: &str) {
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: true,
        pixels: false,
    };
    let compiled = compile(source, &options).unwrap();
    assert!(
        !compiled
            .warnings
            .iter()
            .any(|w| w.message.contains("dropped")),
        "{:?}",
        compiled.warnings
    );
    let compiled = compile(
        source,
        &Options {
            lints: false,
            ..options
        },
    )
    .unwrap();
    let bytes = compiled.document.encoded().unwrap();
    let open = || {
        Session::open(
            decode(&bytes, DecodeProfile::Bundled).unwrap(),
            loom_runtime::model::Trust::App,
        )
        .unwrap()
    };
    let mut session = open();
    let slot = |name: &str| {
        let index = session
            .document()
            .slots
            .iter()
            .position(|slot| session.values().string(slot.name).unwrap() == name)
            .unwrap();
        SlotId(index as u32)
    };
    let (on, shown, log) = (slot("on"), slot("shown"), slot("log"));
    let reset = [Event::Set(log, Input::List(&[]))];
    let mut page = PageLayout::default();
    let mut run = |slot: Option<SlotId>| {
        if let Some(id) = slot {
            session.project_changes(&[]).unwrap();
            session.step(&[Event::Set(id, Input::Bool(false))]).unwrap();
        }
        session.step(&reset).unwrap();
        if slot.is_some() {
            session.finish_project_changes().unwrap();
        }
        layout(&mut session, &mut page);
        entries(&session, log)
    };
    assert_eq!(run(None), ["badge in", "dots in", "pair in"]);
    assert_eq!(run(Some(on)), ["badge", "dots", "pair"]);
    assert_eq!(run(Some(shown)), ["badge out", "dots out", "pair out"]);

    let mut session = open();
    let mut page = PageLayout::default();
    session.step(&reset).unwrap();
    layout(&mut session, &mut page);
    assert_eq!(entries(&session, log), ["badge in", "dots in", "pair in"]);

    session.step(&[Event::Set(on, Input::Bool(false))]).unwrap();
    assert_eq!(
        entries(&session, log),
        ["badge", "badge in", "dots", "dots in", "pair", "pair in"]
    );
    session.step(&reset).unwrap();
    assert!(entries(&session, log).is_empty());
    layout(&mut session, &mut page);
    assert!(entries(&session, log).is_empty());

    session
        .step(&[Event::Set(shown, Input::Bool(false))])
        .unwrap();
    session.step(&reset).unwrap();
    layout(&mut session, &mut page);
    assert_eq!(
        entries(&session, log),
        ["badge out", "dots out", "pair out"]
    );

    session.step(&[Event::Set(shown, Input::Bool(true))]).unwrap();
    layout(&mut session, &mut page);
    session.step(&reset).unwrap();
    for value in [false, true] {
        session.step(&[Event::Set(shown, Input::Bool(value))]).unwrap();
    }
    layout(&mut session, &mut page);
    assert_eq!(
        entries(&session, log),
        ["badge in", "badge out", "dots in", "dots out", "pair in", "pair out"]
    );
}

#[test]
fn rows_that_share_a_key_hand_a_view_over_in_silence() {
    let source = r#"state open = [false, true]
state log = []
ScrollView { List { for it, index in [0, 0] key it { VStack {
    if open[index] { Text("a").onAppear { log.append("in") }.onDisappear { log.append("out") } }
} } } }.frame(height: 100)"#;
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let bytes = compile(source, &options).unwrap().document.encoded().unwrap();
    let document = decode(&bytes, DecodeProfile::Bundled).unwrap();
    let mut session = Session::open(document, loom_runtime::model::Trust::App).unwrap();
    let mut page = PageLayout::default();
    let [open, log] = [SlotId(0), SlotId(1)];
    layout(&mut session, &mut page);
    assert_eq!(entries(&session, log), ["in"]);
    for (steps, told) in [
        (&[[false, false], [true, true]][..], &["in"][..]),
        (&[[false, true]], &["in"]),
        (&[[false, false], [true, false]], &["in"]),
        (&[[false, false]], &["in", "out"]),
    ] {
        for step in steps {
            session.step(&[Event::Set(open, Input::List(&step.map(Input::Bool)))]).unwrap();
        }
        layout(&mut session, &mut page);
        assert_eq!(entries(&session, log), told, "{steps:?}");
    }
}

fn layout(session: &mut Session<'_>, page: &mut PageLayout) {
    let size = Size {
        width: 100.,
        height: 100.,
    };
    session.arrange(page, &mut FixedMeasurer, size).unwrap();
}

fn entries(session: &Session<'_>, log: SlotId) -> Vec<String> {
    let Value::List(log) = session.state()[log.0 as usize] else {
        panic!("expected log list")
    };
    let values = session.values();
    let mut entries: Vec<_> = values
        .list(log)
        .unwrap()
        .iter()
        .map(|&v| values.text(v).unwrap())
        .collect();
    entries.sort();
    entries
}
