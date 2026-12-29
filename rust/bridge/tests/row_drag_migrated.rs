#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust as CompileTrust, compile, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    controls::{
        Point,
        reorder::{Drag, Fate, Mode, Row},
    },
    document::decode,
    identity::InstanceId,
    layout::tree::Kind,
    model::{Frame, SlotId, Trust},
    session::{Event, Input, Session},
};

const IDS: [&str; 4] = ["a", "b", "c", "d"];

fn compile_doc() -> Vec<u8> {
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
    compile(
        r#"state rows = []
state moved = ""
VStack(spacing: 0) {
    for row in rows key row.id { Rect().frame(width: 100, height: 40).opacity(1 - row.count * 0.1) }.onMove { moved = "\(from) \(to)" }
}"#,
        &options,
    )
    .unwrap()
    .document
    .encoded()
    .unwrap()
}

fn with_rows<T>(ids: &[&str], count: i64, work: impl FnOnce(Input<'_>) -> T) -> T {
    let fields: Vec<[(&str, Input<'_>); 2]> = ids
        .iter()
        .map(|&id| [("id", Input::Text(id)), ("count", Input::Int(count))])
        .collect();
    let records: Vec<Input<'_>> = fields.iter().map(|entry| Input::Record(entry)).collect();
    work(Input::List(&records))
}

struct DragHarness<'a> {
    session: Session<'a>,
    loop_index: u32,
    loop_id: InstanceId,
}

impl<'a> DragHarness<'a> {
    fn open(bytes: &'a [u8]) -> Self {
        let session = with_rows(&IDS, 0, |rows| {
            Session::open_with_state(
                decode(bytes, DecodeProfile::Bundled).unwrap(),
                Trust::App,
                &[(SlotId(0), rows)],
            )
            .unwrap()
        });
        let loop_index = session
            .instances()
            .iter()
            .position(|item| item.kind == Kind::ForEach as u8)
            .unwrap() as u32;
        let loop_id = session.instances()[loop_index as usize].identity;
        Self { session, loop_index, loop_id }
    }

    fn update(&mut self, ids: &[&str], count: i64) {
        with_rows(ids, count, |rows| {
            self.session.step(&[Event::Set(SlotId(0), rows)]).unwrap();
        });
    }

    fn row_ids(&self) -> Vec<(InstanceId, String)> {
        let values = self.session.values();
        self.session
            .instances()
            .iter()
            .filter(|item| item.parent == Some(self.loop_index))
            .map(|item| {
                let key = item.row_key.map(|v| values.text(v).unwrap()).unwrap_or_default();
                (item.identity, key)
            })
            .collect()
    }

    fn row_position(&self, id: InstanceId) -> Option<usize> {
        self.row_ids().iter().position(|(item_id, _)| *item_id == id)
    }

    fn lift_and_move(&mut self) -> (Row, InstanceId) {
        let rows = self.row_ids();
        let row_id = rows[0].0;
        let slots: Vec<Frame> = (0..rows.len())
            .map(|i| Frame { x: 0.0, y: i as f64 * 40.0, width: 100.0, height: 40.0 })
            .collect();
        let drag = Drag::new(0, 0..=rows.len() - 1, Point::default(), slots[0], Mode::default()).unwrap();
        let mut row = Row::new(drag);
        assert!(row.lift(Some(0), self.session.display_order(self.loop_id), Point::default(), &slots));
        self.session
            .step(&[Event::Reorder { instance: self.loop_index, from: 0, to: 2 }])
            .unwrap();
        row.moved_to(2, self.session.display_order(self.loop_id));
        (row, row_id)
    }

    fn is_current(&self, row: &Row, row_id: InstanceId) -> bool {
        row.current(self.row_position(row_id), self.session.display_order(self.loop_id))
    }

    fn finish(&mut self, row: Row, row_id: InstanceId, emit: bool) {
        let current = self.is_current(&row, row_id);
        let moved = row.finish(emit, current);
        self.session.release_display_order(self.loop_id);
        if let Some((from, to)) = moved {
            self.session
                .step(&[Event::Moved { instance: self.loop_index, from: from as u32, to: to as u32 }])
                .unwrap();
        }
    }

    fn moved_text(&self) -> String {
        self.session.values().text(self.session.state()[1]).unwrap()
    }
}

#[test]
fn a_finished_drag_moves_the_row_once_and_shows_the_list_order_again() {
    let bytes = compile_doc();
    let mut harness = DragHarness::open(&bytes);
    let (mut row, row_id) = harness.lift_and_move();
    harness.update(&IDS, 1);
    assert_eq!(harness.session.display_order(harness.loop_id), Some(&[1, 2, 0, 3][..]));
    assert_eq!(row.drag.fate(false, harness.is_current(&row, row_id)), Fate::Continue);
    row.drag.land();
    harness.update(&IDS, 2);
    harness.finish(row, row_id, true);
    assert_eq!(harness.moved_text(), "0 2");
    harness.update(&IDS, 3);
    assert_eq!(harness.session.display_order(harness.loop_id), None);
}

#[test]
fn releasing_a_drag_does_not_keep_the_display_order() {
    let bytes = compile_doc();
    let mut harness = DragHarness::open(&bytes);
    let _ = harness.lift_and_move();
    assert_eq!(harness.session.display_order(harness.loop_id), Some(&[1, 2, 0, 3][..]));
    harness.session.release_display_order(harness.loop_id);
    harness.update(&IDS, 1);
    assert_eq!(harness.session.display_order(harness.loop_id), None);
}

#[test]
fn a_new_order_ends_the_drag_and_a_busy_row_reverts_it_until_it_lands() {
    let bytes = compile_doc();
    let mut harness = DragHarness::open(&bytes);
    let (mut row, row_id) = harness.lift_and_move();
    assert_eq!(row.drag.fate(true, harness.is_current(&row, row_id)), Fate::Revert);
    row.drag.land();
    assert_eq!(row.drag.fate(true, harness.is_current(&row, row_id)), Fate::Continue);
    harness.update(&["d", "c", "b", "a"], 0);
    assert_eq!(row.drag.fate(false, harness.is_current(&row, row_id)), Fate::End);
    harness.finish(row, row_id, false);
    assert_eq!(harness.moved_text(), "");
}

#[test]
fn a_new_order_between_the_drop_and_the_landing_takes_the_move_back() {
    let bytes = compile_doc();
    let cases: [(&[&str], &str); 4] = [
        (&["d", "c", "b", "a"], ""),
        (&["b", "c", "d"], ""),
        (&["x", "a", "b", "c", "d"], ""),
        (&IDS, "0 2"),
    ];
    for (ids, moved) in cases {
        let mut harness = DragHarness::open(&bytes);
        let (mut row, row_id) = harness.lift_and_move();
        row.drag.land();
        harness.update(ids, 0);
        harness.finish(row, row_id, true);
        assert_eq!(harness.moved_text(), moved, "{ids:?}");
        harness.update(ids, 1);
        assert_eq!(harness.session.display_order(harness.loop_id), None);
        let keys: Vec<String> = harness.row_ids().into_iter().map(|(_, k)| k).collect();
        assert_eq!(keys, ids);
    }
}
