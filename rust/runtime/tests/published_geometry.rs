#![forbid(unsafe_code)]
pub mod layout_support;

use layout_support::{bytes, hosted, place_host};
use loom_runtime::layout::box_model::Size;
use loom_runtime::layout::engine::TextAnswer;
use loom_runtime::layout::page::{PageLayout, TextHost, TextItem};
use loom_runtime::layout::tree::Kind;
use loom_runtime::model::{SlotId, Trust, Value};
use loom_runtime::session::{Event, Input, Session};

struct Cells;

impl TextHost for Cells {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: Size { width: 8.0, height: 16.0 }, reusable: true }
    }

    fn image(&mut self, _: &str) -> Size {
        Size { width: 16.0, height: 16.0 }
    }
}

const VIEWPORT: Size = Size { width: 300.0, height: 400.0 };

fn slot(session: &Session<'_>, name: &str) -> usize {
    let document = session.document();
    document.slots.iter().position(|s| document.constants.string(s.name) == Some(name)).unwrap()
}

fn value(session: &Session<'_>, name: &str) -> Value {
    session.state()[slot(session, name)]
}

fn field(session: &Session<'_>, name: &str, key: &str) -> i64 {
    let values = session.values();
    let Value::Record(id) = value(session, name) else { panic!("no record in {name}") };
    let (keys, fields) = values.record(id).unwrap();
    let at = keys.iter().position(|&k| values.string(k).unwrap() == key).unwrap();
    values.integer(fields[at]).unwrap()
}

fn page(run: impl FnOnce(&mut Session<'_>, &mut PageLayout)) {
    show(&bytes(include_str!("fixtures/published-geometry.txt").trim()), run);
}

fn show(data: &[u8], run: impl FnOnce(&mut Session<'_>, &mut PageLayout)) {
    let mut session = layout_support::open(data, &[], Trust::App);
    let mut page = PageLayout::default();
    page.show(&mut session, &mut Cells, VIEWPORT).unwrap();
    run(&mut session, &mut page);
}

#[test]
fn a_scroll_view_hands_its_handler_the_extents_unless_its_offset_is_bound() {
    page(|session, page| {
        let scrolls: Vec<u32> = (0..session.instances().len())
            .filter_map(|i| page.element(i))
            .filter(|&e| page.layout.n(e).kind == Kind::Scroll)
            .collect();
        assert_eq!(scrolls.len(), 2);
        for y in [0, 100] {
            if y > 0 {
                for &e in &scrolls {
                    assert!(page.scroll_by(e, 100.0));
                }
                page.show(session, &mut Cells, VIEWPORT).unwrap();
            }
            for name in ["free", "bound", "fromFree"] {
                assert_eq!(field(session, name, "y"), y, "{name}");
                assert_eq!(field(session, name, "contentHeight"), 300, "{name}");
            }
            assert_eq!(value(session, "fromBound"), Value::Int(y));
            assert_eq!(value(session, "offset"), Value::Int(y));
        }
    });
}

#[test]
fn a_view_in_a_hidden_container_publishes_nothing() {
    page(|session, page| {
        assert_eq!((value(session, "box"), value(session, "changes")), (Value::Null, Value::Int(0)));
        for shown in [true, false] {
            let id = SlotId(slot(session, "shown") as u32);
            session.step(&[Event::Set(id, Input::Bool(shown))]).unwrap();
            page.show(session, &mut Cells, VIEWPORT).unwrap();
            assert_eq!(field(session, "box", "width"), 40);
            assert_eq!(value(session, "changes"), Value::Int(1));
        }
    });
}

#[test]
fn all_measured_views_are_written_before_the_first_handler_runs() {
    let data = bytes(include_str!("fixtures/measured-together.txt").trim());
    let mut live = hosted(&data, &[], Trust::App);
    let mut other = hosted(&data, &[], Trust::App);
    show(&data, |session, page| {
        let shown = |session: &Session<'_>| {
            let values = session.values();
            let text = |name| values.text(value(session, name)).unwrap();
            let widths = ["seen", "shared"].map(|name| field(session, name, "width"));
            (widths, text("order"), text("sums"))
        };
        let initial = ([30, 6], "lrabcd".into(), "[50]".into());
        assert_eq!(shown(session), initial);
        for host in [&mut live, &mut other] {
            place_host(host, &mut Cells, VIEWPORT);
            assert_eq!(shown(host.session()), initial);
        }
        for (widths, order, sums) in [([70, 7], "lrabcdabd", "[50, 110]"), ([30, 6], "lrabcdabdabd", "[50, 110, 50]")] {
            session.step(&[Event::Handler("widen", &[])]).unwrap();
            page.show(session, &mut Cells, VIEWPORT).unwrap();
            assert_eq!(shown(session), (widths, order.into(), sums.into()));
            live.with_session(|s| s.step(&[Event::Handler("widen", &[])])).unwrap();
            place_host(&mut live, &mut Cells, VIEWPORT);
            assert_eq!(shown(live.session()), shown(session));
            assert_eq!(shown(other.session()), initial);
        }
    });
}
