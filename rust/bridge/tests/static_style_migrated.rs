#![forbid(unsafe_code)]

use loom_compiler::{
    Document, Expr, Instr, Node, NodeKind, Options, Prop, PropKey, PropValue, Record, StateSlot,
    Trust as CompileTrust, Value as CompilerValue, compile, libraries::Libraries,
};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{PageLayout, TextHost, TextItem},
        tree::Kind,
    },
    model::{Frame, SlotId, Trust, Value},
    session::{Event, Input, Session},
    values::Values,
};
use std::rc::Rc;

struct FixedHost;

impl TextHost for FixedHost {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: Size { width: 40.0, height: 17.0 }, reusable: true }
    }

    fn image(&mut self, _: &str) -> Size {
        Size { width: 20.0, height: 20.0 }
    }
}

fn compile_doc(source: &str) -> Vec<u8> {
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
    compile(source, &options).unwrap().document.encoded().unwrap()
}

struct Generator {
    state: u64,
}

impl Generator {
    fn next(&mut self, count: usize) -> usize {
        self.state = self.state.wrapping_mul(2_862_933_555_777_941_757).wrapping_add(3_037_000_493);
        ((self.state >> 33) % count as u64) as usize
    }
}

const KEYS: [PropKey; 46] = [
    PropKey::Tint,
    PropKey::BorderColor,
    PropKey::BorderWidth,
    PropKey::Shadow,
    PropKey::OffsetX,
    PropKey::Scale,
    PropKey::MinWidth,
    PropKey::Margin,
    PropKey::MarginH,
    PropKey::MarginTop,
    PropKey::Placeholder,
    PropKey::AccessibilityLabel,
    PropKey::ContentTransition,
    PropKey::Animation,
    PropKey::Padding,
    PropKey::PaddingH,
    PropKey::PaddingLeading,
    PropKey::PaddingV,
    PropKey::CornerRadius,
    PropKey::Opacity,
    PropKey::FontSize,
    PropKey::Font,
    PropKey::FontWeight,
    PropKey::Monospaced,
    PropKey::LineHeight,
    PropKey::Background,
    PropKey::Foreground,
    PropKey::Hidden,
    PropKey::Align,
    PropKey::Spacing,
    PropKey::Width,
    PropKey::Height,
    PropKey::LineLimit,
    PropKey::TextAlign,
    PropKey::Text,
    PropKey::Spans,
    PropKey::Clip,
    PropKey::Disabled,
    PropKey::Grow,
    PropKey::Tooltip,
    PropKey::Key,
    PropKey::Markdown,
    PropKey::Columns,
    PropKey::MinCellWidth,
    PropKey::Selectable,
    PropKey::PixelCenter,
];

fn rec(pairs: &[(&str, CompilerValue)]) -> CompilerValue {
    CompilerValue::Record(Record::from_pairs(
        pairs.iter().map(|(k, v)| (Rc::<str>::from(*k), v.clone())),
    ))
}

fn constant(key: PropKey, g: &mut Generator) -> CompilerValue {
    match key {
        PropKey::Tint | PropKey::BorderColor | PropKey::Background | PropKey::Foreground => {
            let colors = ["#ace", "#123456", "clear", "accent", "#10203040", "#fff|#000"];
            CompilerValue::string(colors[g.next(6)])
        }
        PropKey::Align | PropKey::TextAlign => {
            let aligns = ["leading", "bottom", "center", "trailing", "natural", "firstTextBaseline"];
            CompilerValue::string(aligns[g.next(6)])
        }
        PropKey::Text
        | PropKey::Placeholder
        | PropKey::AccessibilityLabel
        | PropKey::Tooltip
        | PropKey::ContentTransition
        | PropKey::Key => {
            let strings = ["", "a", "hello", "textMorph"];
            CompilerValue::string(strings[g.next(4)])
        }
        PropKey::FontWeight | PropKey::Font => match g.next(4) {
            0 => CompilerValue::string("medium"),
            1 => CompilerValue::string("bold"),
            2 => CompilerValue::Int(11),
            _ => CompilerValue::string("title"),
        },
        PropKey::Animation => match g.next(3) {
            0 => CompilerValue::Double(0.0),
            1 => CompilerValue::Double(0.25),
            _ => rec(&[
                ("duration", CompilerValue::Double(0.2)),
                ("appear", CompilerValue::string("fade")),
            ]),
        },
        PropKey::Hidden | PropKey::Clip | PropKey::Disabled | PropKey::Monospaced => {
            CompilerValue::Bool(g.next(2) == 0)
        }
        PropKey::Width | PropKey::Height => {
            if g.next(4) == 0 {
                CompilerValue::string("50%")
            } else {
                CompilerValue::Int(g.next(80) as i64)
            }
        }
        PropKey::Spans => CompilerValue::list(vec![rec(&[("text", CompilerValue::string("span"))])]),
        PropKey::Markdown => match g.next(3) {
            0 => CompilerValue::Bool(true),
            1 => CompilerValue::string("bold"),
            _ => rec(&[
                ("weight", CompilerValue::string("medium")),
                ("color", CompilerValue::string("#abc")),
            ]),
        },
        PropKey::Selectable | PropKey::PixelCenter => match g.next(4) {
            0 => CompilerValue::Bool(true),
            1 => CompilerValue::string("all"),
            2 => CompilerValue::string("round"),
            _ => CompilerValue::Bool(false),
        },
        _ => CompilerValue::Int(g.next(32) as i64),
    }
}

#[derive(Clone, Debug, PartialEq)]
enum OwnedValue {
    Null,
    Bool(bool),
    Int(i64),
    Double(u64),
    Text(String),
    List(Vec<OwnedValue>),
    Record(Vec<(String, OwnedValue)>),
    Spans(String),
}

impl OwnedValue {
    fn from_compiler(v: &CompilerValue) -> Self {
        match v {
            CompilerValue::Null => Self::Null,
            CompilerValue::Bool(b) => Self::Bool(*b),
            CompilerValue::Int(i) => Self::Int(*i),
            CompilerValue::Double(d) => Self::Double(d.to_bits()),
            CompilerValue::String(s) => Self::Text(s.to_string()),
            CompilerValue::List(items) => Self::List(items.iter().map(Self::from_compiler).collect()),
            CompilerValue::Record(r) => Self::Record(
                r.iter().map(|(k, v)| (k.to_string(), Self::from_compiler(v))).collect(),
            ),
            CompilerValue::LongList(_) => Self::Null,
        }
    }

    fn from_runtime(values: Values<'_>, value: Value) -> Self {
        match value {
            Value::Null => Self::Null,
            Value::Bool(b) => Self::Bool(b),
            Value::Int(i) => Self::Int(i),
            Value::Double(d) => Self::Double(d.to_bits()),
            Value::String(id) => Self::Text(values.string(id).unwrap().to_owned()),
            Value::List(range) => Self::List(
                values
                    .list(range)
                    .unwrap()
                    .iter()
                    .map(|&v| Self::from_runtime(values, v))
                    .collect(),
            ),
            Value::Record(range) => {
                let (keys, vals) = values.record(range).unwrap();
                Self::Record(
                    keys.iter()
                        .zip(vals.iter())
                        .map(|(&key, &val)| {
                            (
                                values.string(key).unwrap().to_owned(),
                                Self::from_runtime(values, val),
                            )
                        })
                        .collect(),
                )
            }
            Value::Spans(_) => Self::Spans(values.text(value).unwrap()),
        }
    }
}

fn scalar_input(value: &OwnedValue) -> Input<'_> {
    match value {
        OwnedValue::Null | OwnedValue::Spans(_) => Input::Null,
        OwnedValue::Bool(b) => Input::Bool(*b),
        OwnedValue::Int(i) => Input::Int(*i),
        OwnedValue::Double(bits) => Input::Double(f64::from_bits(*bits)),
        OwnedValue::Text(s) => Input::Text(s),
        OwnedValue::List(_) | OwnedValue::Record(_) => Input::Null,
    }
}

fn build_owned_input<'a, R>(value: &'a OwnedValue, work: impl FnOnce(Input<'_>) -> R) -> R {
    match value {
        OwnedValue::Null | OwnedValue::Spans(_) => work(Input::Null),
        OwnedValue::Bool(b) => work(Input::Bool(*b)),
        OwnedValue::Int(i) => work(Input::Int(*i)),
        OwnedValue::Double(bits) => work(Input::Double(f64::from_bits(*bits)),),
        OwnedValue::Text(s) => work(Input::Text(s)),
        OwnedValue::Record(pairs) => {
            let mut l1_recs: Vec<Vec<(&str, Input<'_>)>> = Vec::new();
            let mut l1_lists: Vec<Vec<Input<'_>>> = Vec::new();
            let mut l2_recs: Vec<Vec<(&str, Input<'_>)>> = Vec::new();
            for (_, v) in pairs {
                if let OwnedValue::List(items) = v {
                    for item in items {
                        if let OwnedValue::Record(sub) = item {
                            l2_recs.push(sub.iter().map(|(k, v)| (k.as_str(), scalar_input(v))).collect());
                        }
                    }
                }
            }
            let mut r2 = 0;
            for (_, v) in pairs {
                match v {
                    OwnedValue::Record(sub) => {
                        l1_recs.push(sub.iter().map(|(k, v)| (k.as_str(), scalar_input(v))).collect());
                    }
                    OwnedValue::List(items) => {
                        let mut out = Vec::with_capacity(items.len());
                        for item in items {
                            if matches!(item, OwnedValue::Record(_)) {
                                out.push(Input::Record(&l2_recs[r2]));
                                r2 += 1;
                            } else {
                                out.push(scalar_input(item));
                            }
                        }
                        l1_lists.push(out);
                    }
                    _ => {}
                }
            }
            let mut r1 = 0;
            let mut l1 = 0;
            let mut top = Vec::with_capacity(pairs.len());
            for (k, v) in pairs {
                let input = match v {
                    OwnedValue::Record(_) => {
                        let res = Input::Record(&l1_recs[r1]);
                        r1 += 1;
                        res
                    }
                    OwnedValue::List(_) => {
                        let res = Input::List(&l1_lists[l1]);
                        l1 += 1;
                        res
                    }
                    _ => scalar_input(v),
                };
                top.push((k.as_str(), input));
            }
            work(Input::Record(&top))
        }
        OwnedValue::List(rows) => {
            let mut l3_recs: Vec<Vec<(&str, Input<'_>)>> = Vec::new();
            let mut l2_recs: Vec<Vec<(&str, Input<'_>)>> = Vec::new();
            let mut l2_lists: Vec<Vec<Input<'_>>> = Vec::new();
            let mut l1_recs: Vec<Vec<(&str, Input<'_>)>> = Vec::new();
            for row in rows {
                if let OwnedValue::Record(pairs) = row {
                    for (_, v) in pairs {
                        if let OwnedValue::List(items) = v {
                            for item in items {
                                if let OwnedValue::Record(sub) = item {
                                    l3_recs.push(sub.iter().map(|(k, v)| (k.as_str(), scalar_input(v))).collect());
                                }
                            }
                        }
                    }
                }
            }
            let mut r3 = 0;
            for row in rows {
                if let OwnedValue::Record(pairs) = row {
                    for (_, v) in pairs {
                        match v {
                            OwnedValue::Record(sub) => {
                                l2_recs.push(sub.iter().map(|(k, v)| (k.as_str(), scalar_input(v))).collect());
                            }
                            OwnedValue::List(items) => {
                                let mut out = Vec::with_capacity(items.len());
                                for item in items {
                                    if matches!(item, OwnedValue::Record(_)) {
                                        out.push(Input::Record(&l3_recs[r3]));
                                        r3 += 1;
                                    } else {
                                        out.push(scalar_input(item));
                                    }
                                }
                                l2_lists.push(out);
                            }
                            _ => {}
                        }
                    }
                }
            }
            let mut r2 = 0;
            let mut l2 = 0;
            for row in rows {
                if let OwnedValue::Record(pairs) = row {
                    let mut out = Vec::with_capacity(pairs.len());
                    for (k, v) in pairs {
                        let input = match v {
                            OwnedValue::Record(_) => {
                                let res = Input::Record(&l2_recs[r2]);
                                r2 += 1;
                                res
                            }
                            OwnedValue::List(_) => {
                                let res = Input::List(&l2_lists[l2]);
                                l2 += 1;
                                res
                            }
                            _ => scalar_input(v),
                        };
                        out.push((k.as_str(), input));
                    }
                    l1_recs.push(out);
                }
            }
            let mut r1 = 0;
            let mut top = Vec::with_capacity(rows.len());
            for row in rows {
                if matches!(row, OwnedValue::Record(_)) {
                    top.push(Input::Record(&l1_recs[r1]));
                    r1 += 1;
                } else {
                    top.push(scalar_input(row));
                }
            }
            work(Input::List(&top))
        }
    }
}

#[derive(Debug, PartialEq)]
struct Snapshot {
    props: Vec<Vec<(u16, OwnedValue)>>,
    frames: Vec<Frame>,
    nodes: Vec<u32>,
    tooltips: usize,
}

fn take_snapshot(session: &mut Session<'_>) -> Snapshot {
    let mut layout = PageLayout::default();
    session
        .show(&mut layout, &mut FixedHost, Size { width: 320.0, height: 2000.0 })
        .unwrap();
    let values = session.values();
    let mut props = Vec::new();
    let mut frames = Vec::new();
    let mut nodes = Vec::new();
    let mut tooltips = 0;
    for (i, item) in session.instances().iter().enumerate() {
        let mut entry = Vec::new();
        for p in item.properties.slice(session.properties()).unwrap_or_default() {
            if p.action.is_none() {
                if p.key == PropKey::Tooltip as u16 && !matches!(p.value, Value::Null) {
                    if let Value::String(id) = p.value
                        && !values.string(id).unwrap().is_empty()
                    {
                        tooltips += 1;
                    }
                }
                entry.push((p.key, OwnedValue::from_runtime(values, p.value)));
            }
        }
        props.push(entry);
        frames.push(layout.layout.n(layout.element(i).unwrap()).frame);
        nodes.push(item.node.0);
    }
    Snapshot { props, frames, nodes, tooltips }
}

fn empty_document(
    state: Vec<StateSlot>,
    exprs: Vec<Expr>,
    nodes: Vec<Node>,
    root: i32,
) -> Vec<u8> {
    let doc = Document {
        title: "".into(),
        state,
        exprs,
        actions: Vec::new(),
        nodes,
        root,
        functions: Vec::new(),
        handlers: Vec::new(),
        sources: Box::new([]),
        meta: Record::empty(),
        extra: None,
    };
    doc.encoded().unwrap()
}

#[test]
fn random_documents_match_fresh_pages() {
    for seed in 6202_u64..6266 {
        let mut g = Generator { state: seed };
        let mut exprs = vec![Expr::new(vec![Instr::Slot(0)])];
        let mut row_fields = Vec::new();
        let mut global_fields = Vec::new();
        let kinds = [
            NodeKind::Rect,
            NodeKind::Text,
            NodeKind::Zstack,
            NodeKind::Vstack,
            NodeKind::Text,
            NodeKind::Rect,
            NodeKind::Text,
        ];
        let mut nodes = Vec::new();
        for (index, &kind) in kinds.iter().enumerate() {
            let mut props = Vec::new();
            let count = g.next(6);
            for _ in 0..count {
                let key = KEYS[g.next(KEYS.len())];
                props.push(Prop::new(key, PropValue::Constant(constant(key, &mut g))));
            }
            let dyn_count = g.next(4);
            for _ in 0..dyn_count {
                let key = KEYS[g.next(KEYS.len())];
                let field = format!("p{}", exprs.len());
                if g.next(3) == 0 {
                    global_fields.push((field.clone(), key));
                    exprs.push(Expr::new(vec![Instr::Slot(1), Instr::Field(field.into())]));
                } else {
                    row_fields.push((field.clone(), key));
                    exprs.push(Expr::new(vec![Instr::Local(0), Instr::Field(field.into())]));
                }
                props.push(Prop::new(key, PropValue::Expr((exprs.len() - 1) as i32)));
                let extra = g.next(3);
                for _ in 0..extra {
                    let key = KEYS[g.next(KEYS.len())];
                    props.push(Prop::new(key, PropValue::Constant(constant(key, &mut g))));
                }
            }
            let children = if index == 3 { vec![4, 5] } else { Vec::new() };
            nodes.push(Node::new(kind, props, children));
        }
        nodes.push(Node::new(
            NodeKind::ForEach,
            vec![Prop::new(PropKey::Items, PropValue::Expr(0))],
            vec![0, 1, 2, 3, 6],
        ));
        nodes.push(Node::new(
            NodeKind::Vstack,
            vec![Prop::new(PropKey::Spacing, PropValue::Constant(CompilerValue::Int(2)))],
            vec![7],
        ));
        let make_rows = |g: &mut Generator, count: usize| {
            CompilerValue::list(
                (0..count)
                    .map(|_| {
                        CompilerValue::Record(Record::from_pairs(
                            row_fields
                                .iter()
                                .map(|(name, key)| (Rc::<str>::from(name.as_str()), constant(*key, g))),
                        ))
                    })
                    .collect(),
            )
        };
        let make_global = |g: &mut Generator| {
            CompilerValue::Record(Record::from_pairs(
                global_fields
                    .iter()
                    .map(|(name, key)| (Rc::<str>::from(name.as_str()), constant(*key, g))),
            ))
        };
        let mut initial = Generator { state: g.state };
        let initial_rows = make_rows(&mut initial, 12);
        let initial_global = make_global(&mut initial);
        let bytes = empty_document(
            vec![
                StateSlot { name: "rows".into(), initial: initial_rows.clone() },
                StateSlot { name: "global".into(), initial: initial_global.clone() },
            ],
            exprs,
            nodes,
            8,
        );

        let mut candidate =
            Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
        let mut state_rows = OwnedValue::from_compiler(&initial_rows);
        let mut state_global = OwnedValue::from_compiler(&initial_global);
        let mut step_g = Generator { state: seed.wrapping_mul(31) };

        for step in 0..8 {
            if step > 0 {
                let change = step_g.next(3);
                if change == 0 {
                    state_global = OwnedValue::from_compiler(&make_global(&mut step_g));
                    build_owned_input(&state_global, |input| {
                        candidate.step(&[Event::Set(SlotId(1), input)]).unwrap();
                    });
                } else {
                    let count = if change == 1 { 12 } else { 4 + step_g.next(20) };
                    state_rows = OwnedValue::from_compiler(&make_rows(&mut step_g, count));
                    build_owned_input(&state_rows, |input| {
                        candidate.step(&[Event::Set(SlotId(0), input)]).unwrap();
                    });
                }
            }
            let current = take_snapshot(&mut candidate);
            let fresh = build_owned_input(&state_rows, |r| {
                build_owned_input(&state_global, |gl| {
                    let mut reference = Session::open_with_state(
                        decode(&bytes, DecodeProfile::Bundled).unwrap(),
                        Trust::App,
                        &[(SlotId(0), r), (SlotId(1), gl)],
                    )
                    .unwrap();
                    take_snapshot(&mut reference)
                })
            });
            assert_eq!(current, fresh, "seed {seed} step {step}");
        }
    }
}

#[test]
fn repeated_sites_match_fresh_pages() {
    let color = |n: usize| CompilerValue::string(&format!("#{n:06x}"));
    let data: Vec<CompilerValue> = (0..40)
        .map(|row| {
            CompilerValue::Record(Record::from_pairs(
                (0..10).map(|i| (Rc::<str>::from(format!("c{i}")), color(row * 10 + i + 50))),
            ))
        })
        .collect();
    for unique in [false, true] {
        let mut exprs = vec![Expr::new(vec![Instr::Slot(0)])];
        let mut nodes = Vec::new();
        for i in 0..10 {
            exprs.push(Expr::new(vec![Instr::Local(0), Instr::Field(format!("c{i}").into())]));
            let border = if unique {
                PropValue::Expr((i + 1) as i32)
            } else {
                PropValue::Constant(color(i * 200_000 + 51))
            };
            nodes.push(Node::new(
                NodeKind::Rect,
                vec![
                    Prop::new(PropKey::BorderColor, border),
                    Prop::new(PropKey::BorderWidth, PropValue::Constant(CompilerValue::Int((i % 3 + 1) as i64))),
                    Prop::new(PropKey::Shadow, PropValue::Constant(CompilerValue::Double(0.25))),
                    Prop::new(PropKey::Padding, PropValue::Constant(CompilerValue::Int(2))),
                    Prop::new(PropKey::Background, PropValue::Constant(CompilerValue::string("#101010"))),
                ],
                Vec::new(),
            ));
        }
        nodes.push(Node::new(
            NodeKind::ForEach,
            vec![Prop::new(PropKey::Items, PropValue::Expr(0))],
            (0..10).collect(),
        ));
        nodes.push(Node::new(NodeKind::Vstack, Vec::new(), vec![10]));
        let bytes = empty_document(
            vec![StateSlot { name: "rows".into(), initial: CompilerValue::list(data.clone()) }],
            exprs,
            nodes,
            11,
        );
        let mut candidate =
            Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
        for version in 0..6 {
            let rows_val = if version == 0 {
                CompilerValue::list(data.clone())
            } else {
                CompilerValue::list((0..40).map(|i| color(version * 1024 + i)).collect())
            };
            let owned = OwnedValue::from_compiler(&rows_val);
            if version > 0 {
                build_owned_input(&owned, |input| {
                    candidate.step(&[Event::Set(SlotId(0), input)]).unwrap();
                });
            }
            let current = take_snapshot(&mut candidate);
            assert!(current.nodes.len() >= 400);
            let fresh = build_owned_input(&owned, |input| {
                let mut reference = Session::open_with_state(
                    decode(&bytes, DecodeProfile::Bundled).unwrap(),
                    Trust::App,
                    &[(SlotId(0), input)],
                )
                .unwrap();
                take_snapshot(&mut reference)
            });
            assert_eq!(current, fresh, "unique={unique} version={version}");
        }
    }
}

fn prop_of(session: &Session<'_>, index: usize, key: PropKey) -> OwnedValue {
    let values = session.values();
    session.instances()[index]
        .properties
        .slice(session.properties())
        .unwrap_or_default()
        .iter()
        .rev()
        .find(|p| p.key == key as u16 && p.action.is_none())
        .map_or(OwnedValue::Null, |p| OwnedValue::from_runtime(values, p.value))
}

#[test]
fn null_font_monospaced_focus_and_scroll_indicators_keep_inherited_or_default_values() {
    let bytes = compile_doc(
        r#"state titled = false
VStack { Text("a").font(titled ? "title" : null) }.font(size: 30)"#,
    );
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let text = 1;
    assert_eq!(prop_of(&session, text, PropKey::Font), OwnedValue::Null);
    assert_eq!(prop_of(&session, 0, PropKey::FontSize), OwnedValue::Int(30));
    session.step(&[Event::Set(SlotId(0), Input::Bool(true))]).unwrap();
    assert_eq!(prop_of(&session, text, PropKey::Font), OwnedValue::Text("title".into()));
    session.step(&[Event::Set(SlotId(0), Input::Bool(false))]).unwrap();
    assert_eq!(prop_of(&session, text, PropKey::Font), OwnedValue::Null);

    let bytes = compile_doc(
        r#"state plain = false
VStack { Text("a").monospaced(plain ? false : null) }.monospaced()"#,
    );
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    assert_eq!(prop_of(&session, 0, PropKey::Monospaced), OwnedValue::Bool(true));
    assert_eq!(prop_of(&session, 1, PropKey::Monospaced), OwnedValue::Null);
    session.step(&[Event::Set(SlotId(0), Input::Bool(true))]).unwrap();
    assert_eq!(prop_of(&session, 1, PropKey::Monospaced), OwnedValue::Bool(false));
    session.step(&[Event::Set(SlotId(0), Input::Bool(false))]).unwrap();
    assert_eq!(prop_of(&session, 1, PropKey::Monospaced), OwnedValue::Null);

    let bytes = compile_doc(
        r#"state locked = false
VStack {
    Rect().takesFocus(locked ? false : null)
    ScrollView { Text("a") }.scrollIndicators(locked ? false : null)
}"#,
    );
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    assert_eq!(prop_of(&session, 1, PropKey::TakesFocus), OwnedValue::Null);
    assert_eq!(prop_of(&session, 2, PropKey::ScrollIndicators), OwnedValue::Null);
    session.step(&[Event::Set(SlotId(0), Input::Bool(true))]).unwrap();
    assert_eq!(prop_of(&session, 1, PropKey::TakesFocus), OwnedValue::Bool(false));
    assert_eq!(prop_of(&session, 2, PropKey::ScrollIndicators), OwnedValue::Bool(false));
    session.step(&[Event::Set(SlotId(0), Input::Bool(false))]).unwrap();
    assert_eq!(prop_of(&session, 1, PropKey::TakesFocus), OwnedValue::Null);
    assert_eq!(prop_of(&session, 2, PropKey::ScrollIndicators), OwnedValue::Null);
}

#[test]
fn dynamic_text_keeps_modifiers_overrides_and_later_values_in_order() {
    let bytes = compile_doc(
        r#"state rows = ["one", "two", "three"]
state size = 80
VStack {
    for row in rows {
        Text(row).font(size: 12, weight: "medium").monospaced("digits").color(.white).contentTransition("pushNumeric").padding(size)
    }
}"#,
    );
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let row_texts = |s: &Session<'_>| -> Vec<usize> {
        s.instances()
            .iter()
            .enumerate()
            .filter_map(|(i, item)| (item.kind == Kind::Text as u8).then_some(i))
            .collect()
    };
    let initial: Vec<OwnedValue> = row_texts(&session)
        .into_iter()
        .map(|i| prop_of(&session, i, PropKey::Text))
        .collect();
    assert_eq!(
        initial,
        ["one", "two", "three"].map(|s| OwnedValue::Text(s.into()))
    );

    let next_rows = [
        Input::Text(""),
        Input::Text("два"),
        Input::Text("ثلاثة"),
        Input::Text("four"),
    ];
    session
        .step(&[
            Event::Set(SlotId(0), Input::List(&next_rows)),
            Event::Set(SlotId(1), Input::Int(120)),
        ])
        .unwrap();
    let mut reference = Session::open_with_state(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        Trust::App,
        &[
            (SlotId(0), Input::List(&next_rows)),
            (SlotId(1), Input::Int(120)),
        ],
    )
    .unwrap();
    let actual_snap = take_snapshot(&mut session);
    let ref_snap = take_snapshot(&mut reference);
    assert_eq!(actual_snap, ref_snap);
    let mut layout = PageLayout::default();
    session.show(&mut layout, &mut FixedHost, Size { width: 320.0, height: 2000.0 }).unwrap();
    let actual_rows = row_texts(&session);
    let ref_rows = row_texts(&reference);
    assert_eq!(actual_rows.len(), 4);
    for (a, b) in actual_rows.into_iter().zip(ref_rows) {
        let a_locals: Vec<OwnedValue> = session
            .instance_locals(a as u32)
            .unwrap()
            .iter()
            .map(|&v| OwnedValue::from_runtime(session.values(), v))
            .collect();
        let b_locals: Vec<OwnedValue> = reference
            .instance_locals(b as u32)
            .unwrap()
            .iter()
            .map(|&v| OwnedValue::from_runtime(reference.values(), v))
            .collect();
        assert_eq!(a_locals, b_locals);
        assert_eq!(layout.layout.tree.style(layout.element(a).unwrap()).padding.top, 120.0);
    }

    for override_prop in [
        Prop::new(PropKey::Text, PropValue::Constant(CompilerValue::string("fixed"))),
        Prop::new(
            PropKey::Spans,
            PropValue::Constant(CompilerValue::list(vec![rec(&[(
                "text",
                CompilerValue::string("span"),
            )])])),
        ),
    ] {
        let node = Node::new(
            NodeKind::Text,
            vec![
                Prop::new(PropKey::Text, PropValue::Expr(0)),
                Prop::new(PropKey::LineLimit, PropValue::Constant(CompilerValue::Int(1))),
                override_prop,
            ],
            Vec::new(),
        );
        let bytes = empty_document(
            vec![StateSlot { name: "title".into(), initial: CompilerValue::string("initial") }],
            vec![Expr::new(vec![Instr::Slot(0)])],
            vec![node],
            0,
        );
        let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
        let mut initial = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
        assert_eq!(take_snapshot(&mut session), take_snapshot(&mut initial));
        session.step(&[Event::Set(SlotId(0), Input::Text("changed"))]).unwrap();
        let mut reference = Session::open_with_state(
            decode(&bytes, DecodeProfile::Bundled).unwrap(),
            Trust::App,
            &[(SlotId(0), Input::Text("changed"))],
        )
        .unwrap();
        assert_eq!(take_snapshot(&mut session), take_snapshot(&mut reference));
    }
}

#[test]
fn moving_one_element_and_growing_shared_rows_keep_sibling_styles() {
    let bytes = compile_doc(
        r##"state rows = [1, 2, 3]
state width = 1
VStack {
    for row in rows {
        Rect().border("#123456", 2).shadow(radius: 3).frame(width: 40, height: 40).opacity(row == 2 ? 0.5 : 1)
    }
}"##,
    );
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let five = [1, 2, 3, 4, 5].map(Input::Int);
    session.step(&[Event::Set(SlotId(0), Input::List(&five))]).unwrap();
    let mut reference = Session::open_with_state(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        Trust::App,
        &[(SlotId(0), Input::List(&five))],
    )
    .unwrap();
    let snap = take_snapshot(&mut session);
    let ref_snap = take_snapshot(&mut reference);
    assert_eq!(snap, ref_snap);
    let rects: Vec<usize> = session
        .instances()
        .iter()
        .enumerate()
        .filter_map(|(i, item)| (item.kind == Kind::Rect as u8).then_some(i))
        .collect();
    assert_eq!(rects.len(), 5);
    assert_eq!(prop_of(&session, rects[2], PropKey::Opacity), OwnedValue::Int(1));
    assert_eq!(prop_of(&session, rects[1], PropKey::Opacity), OwnedValue::Double(0.5_f64.to_bits()));

    let move_bytes = compile_doc(
        r##"state moved = null
state shown = null
state tall = null
VStack {
    for row in range(3) {
        Rect().border("#123456", 2).shadow(radius: 3).frame(width: 40, height: 40)
            .offset(x: row == 1 ? moved : 0, y: row == 1 ? moved : 0)
            .scale(row == 1 ? moved : 1).rotation(row == 1 ? moved : 0).opacity(row == 1 ? shown : 1)
    }
    for row in range(3) {
        Rect().border("#123456", 2).frame(width: 40, height: 40).scale(x: row == 1 ? moved : 1, y: row == 1 ? tall : 1)
    }
}"##,
    );
    let mut session = Session::open(decode(&move_bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let initial = take_snapshot(&mut session);
    let rect_indices = |s: &Session<'_>| -> Vec<usize> {
        s.instances()
            .iter()
            .enumerate()
            .filter_map(|(i, item)| (item.kind == Kind::Rect as u8).then_some(i))
            .collect()
    };
    let rects = rect_indices(&session);
    let still = initial.props[rects[2]].clone();
    let still_stretched = initial.props[rects[5]].clone();

    let values = [
        OwnedValue::Double(0.25_f64.to_bits()),
        OwnedValue::Int(3),
        OwnedValue::Null,
        OwnedValue::Double(f64::NAN.to_bits()),
        OwnedValue::Int(3),
        OwnedValue::Double(f64::INFINITY.to_bits()),
        OwnedValue::Text("2".into()),
        OwnedValue::Double((-0.5_f64).to_bits()),
    ];
    for (value, tall) in values.iter().zip(values.iter().rev()) {
        build_owned_input(value, |v_in| {
            build_owned_input(tall, |t_in| {
                session
                    .step(&[
                        Event::Set(SlotId(0), v_in),
                        Event::Set(SlotId(1), v_in),
                        Event::Set(SlotId(2), t_in),
                    ])
                    .unwrap();
            });
        });
        let current = take_snapshot(&mut session);
        let fresh = build_owned_input(value, |v_in| {
            build_owned_input(tall, |t_in| {
                let mut reference = Session::open_with_state(
                    decode(&move_bytes, DecodeProfile::Bundled).unwrap(),
                    Trust::App,
                    &[(SlotId(0), v_in), (SlotId(1), v_in), (SlotId(2), t_in)],
                )
                .unwrap();
                take_snapshot(&mut reference)
            })
        });
        let rects = rect_indices(&session);
        assert_eq!(current, fresh, "{value:?} {tall:?}");
        assert_eq!(current.props[rects[2]], still, "{value:?}");
        assert_eq!(current.props[rects[5]], still_stretched, "{value:?}");
        assert_eq!(prop_of(&session, rects[1], PropKey::BorderWidth), OwnedValue::Int(2));
    }
}
