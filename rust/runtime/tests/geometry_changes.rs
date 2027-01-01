#![forbid(unsafe_code)]

#[path = "layout_support/cells.rs"]
mod cells;
pub mod layout_support;

use cells::Cells;
use layout_support::{bytes, hosted, open, place_host};
use loom_runtime::{
    layout::box_model::Size,
    layout::page::PageLayout,
    model::{SlotId, Trust, Value},
    page::{HostPlacement, Surface},
    session::{Event, Input, Session},
};

fn slot(session: &Session<'_>, name: &str) -> SlotId {
    let doc = session.document();
    SlotId(
        doc.slots
            .iter()
            .position(|slot| doc.constants.string(slot.name) == Some(name))
            .unwrap() as u32,
    )
}

fn value(session: &Session<'_>, name: &str) -> Value {
    session.state()[slot(session, name).0 as usize]
}

fn frame(session: &Session<'_>, value: Value, expected: &[(&str, i64)]) {
    let values = session.values();
    let Value::Record(record) = value else {
        panic!("expected geometry record, got {value:?}")
    };
    assert_eq!(values.record(record).unwrap().0.len(), expected.len());
    for &(key, number) in expected {
        assert_eq!(
            values.lookup(value, key).unwrap(),
            Value::Int(number),
            "{key}"
        );
    }
}

fn show(page: &mut PageLayout, session: &mut Session<'_>) {
    page.show(
        session,
        &mut Cells,
        Size {
            width: 100.0,
            height: 60.0,
        },
    )
    .unwrap();
}

#[test]
fn horizontal_offsets_start_at_leading_edge() {
    let data = bytes(HORIZONTAL_GEOMETRY);
    for rtl in [false, true] {
        let mut session = open(&data, &[], Trust::Untrusted);
        let mut page = PageLayout::default();
        page.layout.right_to_left = rtl;
        show(&mut page, &mut session);
        let root = page.root();
        for (leading, distance) in [(0, 0.0), (30, 30.0), (200, 170.0)] {
            if distance != 0.0 {
                assert!(page.scroll_by(root, if rtl { -distance } else { distance }));
                show(&mut page, &mut session);
            }
            assert_eq!(value(&session, "offset"), Value::Int(leading));
            let bounds = value(&session, "box");
            assert_eq!(
                session.values().lookup(bounds, "x").unwrap(),
                Value::Int(leading)
            );
            assert_eq!(
                session.values().lookup(bounds, "fromTrailing").unwrap(),
                Value::Int(200 - leading)
            );
        }
        let revision = session.revision();
        show(&mut page, &mut session);
        assert_eq!(session.revision(), revision);
    }
}

#[test]
fn a_host_reports_horizontal_scroll_only_on_final_placement() {
    let data = bytes(HORIZONTAL_GEOMETRY);
    for right_to_left in [false, true] {
        let mut host = hosted(&data, &[], Trust::Untrusted);
        let root = &host.session().instances()[0];
        let (node, id) = (root.node.0, root.identity);
        let viewport = Size { width: 100., height: 60. };
        let mut published = -1;
        for leading in [0, 30, 200] {
            let x = (if right_to_left { 200 - leading } else { leading }) as f64;
            let scroll = [(node, Some(id.0), [x, 0., 0., 0., 0., 0.], false, false)];
            for layout_only in [true, false] {
                let surface = Surface { viewport, right_to_left, layout_only, ..Surface::default() };
                let options = HostPlacement {
                    curve: None,
                    heights: Vec::new(),
                    holds_hidden_pages: false,
                    resize: false,
                    reflow: false,
                    margin: 250.,
                    least_pass_limit: 16_384,
                    measures_per_view: 64,
                    fractional: false,
                };
                host.place_host_frames(&mut Cells, surface, options, &scroll, Vec::new(), (false, 0, None)).unwrap();
                assert_eq!(host.scroll_offsets(id).unwrap().0.x, x);
                if !layout_only {
                    published = leading;
                }
                let session = host.session();
                assert_eq!(value(session, "offset"), Value::Int(published));
                let bounds = value(session, "box");
                if published < 0 {
                    assert_eq!(bounds, Value::Null);
                } else {
                    assert_eq!(session.values().lookup(bounds, "x").unwrap(), Value::Int(published));
                    assert_eq!(session.values().lookup(bounds, "fromTrailing").unwrap(), Value::Int(200 - published));
                }
            }
        }
    }
}

#[test]
fn only_fitting_alternative_publishes() {
    let data = bytes(GEOMETRY_FITS);
    let mut session = open(&data, &[], Trust::Untrusted);
    show(&mut PageLayout::default(), &mut session);
    assert_eq!(value(&session, "wide"), Value::Null);
    assert_eq!(
        session
            .values()
            .lookup(value(&session, "narrow"), "width")
            .unwrap(),
        Value::Int(50)
    );
}

#[test]
fn change_handler_receives_published_frame() {
    let data = bytes(GEOMETRY_CHANGED);
    let mut session = open(&data, &[], Trust::Untrusted);
    let mut page = PageLayout::default();
    let mut host = hosted(&data, &[], Trust::Untrusted);
    for _ in 0..2 {
        show(&mut page, &mut session);
        place_host(&mut host, &mut Cells, Size { width: 100., height: 60. });
        for session in [&session, host.session()] {
            let bounds = value(session, "box");
            let expected = [("height", 20), ("rootX", 7), ("rootY", 5), ("width", 40)];
            frame(session, bounds, &expected);
            let Value::List(seen) = value(session, "seen") else {
                panic!("expected onChange values")
            };
            let seen = session.values().list(seen).unwrap();
            assert_eq!(seen.len(), 1);
            frame(session, seen[0], &expected);
        }
    }
}

#[test]
fn scroll_handler_receives_geometry_unless_offset_is_bound() {
    for (code, bound) in [(SCROLL_GEOMETRY_FREE, false), (SCROLL_GEOMETRY_BOUND, true)] {
        let data = bytes(code);
        let mut session = open(&data, &[], Trust::Untrusted);
        let mut page = PageLayout::default();
        for y in [0, 100] {
            if y > 0 {
                assert!(page.scroll_by(page.root(), 100.0));
            }
            show(&mut page, &mut session);
            let bounds = value(&session, "box");
            assert_eq!(session.values().lookup(bounds, "y").unwrap(), Value::Int(y));
            let seen = value(&session, "seen");
            if bound {
                assert_eq!(seen, Value::Int(y));
            } else {
                let (Value::Record(seen), Value::Record(bounds)) = (seen, bounds) else {
                    panic!("expected scroll geometry for the unbound handler");
                };
                let values = session.values();
                assert_eq!(values.record(seen).unwrap(), values.record(bounds).unwrap());
            }
        }
    }
}

#[test]
fn hidden_or_removed_container_publishes_nothing() {
    for code in [GEOMETRY_HIDDEN, GEOMETRY_REMOVED] {
        let data = bytes(code);
        let mut session = open(&data, &[], Trust::Untrusted);
        let mut page = PageLayout::default();
        let shown_slot = slot(&session, "shown");
        for (shown, count) in [(false, 0), (true, 1), (false, 1)] {
            session
                .step(&[Event::Set(shown_slot, Input::Bool(shown))])
                .unwrap();
            show(&mut page, &mut session);
            let bounds = value(&session, "box");
            if count == 0 {
                assert_eq!(bounds, Value::Null);
            } else {
                frame(
                    &session,
                    bounds,
                    &[("height", 20), ("rootX", 7), ("rootY", 63), ("width", 40)],
                );
            }
            assert_eq!(value(&session, "changes"), Value::Int(count));
        }
    }
}

const HORIZONTAL_GEOMETRY: &str = concat!(
    "4c4f4f4d04000300066f666673657403626f7800020103010200000000021100020a0003d8040b000314001e0004e4",
    "0003000a0003c8010b000314e500030201000100000700",
);

const GEOMETRY_FITS: &str = concat!(
    "4c4f4f4d040003000477696465066e6172726f77000201000200000000031100030a000390030b000314e500030000",
    "1100030a0003640b000314e5000302001b00000200010200000700",
);

const GEOMETRY_CHANGED: &str = concat!(
    "4c4f4f4d0400050003626f78047365656e076c656164696e6708696e66696e69747900020100020600000101020001",
    "01010100031100040a0003500b000328e50003002403000005000000000005020005030800030e0600030a0d000504",
    "0f0005040200010200000700",
);

const SCROLL_GEOMETRY_FREE: &str = concat!(
    "4c4f4f4d04000400017903626f78047365656e00030103010200030000010102000101000200021100020a0003c801",
    "0b0003d804000c00040a0003c8010b0003c801e500030224030001000100000700",
);

const SCROLL_GEOMETRY_BOUND: &str = concat!(
    "4c4f4f4d04000400017903626f78047365656e00030103010200030000010102000101000200021100020a0003c801",
    "0b0003d804000c0005e40003000a0003c8010b0003c801e500030224030001000100000700",
);

const GEOMETRY_HIDDEN: &str = concat!(
    "4c4f4f4d040006000573686f776e03626f78076368616e676573076c656164696e6708696e66696e69747900030101",
    "02000303000002030102000302060002010005000101000200051100020a0003500b000364001100040a0003500b00",
    "0328e500030224030000000001290101010105000000000005020005040800030e0600030a0d0005050f0005050300",
    "02030400000700",
);

const GEOMETRY_REMOVED: &str = concat!(
    "4c4f4f4d040007000573686f776e03626f78076368616e6765730466616465076c656164696e6708696e66696e6974",
    "79000301010200030300000203010200030206000101000101000200081100020a0003500b000364001100040a0003",
    "500b000328e50003022403000000000133000504010113000001020f00012601010103000000010405000000000005",
    "020005050800030e0600030a0d0005060f000506030005060700000700",
);
