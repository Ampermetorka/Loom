use super::super::reveal::*;
use super::*;
use crate::{
    binary::Constants,
    model::{ActionId, Value},
    session::EvaluatedProperty,
    values::{Arena, Values},
};
use Effect::*;
use Input::{Bool, Double, List, Record, Text};
use Press::*;

fn offer(
    value: Input<'_>,
    disabled: bool,
    action: bool,
    check: impl FnOnce(Option<Offer>, Values<'_>),
) {
    let constants = Constants::default();
    let mut arena = Arena::default();
    let value = value.value(&constants, &mut arena).unwrap();
    let values = Values {
        constants: &constants,
        arena: &arena,
    };
    let property = |key, value| EvaluatedProperty {
        key,
        value,
        action: (action && key == 138).then_some(ActionId(0)),
        binding: None,
    };
    check(
        Offer::read(
            values,
            &[
                property(58, Value::Bool(disabled)),
                property(137, value),
                property(138, Value::Null),
            ],
        )
        .unwrap(),
        values,
    )
}

fn items(value: Input<'_>, direction: f64, rtl: bool) -> Vec<Item> {
    let mut items = Vec::new();
    offer(value, false, true, |o, v| {
        o.unwrap().options(v, direction, rtl, &mut items).unwrap()
    });
    items
}

const PIN: Input<'static> = Record(&[("id", Text("pin"))]);
const READ: Input<'static> = Record(&[("id", Text("read"))]);
const ARCHIVE: Input<'static> = Record(&[("id", Text("archive"))]);
const DELETE: Input<'static> = Record(&[
    ("id", Text("delete")),
    ("title", Text("Delete")),
    ("icon", Text("trash")),
    ("color", Text("#ff0000ff")),
    ("iconColor", Text("white")),
    ("textColor", Text("red")),
    ("destructive", Bool(true)),
    ("fill", Bool(true)),
    ("closeOnUpdate", Bool(true)),
    ("animationGroup", Text("remove")),
]);
const BOTH: Input<'static> = Record(&[
    ("leading", List(&[PIN, READ])),
    ("trailing", List(&[ARCHIVE, DELETE])),
]);

#[test]
fn row_fields_need_an_enabled_row_with_a_reveal_action() {
    offer(BOTH, false, true, |o, _| {
        assert_eq!(o.unwrap().trailing.entries.unwrap().count, 2)
    });
    offer(Record(&[]), false, true, |o, _| assert!(o.is_some()));
    for (value, disabled, action) in [
        (BOTH, true, true),
        (BOTH, false, false),
        (Text("pin"), false, true),
        (Input::Null, false, true),
    ] {
        offer(value, disabled, action, |o, _| assert!(o.is_none()));
    }
}

#[test]
fn an_option_fills_what_the_document_leaves_out() {
    let plain = &items(BOTH, 1., false)[0];
    assert_eq!(
        [plain.title.as_str(), &plain.icon, plain.group()],
        ["pin", "", "pin"]
    );
    assert!(!plain.destructive && !plain.fill && !plain.close_on_update);
    assert!(plain.color.is_none());
    let full = &items(BOTH, -1., false)[1];
    assert_eq!(
        [full.title.as_str(), &full.icon, full.group()],
        ["Delete", "trash", "remove"]
    );
    assert_eq!(full.color, Some(Paint::Rgba(0xff0000ff)));
    assert_eq!(full.icon_color, Some(Paint::Token("white".into())));
    assert_eq!(full.text_color, Some(Paint::Token("red".into())));
    assert!(full.destructive && full.fill && full.close_on_update);
    assert_ne!(plain, full);
}

#[test]
fn an_option_without_a_title_has_its_id_and_an_empty_title_stays_empty() {
    let read = Record(&[("id", Text("Read")), ("icon", Text("eye")), ("color", Text("red"))]);
    let skip = Record(&[("id", Text("skip")), ("title", Text(""))]);
    let later = Record(&[("id", Text("later")), ("title", Text("Later")), ("destructive", Bool(true))]);
    let row = Record(&[("leading", List(&[read, skip])), ("trailing", List(&[later]))]);
    let shown = |direction| -> Vec<_> {
        let items = items(row, direction, false).into_iter();
        items.map(|item| (item.id, item.title, item.icon, item.destructive)).collect()
    };
    let option = |id: &str, title: &str, icon: &str, destructive| (id.to_owned(), title.to_owned(), icon.to_owned(), destructive);
    assert_eq!(shown(1.), [option("Read", "Read", "eye", false), option("skip", "", "", false)]);
    assert_eq!(shown(-1.), [option("later", "Later", "", true)]);
}

#[test]
fn a_clear_color_of_an_option_is_none() {
    for name in ["clear", "none", "#zz"].map(Text) {
        let option = Record(&[("id", Text("pin")), ("color", name), ("iconColor", name), ("textColor", name)]);
        let plain = Item { id: "pin".into(), title: "pin".into(), ..Item::default() };
        assert_eq!(items(Record(&[("leading", List(&[option]))]), 1., false), [plain]);
    }
}

#[test]
fn sizes_of_the_surface_that_are_not_finite_are_ignored() {
    for size in [f64::NAN, f64::INFINITY] {
        let row = Record(&[("surfaceInset", Double(size)), ("surfaceRadius", Double(size)), ("trailingInset", Double(f64::NAN))]);
        offer(row, false, true, |o, _| {
            let offer = o.unwrap();
            assert_eq!([offer.surface.inset, offer.surface.radius, offer.trailing_inset], [3., 14., 0.]);
        });
    }
}

#[test]
fn only_records_are_options() {
    let options = items(
        Record(&[("leading", List(&[PIN, Text("b"), Input::Null, READ]))]),
        1.,
        false,
    );
    assert_eq!(options, items(BOTH, 1., false));
    for side in [PIN, Input::Null] {
        assert!(items(Record(&[("leading", side)]), 1., false).is_empty());
    }
}

#[test]
fn each_direction_shows_its_side_from_the_edge_inwards() {
    for (x, rtl, ids) in [
        (1., false, ["pin", "read"]),
        (-1., false, ["archive", "delete"]),
        (1., true, ["delete", "archive"]),
        (-1., true, ["read", "pin"]),
    ] {
        let options = items(BOTH, x, rtl);
        assert_eq!(
            options.iter().map(|o| o.id.as_str()).collect::<Vec<_>>(),
            ids
        );
    }
}

#[test]
fn a_row_offers_a_swipe_when_one_side_has_options() {
    offer(Record(&[]), false, true, |o, _| assert!(!o.unwrap().offered()));
    offer(Record(&[("leading", Bool(true))]), false, true, |o, _| assert!(!o.unwrap().drag));
    offer(Record(&[("drag", Bool(true)), ("leading", Bool(false))]), false, true, |o, _| assert!(!o.unwrap().offered()));
    for (side, offered) in [
        (List(&[PIN]), true),
        (List(&[]), false),
        (Bool(true), false),
        (Input::Null, false),
    ] {
        offer(Record(&[("leading", side)]), false, true, |o, _| {
            assert_eq!(o.unwrap().offered(), offered)
        });
    }
    offer(
        Record(&[("leading", List(&[])), ("trailing", List(&[PIN]))]),
        false,
        true,
        |o, _| assert!(o.unwrap().offered()),
    );
}

#[test]
fn a_drag_starts_only_towards_an_allowed_side() {
    for (drag, leading) in [(true, true), (true, false), (false, true)] {
        offer(
            Record(&[
                ("drag", Bool(drag)),
                ("leading", Bool(leading)),
                ("trailing", Bool(false)),
            ]),
            false,
            true,
            |o, _| {
                let o = o.unwrap();
                assert_eq!(o.drag, drag);
                assert_eq!(o.offered(), drag && leading);
                assert_eq!(
                    [(1., false), (-1., false), (1., true), (-1., true)]
                        .map(|(x, rtl)| o.side(x, rtl).allowed),
                    [leading, false, false, leading]
                );
            },
        );
    }
}

#[test]
fn an_edge_zone_claims_both_ends_of_the_row() {
    assert_eq!(
        [0., 20., 20.5, 79.5, 80., 100.].map(|x| edge_claims(Some(20.), || (x, 100.))),
        [true, true, false, false, true, true]
    );
    for edge in [None, Some(0.), Some(-5.)] {
        assert!(edge_claims(edge, || unreachable!()));
    }
}

#[test]
fn velocity_covers_the_last_tenth_of_a_second() {
    let mut s = SwipeSamples::default();
    assert_eq!(s.velocity(0.), 0.);
    s.add(0., 10.);
    assert_eq!(s.velocity(10.), 0.);
    s.add(50., 10.0625);
    assert_eq!(s.velocity(10.0625), 800.);
    s.add(60., 10.125);
    assert_eq!(s.velocity(10.125), 160.);
    assert_eq!(s.velocity(10.22), 160.);
    assert_eq!(s.velocity(10.25), 0.);
    assert_eq!(s.translation(), 60.);
}

#[test]
fn two_samples_too_close_in_time_have_no_velocity() {
    let mut s = SwipeSamples::default();
    assert_eq!(s.last_interval(), None);
    s.add(0., 1.);
    assert_eq!(s.last_interval(), None);
    s.add(10., 1.0078125);
    assert_eq!(s.velocity(1.0078125), 0.);
    assert_eq!(s.last_interval(), Some(0.0078125));
    s.add(20., 1.015625);
    assert_eq!(s.velocity(1.015625), 1280.);
}

#[test]
fn a_report_counts_towards_the_leading_edge() {
    for (x, v, width, rtl, progress, tx, speed) in [
        (50., 300., 200., false, 0.25, 50., 300.),
        (50., 300., 200., true, -0.25, -50., -300.),
        (500., 0., 200., false, 1., 500., 0.),
        (-500., 0., 200., false, -1., -500., 0.),
        (50., 0., 0., false, 0., 50., 0.),
    ] {
        assert_eq!(
            Report::new("changed", x, v, width, rtl),
            Report {
                phase: "changed",
                progress,
                translation: tx,
                velocity: speed
            }
        );
    }
}

fn buttons() -> Buttons {
    Buttons {
        active: true,
        count: 3,
        options: 3,
        ..Default::default()
    }
}
fn hit(b: &mut Buttons, p: Press, x: i32, log: &mut Vec<Effect>) -> bool {
    b.handle(
        p,
        (100..190).contains(&x).then(|| ((x - 100) / 30) as usize),
        (0..100).contains(&x),
        |e| log.push(e),
    )
}

#[test]
fn a_press_on_a_button_highlights_it() {
    let mut b = buttons();
    let mut log = vec![];
    assert!(hit(&mut b, Down, 140, &mut log));
    assert_eq!(b.pressed, Some(1));
    assert_eq!(log, [Highlight(1, true)]);
}

#[test]
fn beside_the_buttons_close_and_consume_only_inside() {
    let mut log = vec![];
    let mut b = buttons();
    assert!(hit(&mut b, Down, 50, &mut log));
    assert!(!hit(&mut b, Down, 300, &mut log));
    assert_eq!(log, [Close, Close]);
}

#[test]
fn presses_are_ignored_without_a_row_or_during_a_swipe() {
    let mut b = buttons();
    b.tracking = true;
    let mut log = vec![];
    assert!(!hit(&mut b, Down, 140, &mut log));
    b.active = false;
    b.tracking = false;
    assert!(!hit(&mut b, Down, 50, &mut log));
    assert!(log.is_empty());
}

#[test]
fn a_drag_highlights_only_over_the_pressed_button() {
    let mut log = vec![];
    let mut b = buttons();
    assert!(!hit(&mut b, Drag, 140, &mut log));
    b.pressed = Some(1);
    for x in [140, 170, 50] {
        assert!(hit(&mut b, Drag, x, &mut log));
    }
    assert_eq!(
        log,
        [Highlight(1, true), Highlight(1, false), Highlight(1, false)]
    );
    b.count = 1;
    assert!(!hit(&mut b, Drag, 140, &mut log));
}

#[test]
fn release_delivers_only_over_the_pressed_button() {
    let mut b = buttons();
    assert!(!b.handle(Up, Some(1), false, |_| unreachable!()));
    for (pressed, x, count, deliver) in [(1, 140, 3, true), (1, 110, 3, false), (2, 170, 2, false)]
    {
        b.pressed = Some(pressed);
        b.options = count;
        let mut log = vec![];
        assert!(hit(&mut b, Up, x, &mut log));
        assert!(b.pressed.is_none());
        let mut expected = vec![
            Highlight(0, false),
            Highlight(1, false),
            Highlight(2, false),
        ];
        if deliver {
            expected.push(Deliver(1));
        }
        assert_eq!(log, expected);
    }
}

#[test]
fn the_top_button_takes_a_shared_point() {
    let p = Point { x: 10., y: 10. };
    let frame = Frame {
        x: 0.,
        y: 0.,
        width: 50.,
        height: 50.,
    };
    for (direction, order, top) in [(1., [2, 1, 0], 0), (-1., [0, 1, 2], 2)] {
        assert_eq!(drawing_order(direction, 3).collect::<Vec<_>>(), order);
        assert_eq!(button(direction, 3, p, |_| (frame, 1., 1.)), Some(top));
    }
}

#[test]
fn faded_or_small_buttons_take_no_clicks() {
    let p = Point { x: 10., y: 10. };
    let frame = Frame {
        x: 0.,
        y: 0.,
        width: 50.,
        height: 50.,
    };
    for (opacity, scale, expected) in [(0.1, 1., None), (1., 0.3, None), (0.2, 0.4, Some(0))] {
        assert_eq!(button(-1., 1, p, |_| (frame, opacity, scale)), expected);
    }
}

fn button_run(count: usize, direction: f64) -> (loom_motion::SwipeLayout, Run<SwipeMotion>) {
    use loom_motion::{ButtonLabel, Size, SwipeIcon, SwipeLayout, SwipeMetrics};

    let button = ButtonLabel {
        title: Size { width: 30., height: 13. },
        icon: Some(SwipeIcon {
            size: Size { width: 24., height: 24. },
            offset: 0.,
            fits: true,
        }),
    };
    let buttons = vec![button; count];
    let layout = SwipeLayout {
        metrics: SwipeMetrics::fitting(70., &buttons, false, 14.),
        buttons,
        direction,
        size: Size { width: 400., height: 70. },
        scale: 2.,
    };
    let mut run = Run::new(direction, 10., SwipeMotion::default());
    run.configure(layout.parameters(false), true);
    (layout, run)
}

#[test]
fn a_returning_rows_wide_button_covers_the_others() {
    for direction in [-1., 1.] {
        let (layout, mut run) = button_run(3, direction);
        let primary = if direction > 0. { 0 } else { 2 };
        run.begin();
        run.drag(260. * direction, Some(0.), 10., 10., false);
        run.drag(200. * direction, Some(0.), 11., 11., false);
        run.lift(200. * direction, Some(0.), 11., 11., false, true);
        let mut covered = 0;
        for frame in 1..=60 {
            run.catch_up(11. + f64::from(frame) / 120.);
            let header = layout.header(&run.motion);
            let button = |i| layout.button_frame(&run.motion, i, header.distance);
            for i in 0..3 {
                let other = button(i);
                if i == primary || other.opacity <= 0.1 || other.scale <= 0.3 {
                    continue;
                }
                let Some(shared) = loom_motion::modal::intersection(other.slot, button(primary).slot) else { continue };
                let x = header.strip.min_x() + shared.mid_x();
                if shared.width() > 1. && (header.strip.min_x()..header.strip.max_x()).contains(&x) {
                    covered += 1;
                    assert_eq!(hit_button(&layout, &run.motion, Point { x, y: 35. }), Some(primary));
                }
            }
        }
        assert!(covered > 0);
    }
}

#[test]
fn only_the_open_rows_buttons_take_clicks() {
    for direction in [-1., 1.] {
        let (layout, mut run) = button_run(3, direction);
        let closed = run.motion.clone();
        run.begin();
        let distance = run.motion.parameters().open_distance() * direction;
        run.drag(distance, Some(0.), 10., 10., false);
        assert!(!run.lift(distance, Some(0.), 10., 10., false, true));
        run.catch_up(15.);
        let header = layout.header(&run.motion);
        let hit = |motion, x| hit_button(&layout, motion, Point { x, y: 35. });
        for i in 0..3 {
            let slot = layout.button_frame(&run.motion, i, header.distance).slot;
            assert_eq!(hit(&run.motion, header.strip.min_x() + slot.mid_x()), Some(i));
        }
        assert_eq!(hit(&run.motion, 200.), None);
        assert_eq!(hit(&closed, header.strip.mid_x()), None);
    }
}

fn opened_row(count: usize) -> Run<SwipeMotion> {
    let (_, mut run) = button_run(count, -1.);
    run.begin();
    let distance = -run.motion.parameters().open_distance();
    run.drag(distance, Some(0.), 10., 10., false);
    assert!(!run.lift(distance, Some(0.), 10., 10., false, true));
    run.catch_up(15.);
    run
}

#[test]
fn a_closing_row_advances_in_parts_and_uses_a_rest_only_when_due() {
    let mut whole = opened_row(3);
    let open = whole.motion.clone();
    whole.close(20., true);
    whole.catch_up(20.1);
    let mut parts = opened_row(3);
    parts.close(20., true);
    for i in 1..=7 {
        parts.catch_up(20. + 0.1 * f64::from(i) / 7.);
    }
    let value = whole.motion.body().value;
    assert!((value - parts.motion.body().value).abs() < 0.0001);
    assert!(value > 1. && value < whole.motion.parameters().open_distance());
    assert_eq!(whole.time, 20.1);
    for now in [20.1, 21.] {
        let mut row = opened_row(3);
        row.close(20., true);
        row.rest = Some((open.clone(), 21.));
        row.catch_up(now);
        if now < 21. {
            assert!(row.motion.body().value < open.body().value);
        } else {
            assert_eq!(row.motion.body().value, open.body().value);
        }
        assert!(row.rest.is_none());
    }
}

#[test]
fn real_rows_resume_and_reconfigure_according_to_their_open_state() {
    let (_, mut closed) = button_run(3, -1.);
    assert_eq!(closed.resume(-30., 11.), Resume::Continues);
    assert_eq!(closed.resume(30., 11.), Resume::Ended);
    assert_eq!(opened_row(3).resume(30., 20.), Resume::Continues);
    let wide = button_run(3, -1.).0.parameters(false);
    let mut open = opened_row(1);
    open.configure(wide, false);
    assert_eq!(open.motion.body().value, wide.open_distance());
    let (_, mut closed) = button_run(1, -1.);
    closed.configure(wide, false);
    assert_eq!(closed.motion.body().value, 0.);
    assert_eq!(closed.motion.state(), SwipeState::Closed);
}

#[test]
fn a_filling_row_starts_on_its_own_clock_and_closes_without_speed() {
    let mut waiting = opened_row(3);
    waiting.awaits_update = true;
    assert_eq!(waiting.resume(-1., 20.), Resume::Refused);
    waiting.close(20., false);
    assert!(!waiting.awaits_update);
    assert_eq!(waiting.motion.state(), SwipeState::Closed);
    let mut filling = opened_row(3);
    filling.fill(400., 20., true);
    assert_eq!(filling.resume(-1., 20.1), Resume::Refused);
    assert_eq!(filling.motion.body().target, 474.);
    let mut row = opened_row(3);
    let before = row.motion.body().value;
    row.fill(400., 60., true);
    assert_eq!(row.time, 60.);
    row.catch_up(60.);
    assert_eq!(row.motion.body().value, before);
    row.catch_up(60.1);
    assert!(row.motion.body().velocity > 0.);
    row.close(60.1, true);
    assert_eq!(row.motion.body().velocity, 0.);
    assert_eq!(row.motion.state(), SwipeState::Settling { open: false });
}

#[test]
fn arming_and_sampled_speed_decide_the_lift() {
    for direction in [-1., 1.] {
        for cancelled in [true, false] {
            let (_, mut row) = button_run(3, direction);
            row.begin();
            let limit = row.motion.parameters().confirmation_distance() * direction;
            for (dx, t, changed) in [(-20., 10., false), (20., 10.01, true), (30., 10.02, false)] {
                assert_eq!(row.drag(limit + dx * direction, Some(0.), t, t, false), changed);
            }
            assert_eq!(row.lift(limit + 30. * direction, Some(0.), 10.02, 10.02, cancelled, true), !cancelled);
            assert_eq!(row.samples.last_interval(), None);
        }
    }
    for (step, open) in [(-4., true), (-0.1, false)] {
        let (_, mut row) = button_run(3, -1.);
        row.begin();
        for i in 0..=5 {
            row.drag(f64::from(i) * step, None, 10. + f64::from(i) * 0.01, 10., false);
        }
        row.lift(5. * step, None, 10.05, 10., false, true);
        assert_eq!(row.motion.state(), SwipeState::Settling { open });
    }
}

#[test]
fn reset_and_settled_rows_keep_their_two_button_measures() {
    let parameters = SwipeParameters {
        width: 400., button_width: 40., spacing: 8., edge_inset: 8., count: 2, ..Default::default()
    };
    let drag = |distance| {
        let mut motion = SwipeMotion::default();
        motion.configure(parameters);
        motion.begin(0.);
        motion.change(distance, 0., f64::MAX, false);
        motion
    };
    let mut reset = drag(104.);
    reset.reset();
    assert_eq!(reset.state(), SwipeState::Closed);
    assert_eq!(reset.body().value, 0.);
    assert_eq!(reset.parameters().open_distance(), 104.);
    assert_eq!(reset.buttons().len(), 2);
    for rate in [60., 120.] {
        let mut motion = drag(90.);
        motion.end(90., 400., false, true);
        let mut frames = 0;
        while !motion.is_at_rest() && frames < 1000 {
            motion.advance(1. / rate);
            frames += 1;
        }
        assert!(f64::from(frames) < 3. * rate);
        for dt in [0., 1. / rate, 1., 1e6] {
            motion.advance(dt);
            assert!(motion.is_at_rest());
            assert_eq!(motion.state(), SwipeState::Open);
            assert_eq!((motion.body().value, motion.body().velocity), (104., 0.));
        }
    }
    for broken in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for (start, speed, width) in [(0., 0., 400.), (300., broken, 400.), (300., 0., broken)] {
            let mut motion = drag(start);
            motion.change(broken, speed, f64::MAX, false);
            motion.configure(SwipeParameters { width, ..parameters });
            motion.end(broken, speed, false, true);
            for _ in 0..1200 {
                if motion.is_at_rest() {
                    break;
                }
                motion.advance(1. / 120.);
            }
            assert!(motion.is_at_rest() && motion.body().value.is_finite(), "{broken} {start} {width}");
        }
    }
}

#[test]
fn a_drag_keeps_its_snapshot_and_report_signs() {
    let initial = [(1., 0.), (1.05, 50.)];
    let mut samples: SwipeSamples = initial.into_iter().collect();
    let saved = samples.clone();
    assert!((samples.velocity(1.06) - 1000.).abs() < 1e-8);
    samples.add(90., 1.2);
    assert_eq!(samples.all().len(), 1);
    assert_eq!(saved.all(), &initial);
    let report = Report::new("", 100., -200., 50., true);
    assert_eq!((report.translation, report.velocity, report.progress), (-100., 200., -1.));
}

#[derive(Default, Clone, Copy)]
struct Probe {
    body: (f64, f64),
    target: f64,
    filling: bool,
    destructive: bool,
    armed: bool,
    open: bool,
    elapsed: f64,
}

impl Motion for Probe {
    type Parameters = (bool, f64);
    fn configure(&mut self, (destructive, width): Self::Parameters) -> f64 {
        self.destructive = destructive;
        width
    }
    fn open_or_opening(&self) -> bool {
        self.open
    }
    fn filling(&self) -> bool {
        self.filling
    }
    fn armed(&self) -> bool {
        self.armed
    }
    fn at_rest(&self) -> bool {
        self.elapsed >= 0.25
    }
    fn body(&self) -> (f64, f64) {
        self.body
    }
    fn advance(&mut self, dt: f64) {
        assert!(dt > 0. && dt <= 1. / 120.);
        self.elapsed += dt;
    }
    fn begin(&mut self) {
        self.armed = false;
    }
    fn change(&mut self, x: f64, v: f64, edge: f64, _: bool) {
        assert_eq!(edge, f64::MAX);
        self.body = (x, v);
        self.armed = x >= 100.;
    }
    fn end(&mut self, x: f64, v: f64, cancelled: bool, _: bool) -> bool {
        self.body = (x, v);
        self.armed && !cancelled
    }
    fn settle(&mut self, target: f64, v: f64, animated: bool, filling: bool) {
        self.target = target;
        self.filling = filling;
        self.open = target > 0. && !filling;
        self.body.1 = v;
        if !animated {
            self.body = (target, 0.);
        }
    }
}

fn run(direction: f64) -> Run<Probe> {
    Run::new(direction, 10., Probe::default())
}
fn row() -> Row<Probe> {
    let mut items = items(BOTH, 1., false);
    items[1].close_on_update = true;
    items.push(Item {
        fill: true,
        ..Default::default()
    });
    Row::new(1, items, run(-1.))
}

#[test]
fn catching_up_in_parts_uses_the_same_time_as_whole_frames() {
    let mut a = run(1.);
    let mut b = run(1.);
    a.catch_up(10.1);
    for i in 1..=7 {
        b.catch_up(10. + 0.1 * i as f64 / 7.);
    }
    assert!((a.motion.elapsed - b.motion.elapsed).abs() < 1e-12);
    assert_eq!(b.time, 10.1);
}

#[test]
fn rest_is_used_only_after_its_time_and_only_once() {
    for (time, expected) in [(10.1, 0.), (11., 75.)] {
        let mut r = run(1.);
        r.rest = Some((
            Probe {
                body: (75., 0.),
                ..Default::default()
            },
            11.,
        ));
        r.catch_up(time);
        assert_eq!(r.motion.body.0, expected);
        assert!(r.rest.is_none());
    }
}

#[test]
fn a_closed_row_ends_its_run_when_the_direction_turns() {
    let mut r = run(-1.);
    assert_eq!(r.resume(-30., 11.), Resume::Continues);
    assert_eq!(r.resume(30., 11.), Resume::Ended);
    r.motion.body = (0.1, 0.);
    assert_eq!(r.resume(30., 20.), Resume::Continues);
    r.motion.body = (0., -5.);
    assert_eq!(r.resume(30., 20.), Resume::Continues);
}

#[test]
fn a_filling_or_waiting_row_refuses_a_new_swipe() {
    let mut r = run(-1.);
    r.awaits_update = true;
    assert_eq!(r.resume(-1., 20.), Resume::Refused);
    r.close(20., false);
    assert!(!r.awaits_update && !r.motion.open);
    r.fill(400., 20., true);
    assert_eq!(r.resume(-1., 20.1), Resume::Refused);
    assert_eq!(r.motion.target, 474.);
}

#[test]
fn fill_starts_at_its_own_time_and_closes_without_speed() {
    let mut r = run(1.);
    r.motion.body = (60., 45.);
    r.fill(400., 60., true);
    assert_eq!(r.time, 60.);
    r.catch_up(60.);
    assert_eq!(r.motion.body, (60., 45.));
    r.close(60.1, true);
    assert_eq!(r.motion.body.1, 0.);
    assert!(!r.motion.open && !r.motion.filling);
}

#[test]
fn each_change_of_the_armed_state_is_reported_and_lift_commits() {
    for d in [1., -1.] {
        let mut r = run(d);
        r.begin();
        for (x, t, change) in [(80., 10., false), (120., 10.01, true), (130., 10.02, false)] {
            assert_eq!(r.drag(x * d, Some(0.), t, t, false), change);
        }
        assert!(r.lift(130. * d, Some(0.), 10.02, 10.02, false, true));
        assert_eq!(r.samples.last_interval(), None);
    }
}

#[test]
fn an_implicit_lift_passes_the_sampled_speed_to_motion() {
    for step in [-4., -0.1] {
        let mut r = run(-1.);
        r.begin();
        for i in 0..=5 {
            r.drag(i as f64 * step, None, 10. + i as f64 * 0.01, 10., false);
        }
        r.lift(5. * step, None, 10.05, 10., false, true);
        assert!((r.motion.body.1 + 100. * step).abs() < 1e-8);
    }
}

#[test]
fn new_options_move_only_an_open_row() {
    for open in [true, false] {
        let mut r = run(1.);
        r.motion.open = open;
        r.configure((false, 180.), false);
        assert_eq!(r.motion.body.0, if open { 180. } else { 0. });
        assert_eq!(r.motion.open, open);
    }
}

#[test]
fn idle_delay_follows_the_sample_interval() {
    let mut r = run(-1.);
    assert!((r.idle_delay() - 1.5 / 60.).abs() < 1e-9);
    r.samples.add(0., 1.);
    for (x, t, delay) in [
        (1., 1.001, 1.5 / 120.),
        (2., 1.021, 0.03),
        (3., 1.071, 1. / 30.),
    ] {
        r.samples.add(x, t);
        assert!((r.idle_delay() - delay).abs() < 1e-9);
    }
}

#[test]
fn primary_action_follows_direction_and_destructive_changes_parameters() {
    for (direction, id, destructive) in [(1., "pin", false), (-1., "delete", true)] {
        let mut row = Row::new(0, items(BOTH, direction, false), run(direction));
        assert_eq!(row.primary().unwrap().id, id);
        row.configure(|d| (d, 100.), false);
        assert_eq!(row.run.motion.destructive, destructive);
    }
}

#[test]
fn the_single_button_sets_the_destructive_flag_on_the_motion() {
    use loom_motion::{ButtonLabel, Size, SwipeLayout, SwipeMetrics};

    const SIDES: Input<'static> = Record(&[
        ("leading", List(&[PIN])),
        ("trailing", List(&[Record(&[("id", Text("delete")), ("destructive", Bool(true))])])),
    ]);
    for (direction, id, destructive) in [(1., "pin", false), (-1., "delete", true)] {
        let run = Run::new(direction, 10., SwipeMotion::default());
        let mut row = Row::new(0, items(SIDES, direction, false), run);
        let expected = Item {
            id: id.into(),
            title: id.into(),
            destructive,
            ..Default::default()
        };
        assert_eq!(row.primary(), Some(&expected));
        let buttons = vec![ButtonLabel { title: Size { width: 40., height: 14. }, icon: None }];
        let layout = SwipeLayout {
            metrics: SwipeMetrics::fitting(50., &buttons, false, 14.),
            buttons,
            direction,
            size: Size { width: 300., height: 50. },
            scale: 2.,
        };
        row.configure(|d| layout.parameters(d), false);
        assert_eq!(row.run.motion.parameters().is_destructive, destructive);
    }
}

#[test]
fn closing_a_one_button_row_clears_a_press_outside_its_options() {
    let run = Run::new(-1., 10., SwipeMotion::default());
    let options = items(Record(&[("trailing", List(&[PIN]))]), -1., false);
    let mut row = Row::new(0, options, run);
    row.begin();
    row.buttons.pressed = Some(1);
    row.completion = Some(0);
    row.close(12., false);
    assert!(!row.buttons.tracking && row.buttons.pressed.is_none() && row.completion.is_none());
    assert_eq!(row.run.time, 12.);
}

#[test]
fn begin_starts_a_fresh_gesture_and_delivery_blocks_reuse() {
    let mut r = row();
    r.buttons.pressed = Some(2);
    r.begin();
    assert!(r.buttons.tracking && !r.delivered && !r.delivering);
    assert!(r.buttons.pressed.is_none());
    assert_eq!(r.resume(-1., 11.), Resume::Continues);
    assert_eq!(r.deliver(1, false, true), Some(Delivery::Update));
    assert!(r.delivered && r.delivering);
    assert_eq!(r.resume(-1., 11.), Resume::Refused);
    r.finish_delivery();
    assert!(!r.delivering && r.run.awaits_update);
    assert_eq!(r.resume(-1., 11.), Resume::Refused);
    r.close(12., false);
    assert!(!r.run.awaits_update);
    assert_eq!(r.resume(-1., 13.), Resume::Continues);
    r.begin();
    assert!(!r.delivered && r.buttons.tracking);
    assert_eq!(r.deliver(2, false, true), Some(Delivery::Fill));
    assert!(!r.buttons.tracking && !r.refills);
    r.finish_delivery();
    r.run.fill(300., 14., true);
    assert!(r.run.motion.filling);
    assert_eq!(r.resume(-1., 14.1), Resume::Refused);
}

#[test]
fn delivery_and_updates_share_the_row_transition() {
    let mut motion = SwipeMotion::default();
    let deliver = |motion: &SwipeMotion, busy, fill, close| {
        Delivery::choose(false, false, || motion.filling(), busy, true, fill, close)
    };
    assert_eq!(deliver(&motion, true, true, true), None);
    for (fill, close, expected) in [(true, true, Delivery::Fill), (false, true, Delivery::Update), (false, false, Delivery::Close)] {
        let choice = deliver(&motion, false, fill, close).unwrap();
        assert_eq!(choice, expected);
        assert_eq!(choice.stop_tracking(), fill);
        assert_eq!(choice.wait_for_update(), !fill && close);
    }
    motion.settle(300., 0., true, true);
    assert_eq!(deliver(&motion, false, true, false), None);
    for active in [false, true] {
        for waiting in [false, true] {
            let close = active && waiting;
            assert_eq!(Update::decide(true, false, active, waiting), Update::Replace { close });
            assert_eq!(Update::decide(true, true, active, waiting), if close { Update::Close } else { Update::Keep });
            assert_eq!(Update::decide(false, false, active, waiting), Update::Ended);
        }
    }
}

#[test]
fn delivery_runs_once_and_checks_busy_and_row_action() {
    let mut r = row();
    assert_eq!(r.deliver(0, true, true), None);
    assert!(!r.delivered);
    assert_eq!(r.deliver(0, false, true), Some(Delivery::Close));
    assert!(r.delivered && r.delivering);
    assert!(r.deliver(0, false, true).is_none());
    r.finish_delivery();
    assert!(!r.delivering);
    assert!(r.deliver(0, false, true).is_none());
    r.begin();
    r.refills = true;
    assert_eq!(r.deliver(2, false, true), Some(Delivery::Fill));
    assert!(!r.refills);
    r.finish_delivery();
    r.begin();
    assert_eq!(r.deliver(1, false, true), Some(Delivery::Update));
    assert!(r.run.awaits_update);
    r.finish_delivery();
    assert!(r.deliver(0, false, true).is_none());
    let mut r = row();
    assert!(r.instance.is_some());
    assert!(r.deliver(0, false, false).is_none());
    assert!(!r.delivered && !r.delivering);
}

#[test]
fn close_clears_tracking_completion_and_press() {
    let mut r = row();
    r.begin();
    r.buttons.pressed = Some(1);
    r.completion = Some(0);
    r.close(12., false);
    assert!(!r.buttons.tracking && r.buttons.pressed.is_none() && r.completion.is_none());
    assert_eq!(r.run.time, 12.);
}

#[test]
fn timeout_closes_only_an_active_waiting_session() {
    let mut r = row();
    assert!(!r.close_after_update(true));
    assert_eq!(r.deliver(1, false, true), Some(Delivery::Update));
    r.finish_delivery();
    assert!(r.close_after_update(true));
    assert!(!r.close_after_update(false));
    r.close(12., false);
    assert!(!r.close_after_update(true));
}

#[test]
fn updates_follow_groups_and_destruction_and_replace_only_with_changes() {
    let mut r = row();
    for changed in [true, false] {
        let mut same = r.options.clone();
        assert_eq!(
            r.update(changed, &mut same, true, || unreachable!()),
            Update::Keep
        );
    }
    r.buttons.pressed = Some(1);
    let mut next = r.options.clone();
    next[0].title = "Pin it".into();
    assert_eq!(
        r.update(true, &mut next, true, || 11.),
        Update::Replace { close: false }
    );
    assert_eq!(r.options[0].title, "Pin it");
    assert!(r.buttons.pressed.is_none());
    for destructive in [true, false] {
        let mut changed = r.options.clone();
        if destructive {
            changed[0].destructive = true;
        } else {
            changed[0].animation_group = Some("other".into());
        }
        assert_eq!(
            r.update(true, &mut changed, true, || unreachable!()),
            Update::Ended
        );
        assert_eq!(r.options[0].title, "Pin it");
    }
    let mut changed = r.options.clone();
    changed[0].animation_group = Some("pin".into());
    changed[0].id = "unpin".into();
    assert_eq!(
        r.update(true, &mut changed, true, || 13.),
        Update::Replace { close: false }
    );
    r.run.awaits_update = true;
    for active in [false, true] {
        let mut same = r.options.clone();
        assert_eq!(
            r.update(true, &mut same, active, || unreachable!()),
            if active { Update::Close } else { Update::Keep }
        );
        same[0].title.push('!');
        assert_eq!(
            r.update(true, &mut same, active, || 14.),
            Update::Replace { close: active }
        );
    }
}

#[test]
fn button_fills_hold_from_the_first_resting_frame() {
    let mut r = row();
    let delivery = r.deliver(2, false, true).unwrap();
    r.activate(delivery, 200., 10., true);
    r.finish_delivery();
    r.tick(10.1);
    assert!(r.run.motion.filling);
    r.tick(10.26);
    assert!(r.moving());
    r.tick(10.55);
    assert!(r.run.motion.filling);
    r.tick(10.57);
    assert!(!r.run.motion.filling);
    assert_eq!(r.run.motion.target, 0.);
}

#[test]
fn waiting_buttons_close_on_update_or_the_half_second_timeout() {
    for update in [true, false] {
        let mut r = row();
        let delivery = r.deliver(1, false, true).unwrap();
        r.activate(delivery, 200., 10., false);
        r.finish_delivery();
        r.tick(10.499);
        assert!(r.moving() && r.run.awaits_update);
        if update {
            let mut same = r.options.clone();
            assert_eq!(r.update(true, &mut same, true, || 10.499), Update::Close);
            r.close(10.499, false);
        } else {
            r.tick(10.5);
        }
        assert!(!r.moving() && !r.run.awaits_update);
    }
}
