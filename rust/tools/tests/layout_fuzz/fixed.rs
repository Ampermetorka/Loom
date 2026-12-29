use super::random::watch;
use super::text::{Words, font, text_metrics};
use crate::layout_support::{open, property};
use crate::page_source::{compile_page, realize_all};
use loom_runtime::{
    layout::{
        box_model::Size,
        page::PageLayout,
        tree::{Kind, WidthRange, bit},
    },
    model::{SlotId, Trust},
    session::{Event, Input, ListOp},
};

fn size(width: f64, height: f64) -> Size {
    Size { width, height }
}

fn width_range(page: &PageLayout) -> WidthRange {
    page.layout.n(page.root()).range
}

#[test]
fn narrower_proposals_reuse_whole_boxes() {
    for code in [
        r#"VStack { Text("one two"); Text("three") }.padding(4)"#,
        r#"ZStack { Text("one two"); Circle().frame(width: 20, height: 20) }"#,
        r#"HStack { Text("one two"); Text("three") }.padding(4)"#,
        r#"VStack { HStack { Text("one"); Text("two") }; Text("three") }"#,
    ] {
        let data = compile_page(code);
        let session = open(&data, &[], Trust::Untrusted);
        let mut page = PageLayout::default();
        let mut words = Words::default();
        let wide = page
            .measure_root(&session, &mut words, size(400.0, 800.0))
            .unwrap();
        let before = page.layout.measure_count;
        for width in [233.5, wide.width] {
            assert_eq!(
                page.measure_root(&session, &mut words, size(width, 800.0))
                    .unwrap(),
                wide
            );
        }
        assert_eq!(page.layout.measure_count, before);
        page.measure_root(&session, &mut words, size(wide.width - 0.25, 800.0))
            .unwrap();
        assert!(page.layout.measure_count > before);
        let narrow = page.layout.measure_count;
        assert_eq!(
            page.measure_root(&session, &mut words, size(300.0, 800.0))
                .unwrap(),
            wide
        );
        assert_eq!(page.layout.measure_count, narrow);
    }
}

#[test]
fn root_edit_restores_width_reuse() {
    let data = compile_page(ROOT_EDIT);
    let mut session = open(&data, &[], Trust::Untrusted);
    let mut page = PageLayout::default();
    let mut words = Words::default();
    let viewport = size(400.0, 500.0);
    page.layout(&session, &mut words, viewport).unwrap();
    assert_eq!(width_range(&page), WidthRange::Narrower);
    session
        .step(&[Event::Set(SlotId(0), Input::Text("much longer"))])
        .unwrap();
    page.layout(&session, &mut words, viewport).unwrap();
    assert_eq!(width_range(&page), WidthRange::Exact);
    for &child in page.layout.children(page.root()) {
        assert_eq!(page.layout.n(child).range, WidthRange::Narrower);
    }
    page.layout(&session, &mut words, size(350.0, 500.0))
        .unwrap();
    assert_eq!(width_range(&page), WidthRange::Narrower);
    let before = page.layout.measure_count;
    page.measure_root(&session, &mut words, size(300.0, 500.0))
        .unwrap();
    assert_eq!(page.layout.measure_count, before);
}

#[test]
fn wrapped_text_does_not_certify_parent() {
    for limit in [1, 2, 0] {
        let data = compile_page(&format!(
            r#"VStack {{ Text("one two three four five six").lineLimit({limit}) }}"#
        ));
        let session = open(&data, &[], Trust::Untrusted);
        let mut page = PageLayout::default();
        let mut words = Words::default();
        assert!(
            page.measure_root(&session, &mut words, size(88.0, 800.0))
                .unwrap()
                .width
                < 88.0
        );
        let before = page.layout.measure_count;
        page.measure_root(&session, &mut words, size(87.0, 800.0))
            .unwrap();
        assert!(page.layout.measure_count > before);
    }
}

#[test]
fn same_size_truncation_loses_width_range() {
    let data = compile_page(TRUNCATION);
    let mut session = open(&data, &[], Trust::Untrusted);
    let mut page = PageLayout::default();
    let mut words = Words::default();
    let viewport = size(100.0, 500.0);
    page.layout(&session, &mut words, viewport).unwrap();
    let measured = page.layout.n(page.root()).answer;
    assert_eq!(width_range(&page), WidthRange::Narrower);
    session
        .step(&[Event::Set(
            SlotId(0),
            Input::Text("one longwordwithoutanyspaces"),
        )])
        .unwrap();
    page.layout(&session, &mut words, viewport).unwrap();
    assert_eq!(page.layout.n(page.root()).answer, measured);
    assert_eq!(width_range(&page), WidthRange::Exact);
}

#[test]
fn tight_proposals_keep_the_ideal_row() {
    let data = compile_page(IDEAL_ROW);
    let session = open(&data, &[], Trust::Untrusted);
    let mut page = PageLayout::default();
    let mut words = Words::default();
    let ideal = page
        .measure_root(&session, &mut words, size(500.0, 500.0))
        .unwrap();
    for width in [100.0, 90.0, 80.0, 70.0] {
        page.measure_root(&session, &mut words, size(width, 500.0))
            .unwrap();
    }
    let before = page.layout.measure_count;
    for width in [350.0, 600.0] {
        assert_eq!(
            page.measure_root(&session, &mut words, size(width, 500.0))
                .unwrap(),
            ideal
        );
    }
    assert_eq!(page.layout.measure_count, before);
}

fn after_resize(code: &str) {
    let data = compile_page(code);
    let session = open(&data, &[], Trust::Untrusted);
    let mut page = PageLayout::default();
    let mut words = Words::default();
    for width in [320.0, 150.0, 320.0] {
        page.layout(&session, &mut words, size(width, 800.0))
            .unwrap();
    }
    let fresh = open(&data, &[], Trust::Untrusted);
    let mut cold = PageLayout::default();
    cold.layout(&fresh, &mut Words::default(), size(320.0, 800.0))
        .unwrap();
    assert_eq!(watch(&page, &session, false), watch(&cold, &fresh, false));
}

#[test]
fn nested_baseline_row_after_resize() {
    after_resize(NESTED_BASELINE);
}

#[test]
fn baseline_children_when_width_returns() {
    after_resize(BASELINE_RETURNS);
}

#[test]
fn baseline_fill_height() {
    let label = Input::Text("one two three four five six seven eight nine ten");
    for child in [
        r#"Image("icon").fillHeight()"#,
        "VStack { Rect().frame(width: 9).fillHeight() }",
        r#"Rect().frame(width: 9, height: "50%")"#,
    ] {
        let data = compile_page(&format!(
            r#"state label = "a"
VStack {{
    HStack(spacing: 0, align: .firstBaseline) {{
        VStack(align: .trailing) {{
            HStack(spacing: 120, align: .firstBaseline) {{ Text("two words"); {child} }}
        }}.frame(maxWidth: 8)
        Text(label)
    }}
}}"#
        ));
        let frames = |edits: &[Input<'_>]| {
            let mut session = open(&data, &[], Trust::Untrusted);
            let mut page = PageLayout::default();
            let mut words = Words::default();
            for &edit in edits {
                session.step(&[Event::Set(SlotId(0), edit)]).unwrap();
                page.layout(&session, &mut words, size(320.0, 800.0))
                    .unwrap();
            }
            watch(&page, &session, false)
        };
        assert_eq!(frames(&[Input::Text("a"), label]), frames(&[label]));
    }
}

#[test]
fn same_size_baseline_measurements() {
    let measures = |code: &str| {
        let data = compile_page(code);
        let session = open(&data, &[], Trust::Untrusted);
        let mut page = PageLayout::default();
        page.layout(&session, &mut Words::default(), size(320.0, 800.0))
            .unwrap();
        page.layout.measure_count
    };
    assert!(
        measures(&baseline_measure_source("firstBaseline"))
            <= 2 * measures(&baseline_measure_source("center"))
    );
}

#[test]
fn text_after_zero_width() {
    let data = compile_page(BASELINE_ZERO);
    let mut session = open(&data, &[], Trust::Untrusted);
    let mut page = PageLayout::default();
    let mut words = Words::default();
    page.layout(&session, &mut words, size(320.0, 800.0))
        .unwrap();
    page.layout(&session, &mut words, size(0.0, 800.0)).unwrap();
    let remove = ListOp::Remove {
        key: Input::Int(1),
        at: None,
    };
    assert!(session.apply_list_ops(SlotId(4), None, &[remove]).unwrap());
    page.layout(&session, &mut words, size(0.0, 800.0)).unwrap();
    page.layout(&session, &mut words, size(12.0, 800.0))
        .unwrap();
    let mut stale = 0;
    for (at, instance) in session
        .instances()
        .iter()
        .enumerate()
        .filter(|(_, instance)| instance.kind == Kind::Text as u8)
    {
        let element = page.element(at).unwrap();
        let node = page.layout.n(element);
        let Some(&(laid, _)) = words.laid.get(&instance.identity) else {
            continue;
        };
        if node.frame.width > 0.0 {
            let inner =
                (node.frame.width - page.layout.style(element).padding.horizontal()).max(0.0);
            let Some(text) = property(&session, at, 0) else {
                continue;
            };
            let text = session.values().text(text).unwrap();
            let limit = property(&session, at, 27)
                .and_then(|v| session.values().integer(v))
                .unwrap_or(0);
            let font = font(&session, at);
            stale += usize::from(
                text_metrics(&text, laid, limit, font) != text_metrics(&text, inner, limit, font),
            );
        }
    }
    assert_eq!(stale, 0);
}

#[test]
fn column_title_after_live_resize() {
    let data = compile_page(COLUMN_TITLE);
    let session = open(&data, &[], Trust::Untrusted);
    let mut live = PageLayout::default();
    let mut words = Words::default();
    live.layout(&session, &mut words, size(160.0, 40.0))
        .unwrap();
    live.layout.visible_resize_only = true;
    live.layout(&session, &mut words, size(90.0, 40.0)).unwrap();
    live.layout.visible_resize_only = false;
    assert!(!live.layout.take_deferred_resize());
    let mut full = PageLayout::default();
    full.layout(&session, &mut Words::default(), size(90.0, 40.0))
        .unwrap();
    let title = session
        .instances()
        .iter()
        .position(|i| i.kind == Kind::Text as u8)
        .unwrap();
    let expected = full.layout.n(full.element(title).unwrap()).frame;
    assert!(expected.y > 0.0);
    assert_eq!(live.layout.n(live.element(title).unwrap()).frame, expected);
}

#[test]
fn list_extents_after_live_resize() {
    let message = "See you tomorrow and bring the slides from the long meeting please";
    let row = format!(r#"Text(i % 3 == 0 ? "Photo" : "{message}")"#);
    let fixed = format!(r#"Text("{message}").padding(8)"#);
    for list in [
        format!("List(spacing: 4) {{ for i in range(6) key i {{ {row}.padding(8) }} }}"),
        format!("List {{ {} }}", [fixed.as_str(); 8].join("; ")),
        format!("LazyGrid(columns: 2) {{ for i in range(8) key i {{ {row} }} }}"),
    ] {
        let data = compile_page(&format!(
            r#"ScrollView {{
    Text("Header that wraps when the window gets narrow enough, and then the list moves down").padding(8)
    {list}
}}"#
        ));
        for (first, last) in [(160.0, 600.0), (600.0, 160.0)] {
            let mut session = open(&data, &[], Trust::Untrusted);
            let lists: Vec<_> = session
                .instances()
                .iter()
                .filter_map(|i| {
                    session
                        .lazy_rows(i.identity)
                        .map(|(count, _)| (i.identity, count))
                })
                .collect();
            for (id, count) in lists {
                realize_all(&mut session, id, count);
            }
            let mut live = PageLayout::default();
            live.layout.resize_margin = 0.0;
            let mut words = Words::default();
            live.layout(&session, &mut words, size(first, 200.0))
                .unwrap();
            live.layout.visible_resize_only = true;
            live.layout(&session, &mut words, size(last, 200.0))
                .unwrap();
            live.layout.visible_resize_only = false;
            if live.layout.take_deferred_resize() {
                live.layout(&session, &mut words, size(last, 200.0))
                    .unwrap();
            }
            let height = live.layout.content(live.root()).height;
            let root = live.root();
            live.layout.tree.invalidate_subtree(root);
            live.layout(&session, &mut words, size(last, 200.0))
                .unwrap();
            assert_eq!(
                height,
                live.layout.content(root).height,
                "{first} to {last}"
            );
        }
    }
}

fn stack_check(anchor: bool) {
    let data = compile_page(LIVE_STACK);
    let labels: Vec<_> = (0..300)
        .map(|i| {
            let subject = if i % 4 == 0 {
                "slides from the long meeting"
            } else {
                "notes"
            };
            let body = if i % 3 == 0 {
                "Photo".into()
            } else {
                format!(
                    "See you at {} tomorrow and bring the {subject} please",
                    i % 12 + 1
                )
            };
            let time = if i % 5 == 0 {
                "now".into()
            } else {
                format!("12:{}", 10 + i % 50)
            };
            (body, time)
        })
        .collect();
    let rows: Vec<_> = labels
        .iter()
        .enumerate()
        .map(|(i, (body, time))| {
            [
                ("id", Input::Int(i as i64)),
                ("initials", Input::Text(if i % 2 == 0 { "AB" } else { "C" })),
                (
                    "name",
                    Input::Text(if i % 7 == 0 {
                        "Dmitri Ivanova"
                    } else {
                        "Anna Lopez"
                    }),
                ),
                ("time", Input::Text(time)),
                ("body", Input::Text(body)),
            ]
        })
        .collect();
    let inputs: Vec<_> = rows.iter().map(|row| Input::Record(row)).collect();
    let session = open(
        &data,
        &[(SlotId(0), Input::List(&inputs))],
        Trust::Untrusted,
    );
    let (mut live, mut full) = (PageLayout::default(), PageLayout::default());
    let (mut live_words, mut full_words) = (Words::default(), Words::default());
    let widths = [
        320.0, 301.0, 287.5, 260.0, 333.0, 410.0, 520.0, 515.0, 290.0, 240.0, 377.0, 460.0,
    ];
    live.layout(&session, &mut live_words, size(360.0, 600.0))
        .unwrap();
    full.layout(&session, &mut full_words, size(360.0, 600.0))
        .unwrap();
    if anchor {
        assert!(live.scroll_by(live.root(), 4321.0));
        assert!(full.scroll_by(full.root(), 4321.0));
    }
    let measures = (live.layout.measure_count, full.layout.measure_count);
    live.layout.visible_resize_only = true;
    for width in widths {
        live.layout(&session, &mut live_words, size(width, 600.0))
            .unwrap();
        full.layout(&session, &mut full_words, size(width, 600.0))
            .unwrap();
    }
    assert!(live.layout.has_deferred_resize());
    if !anchor {
        assert!(
            (live.layout.measure_count - measures.0) * 5 < full.layout.measure_count - measures.1
        );
    }
    let offset = live.layout.offset(live.root()).y;
    let first = anchor.then(|| {
        let column = live.layout.children(live.root())[0];
        let laid = live.layout.laid(column);
        let row = (0..laid.len())
            .map(|i| live.layout.id(laid, i))
            .find(|&child| {
                let node = live.layout.n(child);
                !node.has(bit::NEEDS) && node.frame.y + node.frame.height > offset
            })
            .expect("visible stack row");
        (row, live.layout.n(row).frame.y - offset)
    });
    live.layout.visible_resize_only = false;
    assert!(live.layout.take_deferred_resize());
    live.layout(&session, &mut live_words, size(460.0, 600.0))
        .unwrap();
    assert_eq!(watch(&live, &session, false), watch(&full, &session, false));
    let now = live.layout.offset(live.root()).y;
    if let Some((row, screen_y)) = first {
        assert_eq!(live.layout.n(row).frame.y - now, screen_y);
        assert_ne!(now, offset);
    } else {
        assert_eq!(
            live.layout.offset(live.root()),
            full.layout.offset(full.root())
        );
    }
}

#[test]
fn visible_stack_resize() {
    stack_check(false);
}

#[test]
fn finish_resize_keeps_first_visible_row() {
    stack_check(true);
}

const ROOT_EDIT: &str = r#"state label = "one"
VStack { Text(label); Text("two") }.padding(4)"#;

const TRUNCATION: &str = r#"state label = "one"
VStack { Text(label).lineLimit(1) }"#;

const IDEAL_ROW: &str = r#"HStack { Text("one two three four"); Text("five six seven") }"#;

const NESTED_BASELINE: &str = r#"VStack {
    HStack(spacing: 4, align: .firstBaseline) {
        HStack(spacing: 37.5, align: .firstBaseline) {
            Text("longwordwithoutanyspaces end")
            Circle()
        }.frame(maxWidth: .infinity)
        Text("a")
    }
}"#;

const BASELINE_RETURNS: &str = r#"state b1 = true
state b2 = false
state s0 = "a"
state s2 = "longwordwithoutanyspaces"
state n2 = 37.5
VStack {
HStack(spacing: 4, align: .firstBaseline) {
if b2 {
Text("never shown end")
} else {
HStack(spacing: n2, align: .firstBaseline) {
Text("\(s2) end")
Circle()
}.frame(maxWidth: b1 ? .infinity : 120)
Text(s0)
}
}
}"#;

fn baseline_measure_source(alignment: &str) -> String {
    let row = format!(
        r#"HStack(align: .{alignment}) {{ VStack {{ VStack {{ VStack {{ Text("one"); Text("two") }}; Text("three") }}; Text("four") }}; Text("five") }}"#
    );
    format!("VStack {{\n{}\n}}", [row.as_str(); 20].join("\n"))
}

const BASELINE_ZERO: &str = r#"state s4 = "two words"
state n0 = 4.0
state n1 = 10.0
state b1 = true
state rows = [["id": 1, "name": "one", "rank": 1], ["id": 2, "name": "two words", "rank": 2], ["id": 3, "name": "a few more words here", "rank": 3]]
VStack {
HStack(spacing: 120, align: .bottom) {
if b1 {
HStack(spacing: 120, align: .bottom) {
List(spacing: 60) {
for row in rows key row.id {
Text(row.name).frame(height: n1)
}
}.frame(height: n0)
Text(s4)
Circle().frame(maxWidth: .infinity).padding(2)
}
} else {
Text("never shown")
}
}
}"#;

const COLUMN_TITLE: &str = r#"ScrollView {
    VStack {
        Text("wrapping title")
        Rectangle().frame(width: 128, height: 30)
    }
}"#;

const LIVE_STACK: &str = r#"state rows = []
state wide = false
ScrollView {
    VStack(spacing: 4) {
        Text("Header that wraps when the window gets narrow enough").padding(8)
        for r in rows key r.id {
            HStack(spacing: 10) {
                ZStack {
                    Circle().frame(width: 40, height: 40)
                    Text(r.initials)
                }
                VStack(spacing: 2, align: .leading) {
                    HStack {
                        Text(r.name).lineLimit(1)
                        Spacer()
                        Text(r.time)
                    }
                    Text(r.body).lineLimit(wide ? 0 : 2)
                }
            }
            .padding(h: 10, v: 6)
            .margin(r.id % 5 == 0 ? 2 : 0)
        }
    }
}"#;
