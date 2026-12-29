use super::*;
use crate::identity::InstanceId;
const BEGAN: EventPhase = EventPhase::BEGAN;
const CHANGED: EventPhase = EventPhase::CHANGED;
const ENDED: EventPhase = EventPhase::ENDED;
const STATIONARY: EventPhase = EventPhase::STATIONARY;
const CANCELLED: EventPhase = EventPhase::CANCELLED;
const MAY_BEGIN: EventPhase = EventPhase::MAY_BEGIN;
const NONE: EventPhase = EventPhase(0);
#[derive(Default)]
struct Host {
    under: Option<RevealRow>,
    revealed: Option<RevealRow>,
    horizontal: bool,
    open: bool,
    reverse: bool,
    denies: bool,
    fails: bool,
    asked: Vec<f64>,
    log: Vec<String>,
}
fn row(id: u64, rtl: bool) -> RevealRow {
    RevealRow {
        instance: InstanceId(id),
        rtl,
    }
}
impl RevealHost for Host {
    type Held = i32;
    fn horizontal_start(&self) -> bool {
        self.horizontal
    }
    fn sideways(&self, p: Point) -> bool {
        p.y == 0.0 && p.x != 0.0
    }
    fn inverted(&self) -> bool {
        !self.reverse
    }
    fn active(&self) -> bool {
        self.revealed.is_some()
    }
    fn open(&self) -> bool {
        self.open
    }
    fn revealed(&self) -> Option<InstanceId> {
        self.revealed.map(|r| r.instance)
    }
    fn hit(&mut self, _: Point) -> Option<RevealRow> {
        self.log.push("find".into());
        self.under
    }
    fn direction_allowed(&mut self, dir: f64) -> bool {
        self.asked.push(dir);
        !self.denies
    }
    fn held(&mut self, p: Point, _: Point) -> i32 {
        p.x as i32
    }
    fn begin(&mut self, row: RevealRow, dir: f64) -> bool {
        self.log.push(format!("begin {dir}"));
        if !self.fails {
            self.revealed = Some(row);
        }
        !self.fails
    }
    fn started(&mut self) {
        self.log.push("started".into());
    }
    fn update(&mut self, t: f64) {
        self.log.push(format!("update {t}"));
    }
    fn end(&mut self, t: f64, cancelled: bool) {
        self.log.push(format!("end {t} {cancelled}"));
    }
    fn claim(&mut self) {
        self.log.push("claim".into());
    }
    fn close(&mut self) {
        self.log.push("close true".into());
    }
    fn replay(&mut self, held: i32) {
        self.log.push(format!("replay held {held}"));
    }
}
#[derive(Default)]
struct Fixture {
    host: Host,
    wheel: SwipeWheel<i32>,
}
impl Fixture {
    fn check(&mut self, phase: EventPhase, dx: i32, dy: i32, used: bool, log: &[&str]) {
        assert_eq!(self.send(phase, dx, dy, NONE, true), used, "{phase:?}");
        assert_eq!(self.host.log, log, "{phase:?}");
    }

    fn send(
        &mut self,
        phase: EventPhase,
        dx: i32,
        dy: i32,
        momentum: EventPhase,
        at: bool,
    ) -> bool {
        self.host.log.clear();
        self.wheel.route(
            &mut self.host,
            phase,
            momentum,
            at.then_some(Point { x: 3., y: 0. }),
            Point {
                x: dx as f64,
                y: dy as f64,
            },
        )
    }
}

#[test]
fn atracked_swipe_adds_up_and_swallows_its_momentum() {
    let mut w = WheelState::<i32>::Idle;
    assert!(w.track(CHANGED, 5., false).is_none());
    assert_eq!(w.begin(4., false), Some(4.));
    assert_eq!(w.track(CHANGED, 5., false), Some(WheelStep::Update(9.)));
    assert_eq!(w.track(STATIONARY, 0., false), Some(WheelStep::Report));
    assert_eq!(w.track(MAY_BEGIN, 0., false), Some(WheelStep::Ignore));
    assert_eq!(
        w.track(ENDED, 2., false),
        Some(WheelStep::End {
            translation: 11.,
            updates: true,
            cancelled: false,
            consumes: true
        })
    );
    assert!(!w.tracking());
    assert!(w.consumes_momentum(CHANGED));
    assert!(w.consumes_momentum(ENDED));
    assert!(!w.consumes_momentum(CHANGED));
}

#[test]
fn host_hears_the_first_delta_and_lift_after_stationary_events() {
    let mut f = Fixture::default();
    f.host.under = Some(row(2, false));
    f.check(CHANGED, 5, 0, false, &[]);
    f.check(BEGAN, 4, 0, true, &["find", "begin 1", "started", "update 4", "claim"]);
    f.check(CHANGED, 5, 0, true, &["update 9", "claim"]);
    f.check(STATIONARY, 0, 0, true, &["claim"]);
    f.check(MAY_BEGIN, 0, 0, true, &["find"]);
    f.check(ENDED, 2, 0, true, &["update 11", "end 11 false"]);
    assert!(!f.wheel.state.tracking());
    for (phase, used) in [(CHANGED, true), (ENDED, true), (CHANGED, false)] {
        assert_eq!(f.send(CHANGED, 0, 0, phase, true), used);
    }
}

#[test]
fn host_hears_cancellation_with_and_without_a_strict_start() {
    let mut f = Fixture::default();
    f.host.under = Some(row(2, false));
    assert!(f.send(BEGAN, 4, 0, NONE, true));
    f.check(CANCELLED, 9, 0, true, &["end 4 true"]);

    let mut f = Fixture::default();
    f.host.under = Some(row(2, false));
    f.host.horizontal = true;
    f.check(BEGAN, 6, 0, true, &["find", "begin 1", "started", "claim"]);
    f.check(CHANGED, 5, 0, true, &["update 0", "claim"]);
    f.check(CHANGED, 5, 0, true, &["update 5", "claim"]);
    f.check(CANCELLED, 5, 0, false, &["end 5 false"]);
    assert!(!f.send(CHANGED, 0, 0, CHANGED, true));
}

#[test]
fn acancelled_swipe_ignores_the_last_delta() {
    let mut w = WheelState::<i32>::Idle;
    let _ = w.begin(4., false);
    assert_eq!(
        w.track(CANCELLED, 9., false),
        Some(WheelStep::End {
            translation: 4.,
            updates: false,
            cancelled: true,
            consumes: true
        })
    );
}

#[test]
fn ahorizontal_only_host_skips_the_first_change_and_keeps_the_end() {
    let mut w = WheelState::<i32>::Idle;
    assert!(w.begin(6., true).is_none());
    assert_eq!(w.track(CHANGED, 5., true), Some(WheelStep::Update(0.)));
    assert_eq!(w.track(CHANGED, 5., true), Some(WheelStep::Update(5.)));
    assert_eq!(
        w.track(CANCELLED, 5., true),
        Some(WheelStep::End {
            translation: 5.,
            updates: false,
            cancelled: false,
            consumes: false
        })
    );
    assert!(!w.consumes_momentum(CHANGED));
}

#[test]
fn aheld_event_is_released_once() {
    let mut w = WheelState::<i32>::Idle;
    assert!(w.release().is_none());
    w.hold(7);
    assert!(!w.consumes_momentum(CHANGED));
    assert_eq!(w.release(), Some(7));
    assert!(w.release().is_none());
}

#[test]
fn direction_needs_amostly_horizontal_move() {
    assert_eq!(direction(3., 1., BEGAN), Some(1.));
    assert_eq!(direction(-3., 1., CHANGED), Some(-1.));
    assert!(direction(3., 3., CHANGED).is_none());
    assert!(direction(3., 0., ENDED).is_none());
    assert!(vertical(3., -3.));
    assert!(!vertical(0., 0.));
    let mut f = Fixture::default();
    f.host.under = Some(row(2, false));
    f.check(BEGAN, 3, 1, true, &["find", "begin 1", "started", "update 3", "claim"]);
    f.check(BEGAN, 0, 0, true, &["close true", "find"]);
    f.check(CHANGED, -3, 1, true, &["begin -1", "started", "update -3", "claim"]);
    f.check(BEGAN, 0, 0, true, &["close true", "find"]);
    f.check(CHANGED, 3, 3, false, &["replay held 3"]);
    f.wheel.candidate = Some(row(2, false));
    f.check(ENDED, 3, 0, false, &[]);
    f.host.open = true;
    f.check(CHANGED, 3, -3, false, &["close true"]);
    f.check(CHANGED, 0, 0, false, &[]);
    f.check(BEGAN, 0, 5, false, &["find", "close true"]);
    f.host.horizontal = true;
    f.check(BEGAN, 2, 1, false, &[]);
    f.check(BEGAN, 2, 0, true, &["find", "begin 1", "started", "claim"]);
}

#[test]
fn momentum_is_left_to_the_wheel_state() {
    let mut f = Fixture::default();
    f.host.under = Some(row(2, false));
    assert!(!f.send(BEGAN, 5, 0, CHANGED, true));
    assert!(f.host.log.is_empty());
    assert!(f.send(BEGAN, 5, 0, NONE, true));
    assert!(f.send(CHANGED, 5, 0, CHANGED, true));
    assert!(f.host.log.is_empty());
}

#[test]
fn may_begin_is_taken_over_arow_unless_the_start_must_be_horizontal() {
    let mut f = Fixture::default();
    assert!(!f.send(MAY_BEGIN, 0, 0, NONE, true));
    f.host.under = Some(row(2, false));
    assert!(f.send(MAY_BEGIN, 0, 0, NONE, true));
    assert_eq!(f.host.log, ["find"]);
    assert!(!f.send(MAY_BEGIN, 0, 0, NONE, false));
    assert!(f.host.log.is_empty());
    f.host.horizontal = true;
    assert!(!f.send(MAY_BEGIN, 0, 0, NONE, true));
    assert!(f.host.log.is_empty());
}

#[test]
fn astroke_starts_the_row_under_the_pointer_and_follows_it() {
    let mut f = Fixture::default();
    f.host.under = Some(row(2, false));
    assert!(f.send(BEGAN, 5, 1, NONE, true));
    assert_eq!(
        f.host.log,
        ["find", "begin 1", "started", "update 5", "claim"]
    );
    assert!(f.wheel.candidate.is_none());
    assert!(f.send(CHANGED, 4, 0, NONE, true));
    assert_eq!(f.host.log, ["update 9", "claim"]);
    assert!(f.send(STATIONARY, 0, 0, NONE, true));
    assert_eq!(f.host.log, ["claim"]);
    assert!(f.send(MAY_BEGIN, 0, 0, NONE, true));
    assert_eq!(f.host.log, ["find"]);
    assert!(f.send(ENDED, 2, 0, NONE, true));
    assert_eq!(f.host.log, ["update 11", "end 11 false"]);
    assert!(f.send(CHANGED, 3, 0, ENDED, true));
    assert!(!f.send(CHANGED, 3, 0, CHANGED, true));
}

#[test]
fn the_wheel_direction_follows_the_scroll_setting() {
    let mut f = Fixture::default();
    f.host.under = Some(row(2, false));
    f.host.reverse = true;
    assert!(f.send(BEGAN, 5, 0, NONE, true));
    assert_eq!(
        f.host.log,
        ["find", "begin -1", "started", "update -5", "claim"]
    );
}

#[test]
fn anew_stroke_closes_the_tracked_row_and_looks_only_when_it_may_start() {
    let mut f = Fixture::default();
    f.host.under = Some(row(2, false));
    assert!(f.send(BEGAN, 5, 0, NONE, true));
    assert!(!f.send(BEGAN, 0, 0, NONE, false));
    assert_eq!(f.host.log, ["close true"]);
    assert!(!f.wheel.state.tracking());
    f.host.revealed = None;
    f.host.horizontal = true;
    assert!(!f.send(BEGAN, 5, 1, NONE, true));
    assert!(f.host.log.is_empty());
    assert!(f.send(BEGAN, 5, 0, NONE, true));
    assert_eq!(f.host.log, ["find", "begin 1", "started", "claim"]);
    assert!(f.send(CHANGED, 7, 0, NONE, true));
    assert_eq!(f.host.log, ["update 0", "claim"]);
    assert!(!f.send(ENDED, 7, 0, NONE, true));
    assert_eq!(f.host.log, ["end 0 false"]);
}

#[test]
fn an_end_passes_on_when_the_start_must_be_horizontal() {
    let mut f = Fixture::default();
    f.host.horizontal = true;
    f.host.revealed = Some(row(1, false));
    f.wheel.candidate = Some(row(2, false));
    assert!(!f.send(ENDED, 5, 0, NONE, true));
    assert!(!f.send(CANCELLED, 5, 0, NONE, true));
    assert!(f.host.log.is_empty());
    assert!(f.wheel.candidate.is_some());
}

#[test]
fn avertical_stroke_without_acandidate_closes_an_open_row() {
    let mut f = Fixture::default();
    assert!(!f.send(CHANGED, 0, 5, NONE, true));
    assert!(f.host.log.is_empty());
    f.host.revealed = Some(row(1, false));
    assert!(!f.send(CHANGED, 0, 5, NONE, true));
    assert!(f.host.log.is_empty());
    f.host.open = true;
    assert!(!f.send(CHANGED, 5, 1, NONE, true));
    assert!(f.host.log.is_empty());
    assert!(!f.send(CHANGED, 0, 5, NONE, true));
    assert_eq!(f.host.log, ["close true"]);
}

#[test]
fn astroke_without_motion_is_held_until_it_moves() {
    let mut f = Fixture::default();
    f.host.under = Some(row(2, false));
    assert!(f.send(BEGAN, 0, 0, NONE, true));
    assert_eq!(f.host.log, ["find"]);
    assert!(f.send(CHANGED, 0, 0, NONE, true));
    assert!(f.send(STATIONARY, 0, 0, NONE, true));
    assert!(f.host.log.is_empty());
    assert!(f.wheel.candidate.is_some());
    f.host.open = true;
    assert!(!f.send(CHANGED, 1, 5, NONE, true));
    assert_eq!(f.host.log, ["replay held 3", "close true"]);
    assert!(f.wheel.candidate.is_none());
    assert!(f.send(BEGAN, 0, 0, NONE, true));
    assert!(!f.send(ENDED, 5, 0, NONE, true));
    assert!(f.host.log.is_empty());
    assert!(f.wheel.state.release().is_none());
}

#[test]
fn only_the_start_of_astroke_is_held() {
    let mut f = Fixture::default();
    f.wheel.candidate = Some(row(2, false));
    assert!(!f.send(BEGAN, 0, 0, NONE, false));
    assert!(f.wheel.state.release().is_none());
    f.wheel.candidate = Some(row(2, false));
    assert!(f.send(CHANGED, 0, 0, NONE, true));
    assert!(f.wheel.state.release().is_none());
}

#[test]
fn the_direction_is_asked_in_reading_order_and_not_for_the_open_row() {
    let mut f = Fixture::default();
    let right = row(1, true);
    f.host.denies = true;
    f.host.under = Some(right);
    assert!(!f.send(BEGAN, 5, 0, NONE, true));
    assert_eq!(f.host.asked, [-1.]);
    assert_eq!(f.host.log, ["find"]);
    f.host.under = Some(row(2, false));
    assert!(!f.send(BEGAN, 5, 0, NONE, true));
    assert_eq!(f.host.asked, [-1., 1.]);
    f.host.revealed = f.host.under;
    assert!(f.send(BEGAN, 5, 0, NONE, true));
    assert_eq!(f.host.asked, [-1., 1.]);
    assert_eq!(
        f.host.log,
        ["find", "begin 1", "started", "update 5", "claim"]
    );
}

#[test]
fn arow_that_does_not_begin_passes_the_stroke_on() {
    let mut f = Fixture::default();
    f.host.under = Some(row(2, false));
    f.host.fails = true;
    assert!(!f.send(BEGAN, 5, 0, NONE, true));
    assert_eq!(f.host.log, ["find", "begin 1"]);
    assert!(!f.wheel.state.tracking());
    assert!(!f.send(CHANGED, 5, 0, NONE, true));
    assert!(f.host.log.is_empty());
}
