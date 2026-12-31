use crate::{
    access::AccessHost,
    controls::{
        Point,
        actions::Tap,
        batch::{Input, TimedInput},
        wheel::Phase,
    },
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::Trust,
    page::{Page, Surface},
    session::{Event, Input as Argument},
};
use std::collections::BTreeMap;

struct Host(BTreeMap<&'static str, Size>);

impl AccessHost for Host {}

impl TextHost for Host {
    fn text(&mut self, item: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: self.0[item.text.trim()], reusable: true }
    }

    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

fn state(page: &Page<'_>) -> (String, Vec<f64>) {
    let shown = page.snapshot().unwrap();
    let session = shown.session;
    let log = session.values().text(session.state()[0]).unwrap().replace(' ', ",");
    let rows = session.instances().iter().enumerate().filter_map(|(i, instance)| {
        let properties = instance.properties.slice(session.properties()).unwrap();
        properties.iter().any(|p| p.key == 137).then(|| {
            let row = shown.layout.row_flight(shown.layout.element(i).unwrap());
            row.map_or(0., |row| row.offset())
        })
    });
    (log, rows.collect())
}

fn recording(text: &'static str) -> (Vec<u8>, Host, &'static str) {
    let (document, text) = text.split_once('\n').unwrap();
    let (titles, cases) = text.split_once("\ncase ").unwrap();
    let byte = |i| u8::from_str_radix(&document[i..i + 2], 16).unwrap();
    let document: Vec<u8> = (0..document.len()).step_by(2).map(byte).collect();
    let titles = titles.split(';').map(|title| {
        let mut words = title.rsplitn(3, ' ');
        let mut size = || words.next().unwrap().parse().unwrap();
        let (height, width) = (size(), size());
        (words.next().unwrap(), Size { width, height })
    });
    (document, Host(titles.collect()), cases)
}

fn rows_answer_as_recorded(hands_over: bool) {
    let (document, mut host, cases) = recording(include_str!("../../tests/fixtures/row-swipes.txt"));
    let mut wrong = Vec::new();
    for case in cases.split("\ncase ") {
        let (name, steps) = case.split_once('\n').unwrap();
        let mut surface = Surface {
            viewport: Size { width: 400., height: 420. },
            now: 1.,
            right_to_left: name.contains(" true "),
            reduces_motion: name.ends_with(" true"),
            ..Default::default()
        };
        let mut page = Page::open_bytes(&document, Trust::App, &[], &[], surface, &mut host).unwrap();
        for step in steps.lines() {
            let mut parts = step.split(" | ");
            let action: Vec<_> = parts.next().unwrap().split(' ').collect();
            let number = |i: usize| action[i].parse::<f64>().unwrap();
            surface.now += if action[0] == "wait" { number(1) } else { 0.016 };
            if action[0] == "work" {
                let work = Event::Handler("work", &[Argument::Bool(action[1] == "true")]);
                page.step(&[work], &[], surface, &mut host).unwrap();
            } else {
                page.step(&[], &[], surface, &mut host).unwrap();
            }
            if action[0] == "wheel" {
                let event = Input::Wheel {
                    point: Point { x: 200., y: number(1) * 70. + 35. },
                    dx: number(2),
                    dy: number(3),
                    phase: match action[4] {
                        "began" => Phase::Began,
                        "changed" => Phase::Changed,
                        _ => Phase::Ended,
                    },
                    momentum: Phase::None,
                    precise: true,
                    modifiers: 0,
                    inverted: true,
                };
                let input = TimedInput { time: surface.now, event };
                page.step_inputs(&[], &[input], surface, &mut host, |_, _, _| unreachable!()).unwrap();
            }
            if hands_over {
                page.restore_swiped_rows(page.swiped_rows());
            }
            let log = parts.next().unwrap();
            let places: Vec<f64> = parts.next().unwrap().split(' ').map(|x| x.parse().unwrap()).collect();
            let shown = state(&page);
            let near = |(a, b): (&f64, &f64)| (a - b).abs() < 1e-6;
            if shown.0 != log || shown.1.len() != places.len() || !shown.1.iter().zip(&places).all(near) {
                wrong.push(format!("{name}: {step}, here {shown:?}"));
                break;
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn rows_answer_swipes_as_in_the_recording_of_swift() {
    rows_answer_as_recorded(false);
}

#[test]
fn rows_given_away_and_back_after_each_step_answer_as_in_the_recording_of_swift() {
    rows_answer_as_recorded(true);
}

#[test]
fn a_page_goes_on_with_a_row_that_another_page_swiped() {
    let (document, mut host, _) = recording(include_str!("../../tests/fixtures/row-swipes.txt"));
    let mut surface = Surface { viewport: Size { width: 400., height: 420. }, now: 1., ..Default::default() };
    let open = |host: &mut Host| Page::open_bytes(&document, Trust::App, &[], &[], surface, host).unwrap();
    let mut pages = [open(&mut host), open(&mut host)];
    let mut shown = Vec::new();
    for turn in 0..60 {
        surface.now += 0.016;
        if turn == 8 {
            let rows = pages[0].swiped_rows();
            assert_eq!(rows.len(), 1);
            pages[1].restore_swiped_rows(rows);
        }
        for page in &mut pages {
            page.step(&[], &[], surface, &mut host).unwrap();
        }
        if turn < 8 {
            let phase = if turn == 0 { Phase::Began } else if turn == 7 { Phase::Ended } else { Phase::Changed };
            let dx = if turn == 7 { 0. } else { -14. };
            let event = Input::Wheel { point: Point { x: 200., y: 35. }, dx, dy: 0., phase, momentum: Phase::None, precise: true, modifiers: 0, inverted: true };
            let input = TimedInput { time: surface.now, event };
            pages[0].step_inputs(&[], &[input], surface, &mut host, |_, _, _| unreachable!()).unwrap();
        } else {
            let [from, to] = pages.each_ref().map(|page| state(page).1);
            assert_eq!(from, to, "{turn}");
            shown.push(to[0]);
        }
    }
    assert!(shown.first() != shown.last() && shown.last().is_some_and(|x| *x < -50.), "{shown:?}");
}

#[test]
fn a_replaced_page_keeps_a_row_while_it_moves() {
    let (document, mut host, _) = recording(include_str!("../../tests/fixtures/row-swipes.txt"));
    let mut surface = Surface { viewport: Size { width: 400., height: 420. }, now: 1., ..Default::default() };
    let open = |host: &mut Host| Page::open_bytes(&document, Trust::App, &[], &[], surface, host).unwrap();
    let mut pages = [open(&mut host), open(&mut host)];
    for turn in 0..24 {
        surface.now += 0.016;
        if turn < 8 {
            let phase = if turn == 0 { Phase::Began } else if turn == 7 { Phase::Ended } else { Phase::Changed };
            let dx = if turn == 7 { 0. } else { -14. };
            pages[0].step_inputs(&[], &[TimedInput { time: surface.now, event: Input::Wheel {
                point: Point { x: 200., y: 35. }, dx, dy: 0., phase, momentum: Phase::None, precise: true, modifiers: 0, inverted: true,
            } }], surface, &mut host, |_, _, _| unreachable!()).unwrap();
        }
        pages[0].step(&[], &[], surface, &mut host).unwrap();
        let replaced = turn == 2;
        if replaced {
            pages[1].restore_swiped_rows(pages[0].swiped_rows());
            pages[1].step(&[], &[], surface, &mut host).unwrap();
            let moved = state(&pages[1]).1;
            assert_eq!(moved.len(), 5, "{moved:?}");
            assert!(moved[0] < -1., "{moved:?}");
            continue;
        }
        pages[1].step(&[], &[], surface, &mut host).unwrap();
    }
}

#[test]
fn a_swiped_row_wears_the_icons_of_its_host() {
    use crate::controls::reveal::RowIcon;
    let (document, mut host, _) = recording(include_str!("../../tests/fixtures/row-swipes.txt"));
    let mut surface = Surface { viewport: Size { width: 400., height: 420. }, now: 1., ..Default::default() };
    let mut page = Page::open_bytes(&document, Trust::App, &[], &[], surface, &mut host).unwrap();
    for dx in [-60., -60.] {
        surface.now += 0.016;
        let event = Input::Wheel { point: Point { x: 200., y: 35. }, dx, dy: 0., phase: Phase::Changed, momentum: Phase::None, precise: true, modifiers: 0, inverted: true };
        page.step_inputs(&[], &[TimedInput { time: surface.now, event }], surface, &mut host, |_, _, _| unreachable!()).unwrap();
    }
    let mut rows = page.swiped_rows();
    let size = loom_motion::Size { width: 24., height: 20. };
    rows[0].icons = vec![Some(RowIcon { name: "swipe:7:own".into(), size, offset: 1., flipped: true })];
    page.restore_swiped_rows(rows);
    page.step(&[], &[], surface, &mut host).unwrap();
    let flight = &page.snapshot().unwrap().layout.row_flights[0];
    assert_eq!(flight.row.run.motion.parameters().button_width, flight.layout.metrics.shape.width);
    let scene = page.snapshot().unwrap().display.drawing().unwrap();
    let icons: Vec<_> = scene.row_labels.iter().filter(|label| label.size.is_none()).collect();
    assert_eq!(icons.len(), 1, "{icons:?}");
    assert!(&*icons[0].text == "swipe:7:own" && icons[0].flipped);
}

#[test]
fn changed_row_icons_are_requested_once() {
    use crate::controls::reveal::RowIcon;
    let (document, mut host, _) = recording(include_str!("../../tests/fixtures/row-swipes.txt"));
    let mut surface = Surface { viewport: Size { width: 400., height: 420. }, now: 1., ..Default::default() };
    let mut page = Page::open_bytes(&document, Trust::App, &[], &[], surface, &mut host).unwrap();
    let wheel = |dx, phase, time| TimedInput {
        time,
        event: Input::Wheel {
            point: Point { x: 200., y: 105. }, dx, dy: 0., phase, momentum: Phase::None, precise: true, modifiers: 0, inverted: true,
        },
    };
    page.step_inputs(&[], &[wheel(-60., Phase::Began, surface.now)], surface, &mut host, |_, _, _| unreachable!()).unwrap();
    surface.now += 0.016;
    page.step_inputs(&[], &[wheel(-60., Phase::Changed, surface.now)], surface, &mut host, |_, _, _| unreachable!()).unwrap();
    page.give_row_icons(vec![None], &mut host).unwrap();
    assert!(page.buttons_without_icons().is_empty());
    page.with_session(|s| s.step(&[Event::Set(crate::model::SlotId(1), Argument::Bool(true))])).unwrap();
    surface.now += 0.016;
    page.step(&[], &[], surface, &mut host).unwrap();
    assert!(!page.buttons_without_icons().is_empty());
    let icons = page.buttons_without_icons().into_iter().map(|_| None::<RowIcon>).collect();
    page.give_row_icons(icons, &mut host).unwrap();
    assert!(page.buttons_without_icons().is_empty());
    surface.now += 0.016;
    page.step(&[], &[], surface, &mut host).unwrap();
    assert!(page.buttons_without_icons().is_empty());
}

#[test]
fn the_first_drag_can_commit_when_the_host_supplies_its_icon() {
    use crate::controls::reveal::RowIcon;
    let (document, mut host, _) = recording(include_str!("../../tests/fixtures/row-swipes.txt"));
    for size in host.0.values_mut() {
        size.width = 90.;
    }
    let mut surface = Surface { viewport: Size { width: 400., height: 420. }, now: 1., ..Default::default() };
    for restores in [true, false] {
        let mut page = Page::open_bytes(&document, Trust::App, &[], &[], surface, &mut host).unwrap();
        let wheel = |dx, phase, time| TimedInput {
            time,
            event: Input::Wheel {
                point: Point { x: 70., y: 35. }, dx, dy: 0., phase, momentum: Phase::None, precise: true, modifiers: 0, inverted: true,
            },
        };
        page.step_inputs(&[], &[wheel(230., Phase::Began, surface.now)], surface, &mut host, |_, _, _| unreachable!()).unwrap();
        let mut rows = page.swiped_rows();
        assert!(rows[0].motion.parameters().confirmation_distance() > 230.);
        let size = loom_motion::Size { width: 24., height: 20. };
        let icons: Vec<_> = ["read", "pin"].map(|name| Some(RowIcon { name: name.into(), size, offset: 0., flipped: false })).into();
        if restores {
            rows[0].icons = icons;
            page.restore_swiped_rows(rows);
        } else {
            page.give_row_icons(icons, &mut host).unwrap();
        }
        page.step(&[], &[], surface, &mut host).unwrap();
        assert!(page.swiped_rows()[0].motion.parameters().confirmation_distance() < 230.);
        surface.now += 0.016;
        page.step_inputs(&[], &[wheel(0., Phase::Ended, surface.now)], surface, &mut host, |_, _, _| unreachable!()).unwrap();
        assert_eq!(state(&page).0, "a0,");
    }
}

#[test]
fn a_host_change_above_a_swipe_keeps_the_lift_on_its_row() {
    let (document, mut host, _) = recording(include_str!("../../tests/fixtures/row-swipes.txt"));
    let mut surface = Surface { viewport: Size { width: 400., height: 420. }, now: 1., ..Default::default() };
    let mut page = Page::open_bytes(&document, Trust::App, &[], &[], surface, &mut host).unwrap();
    let wheel = |dx, phase, time| TimedInput {
        time,
        event: Input::Wheel {
            point: Point { x: 150., y: 175. }, dx, dy: 0., phase, momentum: Phase::None, precise: true, modifiers: 0, inverted: true,
        },
    };
    page.step_inputs(&[], &[wheel(80., Phase::Began, surface.now)], surface, &mut host, |_, _, _| unreachable!()).unwrap();
    assert!(page.held_swipe().is_some());
    let id = page.swiped_rows()[0].identity;
    let held = page.session().instances().iter().position(|row| row.identity == id).unwrap();
    page.with_session(|s| s.step(&[Event::Set(crate::model::SlotId(2), Argument::Bool(true))])).unwrap();
    surface.now += 0.016;
    page.step(&[], &[], surface, &mut host).unwrap();
    let at = page.session().instances().iter().position(|row| row.identity == id).unwrap();
    assert_ne!(at, held);
    page.step_inputs(&[], &[wheel(0., Phase::Ended, surface.now)], surface, &mut host, |_, _, _| unreachable!()).unwrap();
    assert!(!page.swiped_rows()[0].tracking);
}

#[test]
fn a_wheel_closes_rows_as_in_the_recording_of_swift() {
    let (document, mut host, cases) = recording(include_str!("../../tests/fixtures/row-wheels.txt"));
    let mut wrong = Vec::new();
    for case in cases.split("\ncase ") {
        let (name, steps) = case.split_once('\n').unwrap();
        let mut surface = Surface { viewport: Size { width: 400., height: 120. }, ..Default::default() };
        let mut page = Page::open_bytes(&document, Trust::App, &[], &[], surface, &mut host).unwrap();
        let (mut events, mut phase, mut point) = (Vec::new(), Phase::Began, Point::default());
        for step in steps.lines() {
            let [action, log, place] = step.split(" | ").collect::<Vec<_>>()[..] else { panic!("{step}") };
            let mut words = action.split(' ');
            let kind = words.next().unwrap();
            let numbers: Vec<f64> = words.map(|word| word.parse().unwrap()).collect();
            if let [x, y, ..] = numbers[..] {
                point = Point { x, y };
            }
            surface.now += if kind == "wait" { numbers[0] } else { 0.016 };
            let mut send = |event| events.push(TimedInput { time: surface.now, event });
            let mut roll = |dx, dy, phase, precise| {
                let momentum = Phase::None;
                send(Input::Wheel { point, dx, dy, phase, momentum, precise, modifiers: 0, inverted: true });
            };
            match kind {
                "wheel" => roll(numbers[2], numbers[3], std::mem::replace(&mut phase, Phase::Changed), true),
                "lift" => {
                    phase = Phase::Began;
                    roll(0., 0., Phase::Ended, true);
                }
                "notch" => roll(numbers[2] / 40., numbers[3] / 40., Phase::None, false),
                "click" => {
                    send(Input::ClickPress { point, clicks: 1 });
                    send(Input::Release { point, window_local: None, cancelled: false });
                }
                _ => (),
            }
            if place == "-" {
                continue;
            }
            page.step_inputs(&[], &events, surface, &mut host, |_, _, _| Tap::default()).unwrap();
            page.step(&[], &[], surface, &mut host).unwrap();
            events.clear();
            let (shown, places) = state(&page);
            if shown != log || places[0] != place.parse::<f64>().unwrap() {
                wrong.push(format!("{name}: {step}, here {shown} {places:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn escape_closes_open_row_swipe_and_second_escape_falls_through() {
    use crate::controls::batch::Change;
    let (document, mut host, _) = recording(include_str!("../../tests/fixtures/row-swipes.txt"));
    for reduces_motion in [false, true] {
        let mut surface = Surface {
            viewport: Size { width: 400., height: 420. },
            now: 1.,
            reduces_motion,
            ..Default::default()
        };
        let mut page = Page::open_bytes(&document, Trust::App, &[], &[], surface, &mut host).unwrap();
        for turn in 0..8 {
            surface.now += 0.016;
            page.step(&[], &[], surface, &mut host).unwrap();
            let phase = if turn == 0 {
                Phase::Began
            } else if turn == 7 {
                Phase::Ended
            } else {
                Phase::Changed
            };
            let dx = if turn == 7 { 0. } else { -16. };
            let event = Input::Wheel {
                point: Point { x: 200., y: 35. },
                dx,
                dy: 0.,
                phase,
                momentum: Phase::None,
                precise: true,
                modifiers: 0,
                inverted: true,
            };
            page.step_inputs(&[], &[TimedInput { time: surface.now, event }], surface, &mut host, |_, _, _| Tap::default()).unwrap();
        }
        for _ in 0..40 {
            surface.now += 0.016;
            page.step(&[], &[], surface, &mut host).unwrap();
        }
        let open_offset = state(&page).1[0];
        assert!(open_offset < -50., "{reduces_motion}: {open_offset}");

        surface.now += 0.016;
        let escape = TimedInput { time: surface.now, event: Input::Key("escape") };
        let (_, changes) = page
            .step_inputs(&[], &[escape], surface, &mut host, |_, _, _| Tap::default())
            .unwrap();
        assert_eq!(changes, &[Change::Consumed], "{reduces_motion}");

        if reduces_motion {
            assert_eq!(state(&page).1[0], 0.);
            assert!(!page.snapshot().unwrap().layout.has_swiped_rows());
        } else {
            let mut offsets = Vec::new();
            for _ in 0..150 {
                surface.now += 0.016;
                page.step(&[], &[], surface, &mut host).unwrap();
                offsets.push(state(&page).1[0]);
            }
            assert!(offsets[0] < 0. && offsets[0] > open_offset, "{offsets:?}");
            assert_eq!(*offsets.last().unwrap(), 0.);
            assert!(!page.snapshot().unwrap().layout.has_swiped_rows());
        }

        surface.now += 0.016;
        let escape = TimedInput { time: surface.now, event: Input::Key("escape") };
        let (_, changes) = page
            .step_inputs(&[], &[escape], surface, &mut host, |_, _, _| Tap::default())
            .unwrap();
        assert!(changes.is_empty(), "{reduces_motion}: {changes:?}");
    }
}

#[test]
fn escape_mid_gesture_row_swipe_lifts_cancelled_and_closes() {
    use crate::controls::batch::Change;
    let (document, mut host, _) = recording(include_str!("../../tests/fixtures/row-swipes.txt"));
    let mut surface = Surface {
        viewport: Size { width: 400., height: 420. },
        now: 1.,
        reduces_motion: true,
        ..Default::default()
    };
    let mut page = Page::open_bytes(&document, Trust::App, &[], &[], surface, &mut host).unwrap();
    for (turn, dx) in [(-60., Phase::Began), (-60., Phase::Changed)].into_iter().enumerate() {
        surface.now += 0.016;
        page.step(&[], &[], surface, &mut host).unwrap();
        let event = Input::Wheel {
            point: Point { x: 200., y: 35. },
            dx: dx.0,
            dy: 0.,
            phase: if turn == 0 { Phase::Began } else { dx.1 },
            momentum: Phase::None,
            precise: true,
            modifiers: 0,
            inverted: true,
        };
        page.step_inputs(&[], &[TimedInput { time: surface.now, event }], surface, &mut host, |_, _, _| Tap::default()).unwrap();
    }
    assert!(state(&page).1[0] < -50.);

    surface.now += 0.016;
    let escape = TimedInput { time: surface.now, event: Input::Key("escape") };
    let (_, changes) = page
        .step_inputs(&[], &[escape], surface, &mut host, |_, _, _| Tap::default())
        .unwrap();
    assert_eq!(changes, &[Change::Consumed]);
    assert_eq!(state(&page).0, "");
    assert_eq!(state(&page).1[0], 0.);
}

#[test]
fn escape_with_ime_marked_text_keeps_open_row_swipe_until_preedit_ends() {
    use crate::{
        binary::DecodeProfile,
        controls::{
            characters::AsciiCharacters,
            input_keys::System,
            typing::{Rows, Typed},
        },
        document::decode,
        layout::tree::Kind,
        model::{Node, NodeId, Property, PropertyValue, TableRange, Value},
        session::Session,
    };

    let (bytes, mut host, _) = recording(include_str!("../../tests/fixtures/row-swipes.txt"));
    let mut doc = decode(&bytes, DecodeProfile::Bundled).unwrap();
    let old_root = doc.root;
    let prop_start = doc.tree.properties.len() as u32;
    doc.tree.properties.push(Property {
        key: 2,
        value: PropertyValue::Constant(Value::Double(200.)),
    });
    doc.tree.properties.push(Property {
        key: 3,
        value: PropertyValue::Constant(Value::Double(30.)),
    });
    let field_node = NodeId(doc.tree.nodes.len() as u32);
    doc.tree.nodes.push(Node {
        kind: Kind::TextField as u8,
        locals: 0,
        properties: TableRange { start: prop_start, count: 2 },
        children: TableRange { start: 0, count: 0 },
    });
    let child_start = doc.tree.children.len() as u32;
    doc.tree.children.push(field_node);
    doc.tree.children.push(old_root);
    let new_root = NodeId(doc.tree.nodes.len() as u32);
    doc.tree.nodes.push(Node {
        kind: Kind::VStack as u8,
        locals: 0,
        properties: TableRange { start: 0, count: 0 },
        children: TableRange { start: child_start, count: 2 },
    });
    doc.root = new_root;

    let mut surface = Surface {
        viewport: Size { width: 400., height: 460. },
        now: 1.,
        reduces_motion: true,
        ..Default::default()
    };
    let session = Session::open(doc, Trust::App).unwrap();
    let mut page = Page::open(session, surface, &mut host).unwrap();
    let row_instance = {
        let shown = page.snapshot().unwrap();
        shown
            .session
            .instances()
            .iter()
            .position(|instance| {
                instance
                    .properties
                    .slice(shown.session.properties())
                    .unwrap()
                    .iter()
                    .any(|p| p.key == 137)
            })
            .unwrap() as u32
    };
    let row_frame = page.control_frame(row_instance).unwrap();
    let swipe_point = Point {
        x: row_frame.x + row_frame.width * 0.5,
        y: row_frame.y + row_frame.height * 0.5,
    };

    for turn in 0..8 {
        surface.now += 0.016;
        page.step(&[], &[], surface, &mut host).unwrap();
        let phase = if turn == 0 {
            Phase::Began
        } else if turn == 7 {
            Phase::Ended
        } else {
            Phase::Changed
        };
        let dx = if turn == 7 { 0. } else { -16. };
        let event = Input::Wheel {
            point: swipe_point,
            dx,
            dy: 0.,
            phase,
            momentum: Phase::None,
            precise: true,
            modifiers: 0,
            inverted: true,
        };
        page.step_inputs(&[], &[TimedInput { time: surface.now, event }], surface, &mut host, |_, _, _| Tap::default()).unwrap();
    }
    assert!(page.snapshot().unwrap().layout.has_swiped_rows());

    let rows = Rows::default();
    page.type_into(Typed::Focus(Some(0), None), &AsciiCharacters, &rows, System::Mac, surface, &mut host).unwrap();
    let field_id = page.focused_identity().unwrap();
    page.type_into(Typed::Marked { text: "ni", start: 2, end: 2 }, &AsciiCharacters, &rows, System::Mac, surface, &mut host).unwrap();
    assert!(page.field_edit().is_some_and(|edit| edit.marked().is_some()));

    surface.now += 0.016;
    let (_, changes) = page
        .step_inputs(
            &[],
            &[TimedInput { time: surface.now, event: Input::Key("escape") }],
            surface,
            &mut host,
            |_, _, _| Tap::default(),
        )
        .unwrap();
    assert!(changes.is_empty(), "{changes:?}");
    assert!(page.snapshot().unwrap().layout.has_swiped_rows());
    assert_eq!(page.focused_identity(), Some(field_id));

    let typed_escape = Typed::Key { code: 53, letter: None, flags: 0 };
    let out = page.type_into(typed_escape, &AsciiCharacters, &rows, System::Mac, surface, &mut host).unwrap();
    assert!(out.handled && !out.left);
    assert!(page.field_edit().is_some_and(|edit| edit.marked().is_none()));
    assert!(page.snapshot().unwrap().layout.has_swiped_rows());
    assert_eq!(page.focused_identity(), Some(field_id));

    surface.now += 0.016;
    let out = page.type_into(typed_escape, &AsciiCharacters, &rows, System::Mac, surface, &mut host).unwrap();
    assert!(out.handled && !out.left);
    assert!(!page.snapshot().unwrap().layout.has_swiped_rows());
    assert_eq!(page.focused_identity(), Some(field_id));

    surface.now += 0.016;
    let out = page.type_into(typed_escape, &AsciiCharacters, &rows, System::Mac, surface, &mut host).unwrap();
    assert!(out.left);
    assert_eq!(page.focused_identity(), None);
}

