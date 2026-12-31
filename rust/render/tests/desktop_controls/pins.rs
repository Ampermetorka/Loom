use crate::{
    desktop_input::{Host, Screen},
    pointer::surface,
};
use loom_motion::TimingCurve;
use loom_runtime::{
    model::Value,
    page::{
        Scroll,
        row_pins::{Follow, RowPins, Transition},
    },
    session::Input,
};

const FOLLOW_LIST: Follow = Follow {
    source: 1,
    holding: false,
    release: None,
    native: false,
    native_offset: None,
    suppress_hop: false,
    keep_departing: false,
    path: Vec::new(),
    flight_end: None,
};

const ROWS: &str = include_str!("../../../../Tests/Fixtures/row-pin-source-list.loom");
const LEVELS: &str = r#"
    ZStack(alignment: .topLeading) {
        for topic in [0, 3, 14, 26] key topic {
            Rect().frame(height: 24).fillWidth().rowPin(id: "t\(topic)", from: topic, until: topic == 0 ? 3 : topic == 3 ? 14 : topic == 14 ? 26 : nil, line: 8, level: 1).id("t\(topic)")
        }
        for day in range(4) key day { Rect().frame(height: 20).fillWidth().rowPin(id: "d\(day)", from: day * 10, until: day < 3 ? day * 10 + 10 : nil, line: 8).id("d\(day)") }
    }.fillWidth().fillHeight()
"#;

#[test]
fn the_document_builds_pins_only_for_rows_near_the_viewport() {
    let surface = surface(200., 300.);
    let source = ROWS.replace("__rows__", "40");
    let mut list = Screen::open(&source, surface);
    let mut overlay = Screen::open(include_str!("../../../../Tests/Fixtures/row-pin-window.loom"), surface);
    let mut pins = RowPins::default();
    let mut follow = FOLLOW_LIST;
    let mut draw = |list: &mut Screen, overlay: &mut Screen| {
        let surface = list.surface;
        let notices = pins.read(&overlay.page, Some(&mut list.page), &mut follow, surface).unwrap();
        pins.render(&mut overlay.page, &follow, surface, &mut Host, notices, |_| vec![]).unwrap();
    };
    draw(&mut list, &mut overlay);
    assert!(overlay.page.named_instance("p0").is_some());
    let rows: Vec<_> = (0..400).map(Input::Int).collect();
    list.surface.now += 0.001;
    list.set("rows", Input::List(&rows));
    draw(&mut list, &mut overlay);
    let instance = list.page.scroll_instance(None).unwrap();
    let jump = Scroll { instance, distance: 10_000. };
    list.surface.now += 0.001;
    list.page.step(&[], &[jump], list.surface, &mut Host).unwrap();
    draw(&mut list, &mut overlay);
    for (name, y) in [("p50", 170.), ("p51", 270.)] {
        assert_eq!(overlay.place(name).y, y);
    }
    for name in ["p0", "p99"] {
        assert!(overlay.page.named_instance(name).is_none());
    }
}

#[test]
fn headers_and_photos_keep_their_places_across_list_layouts() {
    let source = ROWS.replace("__rows__", "40");
    let fits = r#"
        state rows = range(40)
        ViewThatFits {
            HStack(spacing: 0) { Rect().frame(width: 500, height: 10); ScrollView { Rect().frame(height: 900) } }
            ScrollView { List(spacing: 0) { for row in rows key row { Rect().frame(height: 50).fillWidth() }.rowHeight(50) } }.fillWidth().fillHeight()
        }
    "#;
    let nested = r#"
        state rows = range(40)
        VStack(spacing: 0) {
            Rect().frame(height: 33).fillWidth()
            ScrollView { VStack(spacing: 0) {
                Rect().frame(height: 77).fillWidth()
                List(spacing: 5) { for row in rows key row { Rect().frame(height: 40 + row % 3 * 13.3).fillWidth() }.rowHeight(40 + row % 3 * 13.3) }.padding(top: 9)
            } }.fillWidth().fillHeight()
        }.fillWidth().fillHeight()
    "#;
    let days = include_str!("../../../../Tests/Fixtures/row-pin-held-headers.loom");
    let photos = r#"
        ZStack(alignment: .topLeading) { VStack(spacing: 0) { Rect().frame(height: 9).fillWidth(); ZStack(alignment: .topLeading) {
            for run in range(4) key run { Circle().frame(width: 36, height: 36).rowPin(id: "p\(run)", from: run * 5, to: run * 5 + 3, line: 10, edge: .bottom, top: 3, bottom: 7).id("p\(run)") }
        }.padding(left: 6, top: 11) } }.fillWidth().fillHeight()
    "#;
    let dates = &["d0", "d1", "d2", "d3"][..];
    let topics = &["t0", "t3", "t14", "t26", "d0", "d1", "d2", "d3"][..];
    let pictures = &["p0", "p1", "p2", "p3"][..];
    for (rows, content, ids, scale, rtl, checks) in [
        (
            source.as_str(),
            days,
            dates,
            1.,
            false,
            &[
                (0., &[8., 500., 1000., 1500.][..]),
                (481., &[-1., 19., 519., 1019.][..]),
                (518., &[-38., 8., 482., 982.][..]),
                (999., &[-519., -19., 8., 501.][..]),
                (1699.5, &[-1220., -720., -220., 8.][..]),
                (640.3, &[-160., 8., 360., 860.][..]),
            ][..],
        ),
        (fits, days, dates, 1., false, &[(481., &[-1., 19., 519., 1019.][..])][..]),
        (
            source.as_str(),
            LEVELS,
            topics,
            1.,
            false,
            &[
                (0., &[28., 150., 700., 1300., 8., 500., 1000., 1500.][..]),
                (444., &[-318., 28., 256., 856., 8., 56., 556., 1056.][..]),
                (481., &[-355., 39., 219., 819., -1., 19., 519., 1019.][..]),
                (1699.5, &[-1574., -1024., -424., 28., -1220., -720., -220., 8.][..]),
            ][..],
        ),
        (
            source.as_str(),
            photos,
            pictures,
            1.,
            false,
            &[
                (0., &[157., 254., 503., 753.][..]),
                (444., &[-287., -37., 213., 309.][..]),
                (518., &[-361., -111., 139., 254.][..]),
                (640.3, &[-483., -233., 17., 254.][..]),
            ][..],
        ),
        (
            nested,
            LEVELS,
            topics,
            1.,
            false,
            &[
                (37., &[102., 257., 885., 1584., 82., 652., 1235., 1831.][..]),
                (640.3, &[-370., 68., 282., 981., 28., 49., 632., 1228.][..]),
                (999., &[-729., -101., 61., 622., -330., 41., 273., 869.][..]),
            ][..],
        ),
        (
            nested,
            photos,
            pictures,
            2.,
            false,
            &[
                (37., &[254., 363., 654.5, 959.5][..]),
                (444., &[-153., 151.5, 254., 552.5][..]),
                (640.3, &[-349.5, -44.5, 233.5, 356.][..]),
            ][..],
        ),
        (
            nested,
            photos,
            pictures,
            1.,
            true,
            &[
                (37., &[254., 363., 655., 959.][..]),
                (444., &[-153., 152., 254., 552.][..]),
                (640.3, &[-349., -45., 234., 356.][..]),
            ][..],
        ),
    ] {
        let mut surface = surface(200., 300.);
        surface.grid.backing = scale;
        surface.right_to_left = rtl;
        let mut list = Screen::open(rows, surface);
        let mut overlay = Screen::open(content, surface);
        let mut pins = RowPins::default();
        let mut follow = FOLLOW_LIST;
        let instance = list.page.scroll_instance(None).unwrap();
        let mut previous = 0.;
        for &(offset, tops) in checks {
            surface.now += 0.01;
            list.page.step(&[], &[Scroll { instance, distance: offset - previous }], surface, &mut Host).unwrap();
            previous = offset;
            let notices = pins.read(&overlay.page, Some(&mut list.page), &mut follow, surface).unwrap();
            pins.render(&mut overlay.page, &follow, surface, &mut Host, notices, |_| vec![]).unwrap();
            assert_eq!(ids.len(), tops.len());
            for (&id, &expected) in ids.iter().zip(tops) {
                let index = overlay.page.named_instance(id).unwrap();
                let top =
                    overlay.place(id).y - pins.residual(overlay.page.session().instances()[index as usize].identity);
                assert!(
                    (top - expected).abs() < 0.006,
                    "{id} at {offset} scale {scale} RTL {rtl}: {top} expected {expected}"
                );
            }
        }
    }
}

#[test]
fn pins_follow_rows_that_arrive_and_leave_while_a_header_floats() {
    let surface = surface(200., 300.);
    let source = ROWS.replace("__rows__", "40");
    let mut list = Screen::open(&source, surface);
    let mut overlay = Screen::open(
        r#"
        state log = []
        on rowPinRows(first, last) { log = log + ["rows \(first) \(last)"] }
        on rowPinHeld(id, held, away) { log = log + ["\(id) \(held) \(away)"] }
        on rowPinScroll(moving) { log = log + ["scroll \(moving)"] }
        state split = false
        ZStack(alignment: .topLeading) {
            Rect().frame(height: 20).fillWidth().rowPin(id: "date", from: 4, to: 15, line: 8).id("date")
            Rect().frame(height: 20).fillWidth().rowPin(id: "next", from: 16, until: nil, line: 8).id("next")
            Rect().frame(width: 30, height: 30).rowPin(id: "whole", from: split ? 9 : 6, to: 10, line: 10, edge: .bottom).id("whole")
            if split { Rect().frame(width: 30, height: 30).rowPin(id: "part", from: 6, to: 7, line: 10, edge: .bottom).id("part") }
            if split { Rect().frame(width: 30, height: 30).rowPin(id: "late", from: 100, line: 10, edge: .bottom).id("late") }
        }.fillWidth().fillHeight()
    "#,
        surface,
    );
    let mut pins = RowPins::default();
    let mut follow = FOLLOW_LIST;
    let mut draw = |list: &mut Screen, overlay: &mut Screen| {
        let surface = list.surface;
        let notices = pins.read(&overlay.page, Some(&mut list.page), &mut follow, surface).unwrap();
        pins.render(&mut overlay.page, &follow, surface, &mut Host, notices, |_| vec![]).unwrap();
    };
    let log = |overlay: &mut Screen| {
        let values = overlay.page.session().values();
        let Value::List(id) = overlay.value("log") else { panic!("row pin log must be a list") };
        let entries = values.list(id).unwrap().iter().map(|&v| values.text(v).unwrap()).collect::<Vec<_>>();
        overlay.set("log", Input::List(&[]));
        entries
    };
    let positions = |overlay: &mut Screen| ["date", "next", "whole"].map(|id| overlay.place(id).y);
    draw(&mut list, &mut overlay);
    assert_eq!(log(&mut overlay), ["rows 0 11"]);
    let instance = list.page.scroll_instance(None).unwrap();
    let scroll = list.page.session().instances()[instance as usize].identity;
    list.surface.now += 0.001;
    list.page.step(&[], &[Scroll { instance, distance: 330. }], list.surface, &mut Host).unwrap();
    draw(&mut list, &mut overlay);
    assert_eq!(positions(&mut overlay), [8., 470., 190.]);
    assert_eq!(log(&mut overlay), ["rows 0 18", "date true true", "whole true true", "scroll true"]);
    for (range, omit, offset, tops, expected) in [
        (-3..40, None, 480., [8., 470., 190.], &["rows 3 21"][..]),
        (-3..40, Some(4), 430., [8., 470., 190.], &["rows 2 20", "date false false"][..]),
        (-3..12, None, 450., [8., 470., 220.], &["rows 3 14"][..]),
        (-3..48, None, 450., [8., 500., 220.], &["rows 3 20", "date true true"][..]),
        (-5..46, None, 550., [8., 500., 220.], &[][..]),
    ] {
        let rows: Vec<_> = range.filter(|v| Some(*v) != omit).map(Input::Int).collect();
        list.surface.now += 0.001;
        list.set("rows", Input::List(&rows));
        draw(&mut list, &mut overlay);
        assert_eq!(list.page.scroll_offsets(scroll).unwrap().0.y, offset);
        assert_eq!(positions(&mut overlay), tops);
        assert_eq!(log(&mut overlay), expected);
    }
    list.surface.now += 0.001;
    overlay.surface.now = list.surface.now;
    overlay.set("split", Input::Bool(true));
    draw(&mut list, &mut overlay);
    assert_eq!([overlay.place("whole").y, overlay.place("part").y], [220., 70.]);
    assert!(overlay.place("late").y < -1000.);
    list.surface.now += 0.001;
    list.set("rows", Input::List(&[]));
    draw(&mut list, &mut overlay);
    let changes = log(&mut overlay);
    let gone: Vec<_> = changes.iter().map(String::as_str).filter(|s| s.ends_with("false false")).collect();
    assert_eq!(gone, ["date false false", "part false false", "whole false false"]);
}

#[test]
fn a_held_pin_moves_from_its_old_leader_to_the_new_one() {
    let mut surface = surface(200., 300.);
    let source = ROWS.replace("__rows__", "40");
    let mut list = Screen::open(&source, surface);
    let mut overlay = Screen::open(LEVELS, surface);
    let mut pins = RowPins::default();
    let mut follow = FOLLOW_LIST;
    let instance = list.page.scroll_instance(None).unwrap();
    let mut previous = 0.;
    for (from, to, tops, paths) in [
        (440., 460., [60., 8., 40.], [[-32., -19.90, -10.09, -2.99, 0.], [0.; 5], [20., 12.44, 6.31, 1.87, 0.]]),
        (
            470.,
            520.,
            [28., -40., 8.],
            [[22., 13.68, 6.94, 2.06, 0.], [48., 31.09, 15.77, 4.67, 0.], [22., 3.09, 0., 0., 0.]],
        ),
    ] {
        for (offset, holding, elapsed) in [(from, false, 0.001), (from, false, 1.), (to, true, 0.001)] {
            surface.now += elapsed;
            list.page.step(&[], &[Scroll { instance, distance: offset - previous }], surface, &mut Host).unwrap();
            previous = offset;
            follow.holding = holding;
            let notices = pins.read(&overlay.page, Some(&mut list.page), &mut follow, surface).unwrap();
            pins.render(&mut overlay.page, &follow, surface, &mut Host, notices, |_| vec![]).unwrap();
        }
        let start = surface.now + 0.001;
        follow.holding = false;
        follow.release = Some(Transition { start, duration: 0.2, timing: TimingCurve::new([0., 0., 0.58, 1.]) });
        for (frame, elapsed) in [0., 0.05, 0.1, 0.15, 0.2].into_iter().enumerate() {
            surface.now = start + elapsed;
            let notices = pins.read(&overlay.page, Some(&mut list.page), &mut follow, surface).unwrap();
            pins.render(&mut overlay.page, &follow, surface, &mut Host, notices, |_| vec![]).unwrap();
            follow.release = None;
            for (i, id) in ["t3", "d0", "d1"].into_iter().enumerate() {
                let index = overlay.page.named_instance(id).unwrap();
                let movement = pins.residual(overlay.page.session().instances()[index as usize].identity);
                assert!((movement - paths[i][frame]).abs() < 0.006, "{id} at {to}, frame {frame}: {movement}");
                if frame == 0 {
                    let top = overlay.place(id).y - movement;
                    assert!((top - tops[i]).abs() < 0.006, "{id} at {to}: {top}");
                }
            }
        }
    }
}
