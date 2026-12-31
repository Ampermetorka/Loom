#![forbid(unsafe_code)]

use loom_compiler::{Options, PropKey, PropValue, Trust as CompileTrust, compile, libraries::Libraries};
use loom_motion::{Curve, CurveKind, Preset, Timing};
use loom_runtime::{
    binary::DecodeProfile,
    display::{bezier_timing, frame_plan, input_curve, named_curve, named_timing},
    document::decode,
    model::{Trust, Value},
    session::{Input, Session},
    values::Values,
};

enum OwnedInput {
    Null,
    Bool(bool),
    Int(i64),
    Double(f64),
    Text(String),
    List(Vec<OwnedInput>),
    Record(Vec<(String, OwnedInput)>),
}

impl OwnedInput {
    fn from_compiler(value: &loom_compiler::Value) -> Self {
        match value {
            loom_compiler::Value::Null => Self::Null,
            loom_compiler::Value::Bool(b) => Self::Bool(*b),
            loom_compiler::Value::Int(i) => Self::Int(*i),
            loom_compiler::Value::Double(d) => Self::Double(*d),
            loom_compiler::Value::String(s) => Self::Text(s.to_string()),
            loom_compiler::Value::List(items) => {
                Self::List(items.iter().map(Self::from_compiler).collect())
            }
            loom_compiler::Value::LongList(_) => Self::Null,
            loom_compiler::Value::Record(record) => Self::Record(
                record
                    .iter()
                    .map(|(k, v)| (k.to_string(), Self::from_compiler(v)))
                    .collect(),
            ),
        }
    }

    fn from_runtime(values: Values<'_>, value: Value) -> Self {
        match value {
            Value::Null => Self::Null,
            Value::Bool(b) => Self::Bool(b),
            Value::Int(i) => Self::Int(i),
            Value::Double(d) => Self::Double(d),
            Value::String(id) => Self::Text(values.string(id).unwrap().to_owned()),
            Value::List(range) => Self::List(
                values
                    .list(range)
                    .unwrap()
                    .iter()
                    .map(|&v| Self::from_runtime(values, v))
                    .collect(),
            ),
            Value::Record(id) => {
                let (keys, items) = values.record(id).unwrap();
                Self::Record(
                    keys.iter()
                        .zip(items.iter())
                        .map(|(&k, &v)| {
                            (
                                values.string(k).unwrap().to_owned(),
                                Self::from_runtime(values, v),
                            )
                        })
                        .collect(),
                )
            }
            _ => Self::Null,
        }
    }

    fn with_input<T>(&self, run: impl FnOnce(Input<'_>) -> T) -> T {
        fn build_list<'a>(
            items: &'a [OwnedInput],
            lists: &'a mut Vec<Vec<Input<'a>>>,
            records: &'a mut Vec<Vec<(&'a str, Input<'a>)>>,
        ) -> usize {
            let _ = (items, lists, records);
            0
        }
        let _ = build_list;
        fn eval_curve_or<T>(node: &OwnedInput, run: impl FnOnce(Input<'_>) -> T) -> T {
            match node {
                OwnedInput::Null => run(Input::Null),
                OwnedInput::Bool(b) => run(Input::Bool(*b)),
                OwnedInput::Int(i) => run(Input::Int(*i)),
                OwnedInput::Double(d) => run(Input::Double(*d)),
                OwnedInput::Text(s) => run(Input::Text(s)),
                OwnedInput::List(items) => {
                    let mut nested: Vec<Vec<Input<'_>>> = Vec::new();
                    let mut flat = Vec::with_capacity(items.len());
                    for item in items {
                        if let OwnedInput::List(sub) = item {
                            let row: Vec<Input<'_>> = sub
                                .iter()
                                .map(|v| match v {
                                    OwnedInput::Null => Input::Null,
                                    OwnedInput::Bool(b) => Input::Bool(*b),
                                    OwnedInput::Int(i) => Input::Int(*i),
                                    OwnedInput::Double(d) => Input::Double(*d),
                                    OwnedInput::Text(s) => Input::Text(s),
                                    _ => Input::Null,
                                })
                                .collect();
                            nested.push(row);
                        }
                    }
                    let mut nested_idx = 0;
                    for item in items {
                        let v = match item {
                            OwnedInput::Null => Input::Null,
                            OwnedInput::Bool(b) => Input::Bool(*b),
                            OwnedInput::Int(i) => Input::Int(*i),
                            OwnedInput::Double(d) => Input::Double(*d),
                            OwnedInput::Text(s) => Input::Text(s),
                            OwnedInput::List(_) => {
                                let slice = &nested[nested_idx];
                                nested_idx += 1;
                                Input::List(slice)
                            }
                            OwnedInput::Record(_) => Input::Null,
                        };
                        flat.push(v);
                    }
                    run(Input::List(&flat))
                }
                OwnedInput::Record(entries) => {
                    let mut child_records: Vec<Vec<(&str, Input<'_>)>> = Vec::new();
                    let mut child_lists: Vec<Vec<Input<'_>>> = Vec::new();
                    let mut grandchild_lists: Vec<Vec<Input<'_>>> = Vec::new();
                    for (_, value) in entries {
                        match value {
                            OwnedInput::Record(sub) => {
                                for (_, sv) in sub {
                                    if let OwnedInput::List(list) = sv {
                                        for elem in list {
                                            if let OwnedInput::List(inner) = elem {
                                                grandchild_lists.push(
                                                    inner
                                                        .iter()
                                                        .map(|x| match x {
                                                            OwnedInput::Null => Input::Null,
                                                            OwnedInput::Bool(b) => Input::Bool(*b),
                                                            OwnedInput::Int(i) => Input::Int(*i),
                                                            OwnedInput::Double(d) => Input::Double(*d),
                                                            OwnedInput::Text(s) => Input::Text(s),
                                                            _ => Input::Null,
                                                        })
                                                        .collect(),
                                                );
                                            }
                                        }
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    let mut g_idx = 0;
                    for (_, value) in entries {
                        match value {
                            OwnedInput::List(list) => {
                                child_lists.push(
                                    list.iter()
                                        .map(|x| match x {
                                            OwnedInput::Null => Input::Null,
                                            OwnedInput::Bool(b) => Input::Bool(*b),
                                            OwnedInput::Int(i) => Input::Int(*i),
                                            OwnedInput::Double(d) => Input::Double(*d),
                                            OwnedInput::Text(s) => Input::Text(s),
                                            _ => Input::Null,
                                        })
                                        .collect(),
                                );
                            }
                            OwnedInput::Record(sub) => {
                                for (_, sv) in sub {
                                    if let OwnedInput::List(list) = sv {
                                        let mut row = Vec::with_capacity(list.len());
                                        for elem in list {
                                            row.push(match elem {
                                                OwnedInput::Null => Input::Null,
                                                OwnedInput::Bool(b) => Input::Bool(*b),
                                                OwnedInput::Int(i) => Input::Int(*i),
                                                OwnedInput::Double(d) => Input::Double(*d),
                                                OwnedInput::Text(s) => Input::Text(s),
                                                OwnedInput::List(_) => {
                                                    let s = &grandchild_lists[g_idx];
                                                    g_idx += 1;
                                                    Input::List(s)
                                                }
                                                OwnedInput::Record(_) => Input::Null,
                                            });
                                        }
                                        child_lists.push(row);
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    let mut l_idx = 0;
                    for (_, value) in entries {
                        match value {
                            OwnedInput::List(_) => {
                                l_idx += 1;
                            }
                            OwnedInput::Record(sub) => {
                                let mut fields = Vec::with_capacity(sub.len());
                                for (k, sv) in sub {
                                    let v = match sv {
                                        OwnedInput::Null => Input::Null,
                                        OwnedInput::Bool(b) => Input::Bool(*b),
                                        OwnedInput::Int(i) => Input::Int(*i),
                                        OwnedInput::Double(d) => Input::Double(*d),
                                        OwnedInput::Text(s) => Input::Text(s),
                                        OwnedInput::List(_) => {
                                            let s = &child_lists[l_idx];
                                            l_idx += 1;
                                            Input::List(s)
                                        }
                                        OwnedInput::Record(_) => Input::Null,
                                    };
                                    fields.push((k.as_str(), v));
                                }
                                child_records.push(fields);
                            }
                            _ => {}
                        }
                    }
                    let mut l_idx = 0;
                    let mut r_idx = 0;
                    let mut top = Vec::with_capacity(entries.len());
                    for (k, value) in entries {
                        let v = match value {
                            OwnedInput::Null => Input::Null,
                            OwnedInput::Bool(b) => Input::Bool(*b),
                            OwnedInput::Int(i) => Input::Int(*i),
                            OwnedInput::Double(d) => Input::Double(*d),
                            OwnedInput::Text(s) => Input::Text(s),
                            OwnedInput::List(_) => {
                                let s = &child_lists[l_idx];
                                l_idx += 1;
                                Input::List(s)
                            }
                            OwnedInput::Record(sub) => {
                                l_idx += sub
                                    .iter()
                                    .filter(|(_, sv)| matches!(sv, OwnedInput::List(_)))
                                    .count();
                                let s = &child_records[r_idx];
                                r_idx += 1;
                                Input::Record(s)
                            }
                        };
                        top.push((k.as_str(), v));
                    }
                    run(Input::Record(&top))
                }
            }
        }
        eval_curve_or(self, run)
    }
}

fn compile_source(source: &str) -> loom_compiler::Document {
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
    compile(source, &options).unwrap().document
}

fn parse_list_timing(values: &[Input<'_>]) -> Option<Timing> {
    if values.len() != 4 {
        return None;
    }
    let mut points = [0.0; 4];
    for (dst, src) in points.iter_mut().zip(values.iter()) {
        *dst = match src {
            Input::Double(d) => *d,
            Input::Int(i) => *i as f64,
            _ => return None,
        };
    }
    bezier_timing(points)
}

fn style_curve(source: &str, key: PropKey) -> (f64, Option<Curve>) {
    let bytes = compile_source(source).encoded().unwrap();
    let session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let root = &session.instances()[0];
    let props = root.properties.slice(session.properties()).unwrap();
    let prop = props
        .iter()
        .rev()
        .find(|p| p.action.is_none() && p.key == key as u16)
        .unwrap();
    let owned = OwnedInput::from_runtime(session.values(), prop.value);
    owned.with_input(input_curve)
}

#[test]
fn timing_parse_named_bezier_strings_lists_and_rejections() {
    for (name, expected) in [
        ("linear", Preset::Linear),
        ("easeIn", Preset::EaseIn),
        ("easeOut", Preset::EaseOut),
        ("easeInOut", Preset::EaseInOut),
        ("default", Preset::Default),
    ] {
        assert_eq!(named_timing(name), Some(Timing::Preset(expected)));
    }
    assert_eq!(named_timing("Linear"), None);
    assert_eq!(named_timing("unknown"), None);

    assert_eq!(
        named_timing("cubic-bezier(0.25, 0.1, 0.25, 1.0)"),
        Some(Timing::Bezier([0.25, 0.1, 0.25, 1.0]))
    );
    assert_eq!(
        named_timing("CubicBezier( -0.5 , 15 , 2.5 , -20 )"),
        Some(Timing::Bezier([0.0, 10.0, 1.0, -10.0]))
    );
    assert_eq!(
        named_timing("CUBIC-BEZIER(0.2,,0.3,0.4,0.5)"),
        Some(Timing::Bezier([0.2, 0.3, 0.4, 0.5]))
    );
    assert_eq!(named_timing("cubic-bezier(0.25, 0.1, 0.25)"), None);
    assert_eq!(named_timing("cubic-bezier(0.25, 0.1, 0.25, 1, 2)"), None);
    assert_eq!(named_timing("cubic-bezier(0.25, nan, 0.25, 1)"), None);
    assert_eq!(named_timing("cubic-bezier(0.25, inf, 0.25, 1)"), None);
    assert_eq!(named_timing("cubic-bezier(0.25, 0.1, 0.25, 1"), None);

    assert_eq!(
        parse_list_timing(&[
            Input::Double(0.4),
            Input::Double(-12.0),
            Input::Double(1.5),
            Input::Double(12.0),
        ]),
        Some(Timing::Bezier([0.4, -10.0, 1.0, 10.0]))
    );
    assert_eq!(
        parse_list_timing(&[Input::Int(0), Input::Int(1), Input::Int(1), Input::Int(0)]),
        Some(Timing::Bezier([0.0, 1.0, 1.0, 0.0]))
    );
    assert_eq!(
        parse_list_timing(&[Input::Double(0.0), Input::Double(0.0), Input::Double(1.0)]),
        None
    );
    assert_eq!(
        parse_list_timing(&[
            Input::Double(0.0),
            Input::Double(f64::NAN),
            Input::Double(1.0),
            Input::Double(1.0),
        ]),
        None
    );
    assert_eq!(
        parse_list_timing(&[
            Input::Double(0.0),
            Input::Text("x"),
            Input::Double(1.0),
            Input::Double(1.0),
        ]),
        None
    );
}

#[test]
fn a_spring_of_any_mass_or_response_settles() {
    let far = Input::Double(1e300);
    let records: &[&[(&str, Input<'_>)]] = &[
        &[("stiffness", Input::Int(100)), ("mass", far)],
        &[("stiffness", Input::Int(0)), ("mass", Input::Double(f64::INFINITY))],
        &[("stiffness", Input::Int(100)), ("mass", Input::Double(f64::NAN))],
        &[("response", far)],
        &[
            ("spring", Input::Double(f64::INFINITY)),
            ("bounce", Input::Double(f64::NAN)),
        ],
        &[("curve", Input::Text("spring")), ("bounce", far)],
    ];
    for record in records {
        let (duration, curve) = input_curve(Input::Record(record));
        let CurveKind::Spring { mass, stiffness, .. } = curve.unwrap().kind else {
            panic!("expected spring");
        };
        assert!((stiffness / mass).sqrt() > 0.0009);
        assert!(duration <= 4.0);
    }
}

#[test]
fn curve_parse_presets_records_and_fallbacks() {
    let (list_dur, list_curve) = input_curve(Input::List(&[
        Input::Double(0.1),
        Input::Double(0.2),
        Input::Double(0.3),
        Input::Double(0.4),
    ]));
    assert_eq!(list_dur, 0.25);
    assert_eq!(
        list_curve,
        Some(Curve::new(CurveKind::Bezier([0.1, 0.2, 0.3, 0.4]), 0.25, 0.0))
    );

    let (bad_list_dur, bad_list_curve) = input_curve(Input::List(&[Input::Double(0.1)]));
    assert_eq!(bad_list_dur, 0.0);
    assert_eq!(bad_list_curve, None);

    let (cubic_dur, cubic_curve) = named_curve("cubic-bezier(0.2, 0.0, 0.8, 1.0)");
    assert_eq!(cubic_dur, 0.25);
    assert_eq!(
        cubic_curve,
        Some(Curve::new(CurveKind::Bezier([0.2, 0.0, 0.8, 1.0]), 0.25, 0.0))
    );

    let (bad_cubic_dur, bad_cubic_curve) = named_curve("cubic-bad");
    assert_eq!(bad_cubic_dur, 0.0);
    assert_eq!(bad_cubic_curve, None);

    for preset in ["spring", "smooth", "bouncy", "snappy", "interactive"] {
        let (dur, curve) = named_curve(preset);
        assert!(dur > 0.0);
        let curve = curve.unwrap();
        assert_eq!(curve.duration, dur);
    }

    let (ease_dur, ease_curve) = named_curve("easeOut");
    assert_eq!(ease_dur, 0.25);
    assert_eq!(
        ease_curve,
        Some(Curve::new(CurveKind::Preset(Preset::EaseOut), 0.25, 0.0))
    );

    let (num_str_dur, num_str_curve) = named_curve("0.4");
    assert_eq!(num_str_dur, 0.4);
    assert_eq!(num_str_curve, None);

    let (spring_rec_dur, spring_rec_curve) = input_curve(Input::Record(&[
        ("spring", Input::Double(0.4)),
        ("bounce", Input::Double(0.2)),
        ("delay", Input::Double(0.1)),
    ]));
    let expected_spring = Curve::spring(0.4, 0.2, 0.1);
    assert_eq!(spring_rec_curve, Some(expected_spring));
    assert_eq!(spring_rec_dur, expected_spring.duration);

    let (stiff_dur, stiff_curve) = input_curve(Input::Record(&[
        ("mass", Input::Double(3.0)),
        ("stiffness", Input::Double(1000.0)),
        ("damping", Input::Double(500.0)),
        ("springDuration", Input::Double(0.5)),
        ("duration", Input::Double(0.3)),
        ("delay", Input::Double(-1.0)),
    ]));
    assert_eq!(stiff_dur, 0.3);
    assert_eq!(
        stiff_curve,
        Some(Curve::new(
            CurveKind::Spring {
                mass: 3.0,
                stiffness: 1000.0,
                damping: 500.0,
                spring_duration: 0.5,
            },
            0.3,
            0.0,
        ))
    );

    let (bad_stiff_dur, bad_stiff_curve) = input_curve(Input::Record(&[
        ("stiffness", Input::Double(100.0)),
        ("springDuration", Input::Double(0.0)),
        ("duration", Input::Double(0.3)),
    ]));
    assert_eq!(bad_stiff_dur, 0.0);
    assert_eq!(bad_stiff_curve, None);

    let (timed_dur, timed_curve) = input_curve(Input::Record(&[
        ("duration", Input::Double(12.0)),
        ("delay", Input::Double(0.2)),
        ("curve", Input::Text("easeInOut")),
    ]));
    assert_eq!(timed_dur, 10.0);
    assert_eq!(
        timed_curve,
        Some(Curve::new(CurveKind::Preset(Preset::EaseInOut), 10.0, 0.2))
    );

    assert_eq!(input_curve(Input::Bool(true)).0, 1.0);
    assert_eq!(input_curve(Input::Bool(true)).1, None);
    assert_eq!(input_curve(Input::Bool(false)).0, 0.0);
    assert_eq!(input_curve(Input::Null).0, 0.0);
    assert_eq!(input_curve(Input::Double(0.75)).0, 0.75);
}

#[test]
fn animation_modifier_labels_and_first_argument_compile_into_curves() {
    let animation_curve = |modifier: &str| -> (f64, Option<Curve>) {
        let document = compile_source(&format!("Rect().{modifier}"));
        let prop = document
            .nodes
            .iter()
            .flat_map(|n| n.props.iter())
            .find(|p| p.key == PropKey::Animation)
            .unwrap();
        let PropValue::Constant(value) = &prop.value else {
            panic!("animation was not constant");
        };
        OwnedInput::from_compiler(value).with_input(input_curve)
    };
    let spring = Curve::spring(0.5, 0.0, 0.0);
    let labeled = animation_curve("animation(duration: 0.4, curve: .spring)");
    assert_eq!(labeled.0, 0.4);
    let CurveKind::Spring { mass, stiffness, damping, .. } = spring.kind else {
        panic!("expected spring");
    };
    assert_eq!(
        labeled.1,
        Some(Curve::new(
            CurveKind::Spring {
                mass,
                stiffness,
                damping,
                spring_duration: spring.duration,
            },
            0.4,
            0.0,
        ))
    );
    assert_eq!(animation_curve("animation(duration: 0, curve: .spring)").1, None);

    let unlabeled_curve = animation_curve("animation(.spring, delay: 0.1)");
    assert_eq!(unlabeled_curve.0, spring.duration);
    assert_eq!(
        unlabeled_curve.1,
        Some(Curve::new(spring.kind, spring.duration, 0.1))
    );

    let unlabeled_duration = animation_curve("animation(0.4, curve: \"easeOut\")");
    assert_eq!(unlabeled_duration.0, 0.4);
    assert_eq!(
        unlabeled_duration.1,
        Some(Curve::new(CurveKind::Preset(Preset::EaseOut), 0.4, 0.0))
    );

    let delayed = animation_curve("animation(0.4, delay: 0.1)");
    assert_eq!(delayed.0, 0.4);
    assert_eq!(
        delayed.1,
        Some(Curve::new(CurveKind::Preset(Preset::Default), 0.4, 0.1))
    );
}

#[test]
fn a_curve_written_as_a_call_keeps_its_name_and_arguments() {
    let assert_same = |call: &str, labels: &str| {
        let written = style_curve(
            &format!("state on = true\nRect().animation({call})"),
            PropKey::Animation,
        );
        let expected = style_curve(
            &format!("state on = true\nRect().animation({labels})"),
            PropKey::Animation,
        );
        assert_eq!(written.1, expected.1, "{call}");
        assert_eq!(written.0, expected.0, "{call}");
        let color = style_curve(
            &format!("state on = true\nRect().colorAnimation({call})"),
            PropKey::ColorAnimation,
        );
        assert_eq!(color.1, expected.1, "{call}");
    };
    assert_same(".linear(duration: 0.4)", "duration: 0.4, curve: .linear");
    assert_same(".easeOut(0.4)", "duration: 0.4, curve: .easeOut");
    assert_same(".bouncy(duration: 0.4)", "duration: 0.4, curve: .bouncy");
    assert_same(
        ".easeOut(duration: 0.4), delay: 0.1",
        "duration: 0.4, curve: .easeOut, delay: 0.1",
    );
    assert_same(
        "on ? .linear(duration: 0.4) : .spring, delay: 0.1",
        "duration: 0.4, curve: .linear, delay: 0.1",
    );
    assert_same(
        ".spring(response: 0.4, bounce: 0.2)",
        "spring: 0.4, bounce: 0.2",
    );
    assert_same(
        ".spring(response: 0.4, bounce: 0.2), delay: 0.1",
        "spring: 0.4, bounce: 0.2, delay: 0.1",
    );
    assert_same(
        "curve: .spring(response: 0.4), delay: 0.1",
        "spring: 0.4, delay: 0.1",
    );
    assert_same(".spring(bounce: 0.3)", "spring: 0.5, bounce: 0.3");
}

#[test]
fn a_spring_given_by_its_response_takes_playback_durations() {
    for (name, key) in [
        ("animation", PropKey::Animation),
        ("colorAnimation", PropKey::ColorAnimation),
    ] {
        let curve = |arguments: &str| {
            style_curve(&format!("Rect().{name}({arguments})"), key).1
        };
        let named = curve(".spring(bounce: 0.2), duration: 0.2").unwrap();
        assert_eq!(named.duration, 0.2, "{name}");
        assert_eq!(
            curve(".spring(response: 0.5, bounce: 0.2), duration: 0.2"),
            Some(named),
            "{name}"
        );
        assert_eq!(
            curve("spring: 0.5, bounce: 0.2, duration: 0.2"),
            Some(named),
            "{name}"
        );
        let both = curve("spring: 0.5, bounce: 0.2, springDuration: 0.4, duration: 0.2, delay: 0.1")
            .unwrap();
        assert_eq!(both.duration, 0.2, "{name}");
        assert_eq!(both.delay, 0.1, "{name}");
        let CurveKind::Spring { mass, stiffness, damping, spring_duration: length } = both.kind
        else {
            panic!("{name}");
        };
        let CurveKind::Spring { mass: m, stiffness: k, damping: c, .. } = named.kind else {
            panic!("{name}");
        };
        assert_eq!([mass, stiffness, damping], [m, k, c], "{name}");
        assert_eq!(length, 0.4, "{name}");
        assert_eq!(
            curve("spring: 0.5, bounce: 0.2, springDuration: 0.5, duration: 0"),
            None,
            "{name}"
        );
        assert_eq!(
            curve(".spring(response: 0.5, bounce: 0.2), duration: 0"),
            None,
            "{name}"
        );
        assert_eq!(
            curve("spring: 0.5, springDuration: 0, duration: 0.2"),
            None,
            "{name}"
        );
        assert_eq!(
            curve("spring: 0.5, bounce: 0.2, springDuration: 0.3"),
            curve("spring: 0.5, bounce: 0.2"),
            "{name}"
        );
        assert!(curve("spring: 0.5, bounce: 0.2").is_some(), "{name}");
    }
    assert_eq!(
        style_curve(
            "Rect().animation(.spring(response: 0.5, bounce: 0.2), duration: 0.2)",
            PropKey::Animation
        )
        .0,
        0.2
    );
    assert_eq!(
        style_curve(
            "Rect().animation(spring: 0.5, bounce: 0.2, springDuration: 0.5, duration: 0)",
            PropKey::Animation
        )
        .0,
        0.0
    );
}

#[test]
fn keyframes_parse_tracks_aliases_curves_and_bounds() {
    assert!(frame_plan::with_plan(Input::Int(1), |_, _| ()).is_none());
    let single = [Input::Double(1.0)];
    let one_frame = [("opacity", Input::List(&single))];
    assert!(frame_plan::with_plan(Input::Record(&one_frame), |_, _| ()).is_none());

    let opacity = [Input::Double(0.0), Input::Double(0.5), Input::Double(1.0)];
    let dash_phase = [Input::Double(0.0), Input::Double(10.0)];
    let color = [Input::Text("#ff0000"), Input::Text("#00ff00")];
    let path = [Input::Text("M0 0"), Input::Text("M1 1")];
    let times = [Input::Double(-0.5), Input::Double(0.5), Input::Double(1.5)];
    let curves = [Input::Text("easeIn"), Input::Text("bad")];
    let opacity_curve = [
        Input::Double(0.1),
        Input::Double(0.2),
        Input::Double(0.3),
        Input::Double(0.4),
    ];
    let fields = [
        ("opacity", Input::List(&opacity)),
        ("dashPhase", Input::List(&dash_phase)),
        ("color", Input::List(&color)),
        ("path", Input::List(&path)),
        ("times", Input::List(&times)),
        ("duration", Input::Double(9999.0)),
        ("repeat", Input::Bool(true)),
        ("autoreverse", Input::Bool(true)),
        ("delay", Input::Double(-2.0)),
        ("curve", Input::Text("cubic-bezier(0.2, 0.3, 0.4, 0.5)")),
        ("curves", Input::List(&curves)),
        ("dashPhaseCurve", Input::Text("easeOut")),
        ("colorCurve", Input::Text("easeInOut")),
        ("opacityCurve", Input::List(&opacity_curve)),
        ("restart", Input::Int(7)),
        ("since", Input::Double(12.5)),
    ];
    frame_plan::with_plan(Input::Record(&fields), |values, plan| {
        let num = |name: &str| {
            plan.numbers
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| v.clone())
        };
        assert_eq!(num("opacity"), Some(vec![0.0, 0.5, 1.0]));
        assert_eq!(num("lineDashPhase"), Some(vec![0.0, 10.0]));
        let fg: Vec<String> = plan
            .colors
            .iter()
            .find(|(k, _)| *k == "foreground")
            .unwrap()
            .1
            .iter()
            .map(|&v| values.text(v).unwrap())
            .collect();
        assert_eq!(fg, ["#ff0000", "#00ff00"]);
        let paths: Vec<String> = plan
            .lists
            .iter()
            .find(|(k, _)| *k == "path")
            .unwrap()
            .1
            .iter()
            .map(|&v| values.text(v).unwrap())
            .collect();
        assert_eq!(paths, ["M0 0", "M1 1"]);
        assert_eq!(plan.options.times, Some(vec![0.0, 0.5, 1.0]));
        assert_eq!(plan.options.duration, 600.0);
        assert_eq!(plan.options.repeat_count, f32::INFINITY);
        assert!(plan.options.autoreverse);
        assert_eq!(plan.options.delay, 0.0);
        assert_eq!(plan.options.timing, Timing::Bezier([0.2, 0.3, 0.4, 0.5]));
        assert_eq!(
            plan.options.curves,
            [Timing::Preset(Preset::EaseIn), Timing::Preset(Preset::Linear)]
        );
        let track_curve = |name: &str| plan.timing.iter().find(|(k, _)| *k == name).map(|(_, t)| *t);
        assert_eq!(
            track_curve("lineDashPhase"),
            Some(Timing::Preset(Preset::EaseOut))
        );
        assert_eq!(
            track_curve("foreground"),
            Some(Timing::Preset(Preset::EaseInOut))
        );
        assert_eq!(
            track_curve("opacity"),
            Some(Timing::Bezier([0.1, 0.2, 0.3, 0.4]))
        );
        assert_eq!(plan.restart, Some(Value::Int(7)));
        assert_eq!(plan.options.since, Some(12.5));
        assert_eq!(
            plan.numbers.len() + plan.colors.len() + plan.lists.len() + plan.params.len(),
            4
        );
    })
    .unwrap();

    let scale = [Input::Double(1.0), Input::Double(2.0)];
    let numeric_repeat = [
        ("scale", Input::List(&scale)),
        ("repeat", Input::Double(2_000_000.0)),
        ("since", Input::Double(-1.0)),
    ];
    let (repeat_count, since) = frame_plan::with_plan(
        Input::Record(&numeric_repeat),
        |_, plan| (plan.options.repeat_count, plan.options.since),
    )
    .unwrap();
    assert_eq!(repeat_count, 1_000_000.0);
    assert_eq!(since, None);
}

#[test]
fn keyframe_fall_rejects_extreme_and_non_finite_values_without_trapping() {
    let span_huge = [Input::Double(0.0), Input::Double(1e20)];
    let spans_huge = [Input::List(&span_huge)];
    let fall_huge = [
        ("spans", Input::List(&spans_huge)),
        ("step", Input::Double(0.0001)),
    ];
    let huge_input = [("fall", Input::Record(&fall_huge))];
    assert_eq!(
        frame_plan::with_plan(Input::Record(&huge_input), |_, plan| {
            plan.options.times.map(|t| t.len())
        })
        .flatten(),
        Some(512)
    );

    let span_extreme = [Input::Double(-1e308), Input::Double(1e308)];
    let spans_extreme = [Input::List(&span_extreme)];
    let fall_extreme = [
        ("spans", Input::List(&spans_extreme)),
        ("step", Input::Double(0.0001)),
    ];
    let extreme_input = [("fall", Input::Record(&fall_extreme))];
    assert_eq!(
        frame_plan::with_plan(Input::Record(&extreme_input), |_, plan| {
            plan.options.times.map(|t| t.len())
        })
        .flatten(),
        Some(5)
    );

    let span_index = [Input::Double(1e20), Input::Double(1e20)];
    let spans_index = [Input::List(&span_index)];
    let glyphs = [Input::Text("a")];
    let fall_index = [
        ("spans", Input::List(&spans_index)),
        ("tick", Input::Double(0.0001)),
        ("glyphs", Input::List(&glyphs)),
    ];
    let index_input = [("fall", Input::Record(&fall_index))];
    assert!(frame_plan::with_plan(Input::Record(&index_input), |_, _| ()).is_some());

    let span_first = [Input::Double(0.0), Input::Double(1.0)];
    let spans_first = [Input::List(&span_first)];
    let fall_first = [
        ("spans", Input::List(&spans_first)),
        ("firstTick", Input::Double(-1e20)),
        ("glyphs", Input::List(&glyphs)),
    ];
    let first_input = [("fall", Input::Record(&fall_first))];
    assert!(frame_plan::with_plan(Input::Record(&first_input), |_, _| ()).is_some());

    let span_nan = [Input::Double(f64::NAN), Input::Double(1.0)];
    let span_inf = [Input::Double(0.0), Input::Double(f64::INFINITY)];
    let spans_nan = [Input::List(&span_nan), Input::List(&span_inf)];
    let fall_nan = [
        ("spans", Input::List(&spans_nan)),
        ("glyphs", Input::List(&glyphs)),
    ];
    let nan_input = [("fall", Input::Record(&fall_nan))];
    assert!(frame_plan::with_plan(Input::Record(&nan_input), |_, _| ()).is_none());

    let one_span = [Input::Double(0.0), Input::Double(10.0)];
    let many_spans = vec![Input::List(&one_span); 10_000];
    let fall_many = [
        ("spans", Input::List(&many_spans)),
        ("step", Input::Double(0.01)),
    ];
    let many_input = [("fall", Input::Record(&fall_many))];
    assert_eq!(
        frame_plan::with_plan(Input::Record(&many_input), |_, plan| {
            plan.options.times.map(|t| t.len())
        })
        .flatten(),
        Some(512)
    );
}

#[test]
fn keyframe_copies_clamp_a_huge_count_without_trapping() {
    let ramp = [Input::Int(0), Input::Int(1)];
    let fields = [
        ("count", Input::Double(1e30)),
        ("spacing", Input::List(&ramp)),
        ("counts", Input::List(&ramp)),
        ("alpha", Input::List(&ramp)),
    ];
    let frames = [("opacity", Input::List(&ramp)), ("copies", Input::Record(&fields))];
    let count = frame_plan::with_plan(Input::Record(&frames), |_, plan| {
        plan.copies.map(|c| c.count)
    })
    .flatten();
    assert_eq!(count, Some(64));
}

#[test]
fn keyframe_fall_grid_preserves_finite_interior_points() {
    assert_eq!(
        frame_plan::grid(0.0, 1.0, 0.25, 512),
        [0.0, 0.25, 0.5, 0.75, 1.0]
    );
    assert_eq!(frame_plan::grid(0.0, 1.0, 0.25, 3), [0.0, 0.25, 0.5]);
    assert_eq!(frame_plan::grid(0.0, 1.0, 0.25, 1), [0.0]);
    assert_eq!(frame_plan::grid(0.0, 1.0, 0.25, 0), Vec::<f64>::new());
}
