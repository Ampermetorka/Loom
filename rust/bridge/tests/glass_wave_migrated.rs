#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust as CompileTrust, compile, libraries::Libraries};
use loom_glass::wave::{WaveFields, WaveSpec};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{PageLayout, TextHost, TextItem},
        tree::Kind,
    },
    model::{SlotId, Trust, Value},
    session::{Event, Input, Session},
};

struct ZeroHost;

impl TextHost for ZeroHost {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: Size::default(), reusable: true }
    }

    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

fn compile_source(source: &str) -> Result<Vec<u8>, String> {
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
    compile(source, &options)
        .map_err(|e| format!("{e:?}"))
        .and_then(|out| out.document.encoded().map_err(|e| format!("{e:?}")))
}

#[test]
fn glass_wave_spec_reads_arguments_keeps_layout_on_level_change_and_rejects_bad_calls() {
    let bytes = compile_source(
        "state l = 0.5\nVStack { GlassWave(level: l, max: 2, crests: 2, rest: 40, travel: 0, colors: [\"red\", \"#0000ff\"], seed: 3) }",
    )
    .unwrap();
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let index = session
        .instances()
        .iter()
        .position(|item| item.kind == Kind::GlassWave as u8)
        .unwrap();
    let props = session.instances()[index]
        .properties
        .slice(session.properties())
        .unwrap();
    let prop = |key: u16| {
        props
            .iter()
            .rev()
            .find(|p| p.key == key && p.action.is_none())
            .map_or(Value::Null, |p| p.value)
    };
    let values = session.values();
    assert_eq!(values.double(prop(30)), Some(0.5));
    let record = prop(279);
    let Value::Record(range) = record else {
        panic!("expected GlassWave record");
    };
    let (keys, vals) = values.record(range).unwrap();
    let find = |name: &str| {
        keys.iter().zip(vals.iter()).find_map(|(&key, &val)| {
            (values.string(key).ok() == Some(name)).then_some(val)
        })
    };
    let num = |name: &str| find(name).and_then(|v| values.double(v));
    let animated = find("animated").unwrap_or(Value::Null);
    let spec = WaveSpec::new(WaveFields {
        rest: num("rest"),
        max: num("max"),
        crests: num("crests"),
        amplitude: num("amplitude"),
        travel: num("travel"),
        disc: num("disc"),
        flat: values.truth(find("flat").unwrap_or(Value::Null)).unwrap(),
        animated: Some(animated == Value::Null || values.truth(animated).unwrap()),
        seed: find("seed").and_then(|v| values.integer(v)),
    });
    assert_eq!([spec.rest, spec.max_level, spec.travel, spec.amplitude], [40.0, 2.0, 0.0, 20.0]);
    assert_eq!((spec.crests, spec.seed), (2, Some(3)));
    let Some(Value::List(colors_range)) = find("colors") else {
        panic!("expected colors list");
    };
    assert_eq!(values.list(colors_range).unwrap().len(), 2);
    assert!(!spec.flat);
    assert!(spec.animated);

    let mut layout = PageLayout::default();
    let viewport = Size { width: 200.0, height: 200.0 };
    session.show(&mut layout, &mut ZeroHost, viewport).unwrap();
    let before_height = layout.layout.n(layout.element(index).unwrap()).frame.height;
    assert_eq!(before_height, spec.height());
    let before_measures = layout.layout.measure_count;
    session.step(&[Event::Set(SlotId(0), Input::Double(0.9))]).unwrap();
    session.show(&mut layout, &mut ZeroHost, viewport).unwrap();
    assert_eq!(layout.layout.measure_count, before_measures);

    for bad in [
        "GlassWave(0.5)",
        "GlassWave(level: 1, level: 2)",
        "GlassWave(speed: 1)",
    ] {
        assert!(compile_source(bad).is_err(), "{bad}");
    }
}
