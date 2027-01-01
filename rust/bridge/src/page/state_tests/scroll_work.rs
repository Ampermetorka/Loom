use super::{PointerPage, ask, int, list, motion_tests, num, text};
use crate::{border::loom_ca_present, mac_display::{COLLECTED, open_with_controls, raise_in_scrolls, slide_tests::{keep_layers, layers_on_page}}, page::{PageHandle, media_slots::RECORDS, queries}};
use loom_runtime::{layout::tree::Kind, model::SlotId, session::{Event, Input}};
use std::collections::HashMap;

const ROWS: &str = r##"
state tall = 300
state mark = "a"
state gone = -1
VStack(spacing: 0) {
    Text(mark).frame(height: 40).fillWidth()
    ScrollView { List(spacing: 0) {
        for i in range(60) key i {
            ZStack(alignment: .topLeading) {
                Rect().fill("#3388cc").frame(width: 260, height: 200)
                VStack { Media("film\\(i)").frame(width: 120, height: 90) }.frame(width: 100, height: 80).cornerRadius(12).clip()
                Media("art\\(i)").frame(width: 12, height: 12).transition("fade|fade")
                if gone != i { Rect().fill("#20c040").frame(width: 50, height: 30).offset(x: 130, y: 90).transition("fade|fade") }
                Text("row \\(i)").offset(x: 20, y: 120)
            }.frame(height: i == 2 ? tall : 300).fillWidth()
        }
    } }.fillWidth().fillHeight().id("list")
}
"##;
const SIZE: [usize; 2] = [300, 640];
const FLAGS: usize = 16 | 16777216 | 1 << 25;

struct View {
    page: PointerPage,
    display: u64,
    context: usize,
    now: f64,
    cursor: i64,
}

impl View {
    fn open(source: &str, context: usize) -> Self {
        let page = PointerPage::at_size(source, 0, SIZE, 1000., FLAGS);
        motion_tests::hosted(page.0);
        let mut view = Self { page, display: open_with_controls(true).id, context, now: 1000., cursor: 0 };
        view.render();
        view
    }

    fn render(&mut self) {
        let bar = list(&[num(6.), vec![0], num(2.), num(3.), vec![0], vec![0], num(1.), num(0.3), vec![0]]);
        let surface = list(&[int(SIZE[0]), int(SIZE[1]), num(self.now), int(1), int(2), int(FLAGS), vec![0], int(0), vec![0], vec![0], list(&[]), list(&[num(8.), vec![1]]), vec![0], vec![0], bar]);
        ask(self.page.0, &[text("render"), surface, list(&[])]).unwrap();
        self.slots();
        assert_ne!(loom_ca_present(self.display, self.page.0, 2., self.context, Some(keep_layers), 0.), crate::FAILED);
    }

    fn slots(&mut self) {
        let kinds = [Input::Int(Kind::Media as i64)];
        let sent = queries::query(self.page.0, &[Input::Text("mediaSlots"), Input::List(&kinds), Input::Int(self.cursor), Input::Bool(false), Input::List(&[]), Input::Bool(false), Input::List(&[])]).unwrap();
        self.cursor = i64::from_le_bytes(sent[..8].try_into().unwrap());
    }

    fn step(&mut self, dy: f64, momentum: usize) {
        self.now += 1. / 120.;
        self.page.send_at(3, [100., 300.], &[num(0.), num(dy), int(0), int(momentum), vec![2], int(0), vec![2], num(0.), num(dy), int(1), num(self.now)], self.now);
    }

    fn wheel(&mut self, dy: f64, momentum: usize) -> [usize; 2] {
        (COLLECTED.set(0), RECORDS.set(0));
        self.step(dy, momentum);
        self.now += 0.001;
        self.render();
        [COLLECTED.get(), RECORDS.get()]
    }

    fn set(&mut self, slot: u32, value: Input<'_>) {
        {
            let page = crate::find::<PageHandle>(self.page.0).unwrap();
            let mut page = page.lock().unwrap();
            page.as_mut().unwrap().page.with_session(|s| s.step(&[Event::Set(SlotId(slot), value)])).unwrap();
        }
        self.now += 0.01;
        self.render();
    }

    fn records(&self) -> (Vec<(u64, Vec<u8>)>, HashMap<u64, Vec<f64>>) {
        let page = crate::find::<PageHandle>(self.page.0).unwrap();
        let page = page.lock().unwrap();
        let live = page.as_ref().unwrap();
        (live.media.all(), live.hosted_views.places())
    }

    fn composed(&self) -> u64 {
        crate::with_page_snapshot(self.page.0, |s| s.display.drawing().unwrap().turn()).unwrap()
    }

    fn offset(&self) -> f64 {
        crate::with_page_snapshot(self.page.0, |s| {
            let scroll = s.session.instances().iter().position(|i| i.kind == Kind::Scroll as u8).unwrap();
            s.layout.layout.offset(s.layout.element(scroll).unwrap()).y
        }).unwrap()
    }

    fn agrees(&self, when: &str) {
        let fresh = open_with_controls(true).id;
        assert_ne!(loom_ca_present(fresh, self.page.0, 2., self.context + 1, Some(keep_layers), 0.), crate::FAILED);
        let (shown, wanted) = (layers_on_page(self.display, self.context), layers_on_page(fresh, self.context + 1));
        let seen = |f: &[f64; 4]| f[1] < SIZE[1] as f64 && f[1] + f[3] > 40.;
        for (key, place) in wanted.iter().filter(|(_, place)| seen(place)) {
            let at = shown.get(key).unwrap_or_else(|| panic!("{when}: {key:?} at {place:?} is not shown"));
            assert!(at.iter().zip(place).all(|(a, b)| (a - b).abs() < 1e-6), "{when}: {key:?} stands at {at:?}, not {place:?}");
        }
        assert!(crate::free(fresh));
    }
}

fn is_same_record([a, b]: [&[u8]; 2], pages: [u64; 2]) -> bool {
    let [own, other] = pages.map(u64::to_le_bytes);
    let mut at = 0;
    while at < a.len().max(b.len()) {
        if a.get(at..at + 8) == Some(&own) && b.get(at..at + 8) == Some(&other) { at += 8; continue }
        if a.get(at) != b.get(at) { return false }
        at += 1;
    }
    true
}

impl Drop for View {
    fn drop(&mut self) { assert!(crate::free(self.display)); }
}

#[test]
fn wheel_steps_between_two_frames_compose_one_scene_also_when_the_document_hears_them() {
    for (context, heard) in [(800, "liveScroll(phase, y, id, t)"), (820, "windowInput(kind, dx, dy, phase, precise, over, momentum)")] {
        let source = format!("on {heard} {{ if phase != \"changed\" {{ emit(\"live\", phase) }} }}\n{ROWS}");
        let mut view = View::open(&source, context);
        view.wheel(-20., 1);
        for frame in 0..30 {
            let (before, offset) = (view.composed(), view.offset());
            for _ in 0..3 { view.step(-10., 4); }
            view.now += 0.001;
            view.render();
            assert_eq!(view.offset(), offset + 30.);
            assert_eq!(view.composed() - before, 1, "{heard} frame {frame}");
            view.agrees(&format!("{heard} frame {frame}"));
        }
    }
}

#[test]
fn a_scroll_draws_the_scene_only_where_it_reaches_what_is_not_drawn() {
    let mut view = View::open(ROWS, 100);
    let mut drawn = 0;
    for frame in 0..60 {
        let before = view.offset();
        let [scenes, _] = view.wheel(-20., if frame == 0 { 1 } else { 4 });
        assert_eq!(view.offset(), before + 20.);
        assert!(scenes <= 1, "frame {frame}: {scenes} scenes");
        drawn += scenes;
        view.agrees(&format!("frame {frame}"));
    }
    assert!(drawn <= 15, "{drawn} scenes in 60 frames");
}

#[test]
fn a_scroll_writes_no_records_of_hosted_views_that_only_moved() {
    let (mut view, mut twin) = (View::open(ROWS, 200), View::open(ROWS, 300));
    let (mut written, mut all) = (0, 0);
    for frame in 0..60 {
        let momentum = if frame == 0 { 1 } else { 4 };
        written += view.wheel(-20., momentum)[1];
        twin.cursor = 0;
        all += twin.wheel(-20., momentum)[1];
        let ((records, places), (known, wanted)) = (view.records(), twin.records());
        assert_eq!(places, wanted, "frame {frame}");
        let known: HashMap<u64, Vec<u8>> = known.into_iter().collect();
        assert_eq!(records.len(), known.len());
        for (id, record) in records {
            assert!(is_same_record([&record, &known[&id]], [view.page.0, twin.page.0]), "frame {frame}: the record of {id} differs");
        }
    }
    assert!(written * 4 < all, "{written} of {all} records written");
}

#[test]
fn a_page_that_changes_while_it_scrolls_is_drawn_again() {
    let mut view = View::open(ROWS, 400);
    for frame in 0..6 { view.wheel(-20., if frame == 0 { 1 } else { 4 }); }
    for step in 0..12 {
        COLLECTED.set(0);
        match step % 3 {
            0 => view.set(1, Input::Text(if step % 2 == 0 { "b" } else { "c" })),
            1 => view.set(0, Input::Int(300 + step * 10)),
            _ => { view.wheel(-15., 4); }
        }
        assert!(step % 3 == 2 || COLLECTED.get() == 1, "step {step}");
        view.agrees(&format!("step {step}"));
    }
}

#[test]
fn a_view_that_leaves_after_a_scroll_stays_where_it_stood() {
    let (mut view, mut twin) = (View::open(ROWS, 600), View::open(ROWS, 700));
    for frame in 0..4 {
        for view in [&mut view, &mut twin] { view.wheel(-20., if frame == 0 { 1 } else { 4 }); }
        for raised in [true, false] { raise_in_scrolls(twin.display, raised).unwrap(); }
        twin.render();
    }
    COLLECTED.set(0);
    for view in [&mut view, &mut twin] { view.set(2, Input::Int(1)); }
    assert_eq!(COLLECTED.get(), 2);
    let (shown, wanted) = (layers_on_page(view.display, 600), layers_on_page(twin.display, 700));
    let left: Vec<_> = wanted.iter().filter(|(key, _)| key.0 == 1 << 63).map(|(_, place)| *place).collect();
    assert!(left.contains(&[130., 350., 50., 30.]), "{left:?}");
    for (key, place) in &wanted {
        let at = shown.get(key).unwrap_or_else(|| panic!("{key:?} at {place:?} is not shown"));
        assert!(at.iter().zip(place).all(|(a, b)| (a - b).abs() < 1e-6), "{key:?} stands at {at:?}, not {place:?}");
    }
}

#[test]
fn a_scroll_to_and_past_both_ends_keeps_every_layer_in_place() {
    let source = ROWS.replace("range(60)", "range(4)");
    let mut view = View::open(&source, 500);
    for frame in 0..60 {
        view.wheel(if (15..45).contains(&frame) { 60. } else { -60. }, if frame == 0 { 1 } else { 4 });
        view.agrees(&format!("frame {frame} at {}", view.offset()));
    }
}
