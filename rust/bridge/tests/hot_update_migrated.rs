#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust as CompileTrust, compile, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    identity::InstanceId,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{PageLayout, TextHost, TextItem},
        style::{AlignCode, Input as StyleInput},
        tree::Kind,
    },
    model::{Frame, SlotId, Trust, Value},
    session::{Event, Input, Session},
};
use std::collections::{HashMap, HashSet};

const SOURCE: &str = r#"state tick = 0
state show = true
state hide = false
state items = [1, 2, 3]
ScrollView {
    VStack(spacing: 2) {
        for i in range(12) {
            HStack(spacing: 8) {
                Text("Row \(i)")
                Spacer()
                if i % 3 == 0 && show { Text("\(tick + i) s").hidden(hide && i == 3) }
                Text("\((tick * 7 + i) % 100)").opacity((tick + i) % 2 == 0 ? 1 : 0.5)
            }.padding(h: 12, v: 4)
        }
        Group {
            Text("a").hidden(hide)
            if show { Text("b \(tick)") }
            for x in items { Text("item \(x) \(tick)") }
        }
    }
}"#;

#[derive(Default)]
struct CountingHost {
    calls: usize,
}

impl TextHost for CountingHost {
    fn text(&mut self, item: TextItem<'_>, max_width: f64) -> TextAnswer {
        self.calls += 1;
        let n = item.text.len() as f64 * 7.0;
        let size = if n <= max_width {
            Size { width: n, height: 17.0 }
        } else {
            Size { width: max_width, height: 17.0 * (n / max_width.max(1.0)).ceil() }
        };
        TextAnswer { size, reusable: true }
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

fn all_frames(layout: &mut PageLayout) -> Vec<Frame> {
    fn walk(tree: &mut loom_runtime::layout::tree::Tree, e: u32, out: &mut Vec<Frame>) {
        let laid = tree.laid(e);
        for i in 0..laid.len() {
            let child = tree.id(laid, i);
            out.push(tree.n(child).frame);
            walk(tree, child, out);
        }
    }
    let mut out = Vec::new();
    let root = layout.root();
    walk(&mut layout.layout.tree, root, &mut out);
    out
}

fn all_texts(session: &Session<'_>) -> Vec<String> {
    let values = session.values();
    session
        .instances()
        .iter()
        .filter(|item| item.kind == Kind::Text as u8)
        .map(|item| {
            item.properties
                .slice(session.properties())
                .unwrap_or_default()
                .iter()
                .rev()
                .find(|p| p.key == 0 && p.action.is_none())
                .map(|p| values.text(p.value).unwrap())
                .unwrap_or_default()
        })
        .collect()
}

#[test]
fn random_updates_lay_out_like_a_fresh_runtime() {
    let bytes = compile_doc(SOURCE);
    let viewport = Size { width: 320.0, height: 600.0 };
    let mut session = Session::open_restricted(&bytes, Trust::Untrusted, &[], &[]).unwrap();
    let mut layout = PageLayout::default();
    let mut host = CountingHost::default();
    session.show(&mut layout, &mut host, viewport).unwrap();

    let mut tick: i64 = 0;
    let mut show = true;
    let mut hide = false;
    let mut items: Vec<i64> = vec![1, 2, 3];
    let mut rng: u64 = 0x5EED_1234_5678_9ABC;
    let mut next = |bound: usize| {
        rng = rng.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((rng >> 33) % bound as u64) as usize
    };

    for step in 0..120_i64 {
        let mut events = Vec::new();
        let item_inputs: Vec<Input<'_>>;
        match next(5) {
            0 => {
                show = !show;
                events.push(Event::Set(SlotId(1), Input::Bool(show)));
            }
            1 => {
                hide = !hide;
                events.push(Event::Set(SlotId(2), Input::Bool(hide)));
            }
            2 => {
                let len = next(5) as i64;
                items = (0..len).map(|i| i * 3).collect();
                item_inputs = items.iter().map(|&v| Input::Int(v)).collect();
                events.push(Event::Set(SlotId(3), Input::List(&item_inputs)));
            }
            _ => {
                tick = step * 13 % 1000;
                events.push(Event::Set(SlotId(0), Input::Int(tick)));
            }
        }
        if step % 4 == 0 {
            tick = step;
            events.push(Event::Set(SlotId(0), Input::Int(tick)));
        }
        session.step(&events).unwrap();
        session.show(&mut layout, &mut host, viewport).unwrap();

        let fresh_items: Vec<Input<'_>> = items.iter().map(|&v| Input::Int(v)).collect();
        let mut fresh = Session::open_restricted(
            &bytes,
            Trust::Untrusted,
            &[
                (SlotId(0), Input::Int(tick)),
                (SlotId(1), Input::Bool(show)),
                (SlotId(2), Input::Bool(hide)),
                (SlotId(3), Input::List(&fresh_items)),
            ],
            &[],
        )
        .unwrap();
        let mut fresh_layout = PageLayout::default();
        fresh.show(&mut fresh_layout, &mut CountingHost::default(), viewport).unwrap();
        assert_eq!(all_frames(&mut layout), all_frames(&mut fresh_layout), "step {step}");
    }
}

#[test]
fn text_change_keeps_layout_children_and_hidden_change_rebuilds_them() {
    let bytes = compile_doc(SOURCE);
    let viewport = Size { width: 320.0, height: 600.0 };
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let mut layout = PageLayout::default();
    let mut host = CountingHost::default();
    session.show(&mut layout, &mut host, viewport).unwrap();

    let stack = layout.element(1).unwrap();
    let rows: Vec<u32> = {
        let laid = layout.layout.tree.laid(stack);
        (0..laid.len()).map(|i| layout.layout.tree.id(laid, i)).collect()
    };
    assert_eq!(rows.len(), 12 + 1 + 1 + 3);
    let row0 = rows[0];
    let row3 = rows[3];
    assert_eq!(layout.layout.tree.laid(row0).len(), 4);

    session.step(&[Event::Set(SlotId(0), Input::Int(5))]).unwrap();
    session.show(&mut layout, &mut host, viewport).unwrap();
    assert_eq!(layout.layout.tree.laid(stack).len(), 12 + 1 + 1 + 3);
    assert_eq!(layout.layout.tree.laid(row0).len(), 4);

    session.step(&[Event::Set(SlotId(2), Input::Bool(true))]).unwrap();
    session.show(&mut layout, &mut host, viewport).unwrap();
    assert_eq!(layout.layout.tree.laid(stack).len(), 12 + 1 + 3);
    assert_eq!(layout.layout.tree.laid(row3).len(), 3);

    session.step(&[Event::Set(SlotId(1), Input::Bool(false))]).unwrap();
    session.show(&mut layout, &mut host, viewport).unwrap();
    assert_eq!(layout.layout.tree.laid(stack).len(), 12 + 3);
    assert_eq!(layout.layout.tree.laid(row3).len(), 3);
    assert_eq!(layout.layout.tree.laid(row0).len(), 3);
}

#[test]
fn keyed_rows_keep_their_elements_across_in_order_and_shuffled_updates() {
    let bytes = compile_doc(
        r#"state items = []
VStack {
    for it in items key it.id {
        HStack { Text(it.name); Text("\(it.done)") }
    }
}"#,
    );
    let with_items = |ids: &[i64], k: i64, work: &mut dyn FnMut(Input<'_>)| {
        let names: Vec<String> = ids.iter().map(|id| format!("n{id}")).collect();
        let fields: Vec<[(&str, Input<'_>); 3]> = ids
            .iter()
            .zip(&names)
            .map(|(&id, name)| [
                ("id", Input::Int(id)),
                ("name", Input::Text(name)),
                ("done", Input::Int(id * 10 + k)),
            ])
            .collect();
        let records: Vec<Input<'_>> = fields.iter().map(|f| Input::Record(f)).collect();
        work(Input::List(&records));
    };

    let mut session = None;
    with_items(&[1, 2, 3, 4], 0, &mut |list| {
        session = Some(
            Session::open_restricted(&bytes, Trust::Untrusted, &[(SlotId(0), list)], &[]).unwrap(),
        );
    });
    let mut session = session.unwrap();
    let fe = session
        .instances()
        .iter()
        .position(|item| item.kind == Kind::ForEach as u8)
        .unwrap() as u32;
    let rows_of = |s: &Session<'_>| -> Vec<(i64, InstanceId)> {
        s.instances()
            .iter()
            .filter(|item| item.parent == Some(fe))
            .map(|item| {
                let Value::Int(key) = item.row_key.unwrap() else { panic!("expected int key") };
                (key, item.identity)
            })
            .collect()
    };

    let steps: &[&[i64]] = &[
        &[1, 2, 3, 4],
        &[1, 2, 3, 4, 5],
        &[1, 2, 3],
        &[0, 1, 2, 3],
        &[3, 2, 1, 0],
        &[3, 2, 2, 1],
        &[3, 2, 1, 2],
        &[],
        &[7, 8],
    ];
    let mut before: HashMap<i64, InstanceId> = rows_of(&session).into_iter().collect();
    for (k, &ids) in steps.iter().enumerate() {
        let mut fresh_texts = Vec::new();
        with_items(ids, k as i64 + 1, &mut |list| {
            session.step(&[Event::Set(SlotId(0), list)]).unwrap();
            let fresh = Session::open_restricted(
                &bytes,
                Trust::Untrusted,
                &[(SlotId(0), list)],
                &[],
            )
            .unwrap();
            fresh_texts = all_texts(&fresh);
        });
        let current = rows_of(&session);
        let keys: Vec<i64> = current.iter().map(|&(key, _)| key).collect();
        assert_eq!(keys, ids, "step {k}");
        assert_eq!(all_texts(&session), fresh_texts, "step {k}");
        let mut seen = HashSet::new();
        for &(key, id) in &current {
            if seen.insert(key)
                && let Some(&prev) = before.get(&key)
            {
                assert_eq!(id, prev, "step {k} kept row {key}");
            }
        }
        before.clear();
        for &(key, id) in &current {
            before.entry(key).or_insert(id);
        }
        assert_eq!(current.len(), ids.len());
    }
}

#[test]
fn alignment_from_state_relays_out_like_a_fresh_runtime() {
    let bytes = compile_doc(
        r#"state a = "top"
state b = "leading"
VStack(spacing: 4, alignment: b) {
    HStack(spacing: 2, alignment: a) {
        Text("x").frame(height: 30)
        Text("long text")
        Text("y").frame(height: 10)
    }
    ZStack(alignment: a) {
        Rectangle().frame(width: 100, height: 40)
        Text("z")
    }
    Text("short")
    HStack(alignment: .firstBaseline) { Text("p"); Text("q").padding(4) }
}"#,
    );
    let viewport = Size { width: 300.0, height: 400.0 };
    let mut session = Session::open_restricted(&bytes, Trust::Untrusted, &[], &[]).unwrap();
    let mut layout = PageLayout::default();
    let mut host = CountingHost::default();
    session.show(&mut layout, &mut host, viewport).unwrap();

    for (a, b) in [
        ("bottom", "trailing"),
        ("center", "center"),
        ("firstBaseline", "leading"),
        ("bottomTrailing", "trailing"),
        ("top", "leading"),
        ("", "stretch"),
    ] {
        session
            .step(&[Event::Set(SlotId(0), Input::Text(a)), Event::Set(SlotId(1), Input::Text(b))])
            .unwrap();
        session.show(&mut layout, &mut host, viewport).unwrap();

        let mut fresh = Session::open_restricted(
            &bytes,
            Trust::Untrusted,
            &[(SlotId(0), Input::Text(a)), (SlotId(1), Input::Text(b))],
            &[],
        )
        .unwrap();
        let mut fresh_layout = PageLayout::default();
        fresh.show(&mut fresh_layout, &mut CountingHost::default(), viewport).unwrap();
        assert_eq!(all_frames(&mut layout), all_frames(&mut fresh_layout), "{a} {b}");
        let root = fresh_layout.root();
        let hstack = fresh_layout.layout.tree.children(root)[0];
        assert_eq!(fresh_layout.layout.tree.style(root).align.axis(0), AlignCode::new(StyleInput::Text(b)).axis(0));
        assert_eq!(fresh_layout.layout.tree.style(hstack).align.axis(1), AlignCode::new(StyleInput::Text(a)).axis(1));
    }
}

#[test]
fn texts_in_a_row_are_measured_once_per_change_and_lay_out_like_a_fresh_runtime() {
    let bytes = compile_doc(
        r#"state tick = 0
VStack(spacing: 2) {
    for i in range(20) {
        HStack(spacing: 8) {
            Text("Row \(i)")
            Spacer()
            Text("\(tick * 37 + i) s").padding(h: 3)
            Text("a fairly long trailing text that has to shrink \(tick)").lineLimit(1)
        }
    }
}"#,
    );
    let viewport = Size { width: 260.0, height: 600.0 };
    let mut session = Session::open_restricted(&bytes, Trust::Untrusted, &[], &[]).unwrap();
    let mut layout = PageLayout::default();
    let mut host = CountingHost::default();
    session.show(&mut layout, &mut host, viewport).unwrap();

    for t in 1..=5_i64 {
        session.step(&[Event::Set(SlotId(0), Input::Int(t))]).unwrap();
        host.calls = 0;
        session.show(&mut layout, &mut host, viewport).unwrap();
        assert!(host.calls <= 20 * 10, "tick {t}: {}", host.calls);
        let mut fresh = Session::open_restricted(
            &bytes,
            Trust::Untrusted,
            &[(SlotId(0), Input::Int(t))],
            &[],
        )
        .unwrap();
        let mut fresh_layout = PageLayout::default();
        fresh.show(&mut fresh_layout, &mut CountingHost::default(), viewport).unwrap();
        assert_eq!(all_frames(&mut layout), all_frames(&mut fresh_layout), "tick {t}");
    }
}
