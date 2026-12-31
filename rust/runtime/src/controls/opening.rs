use super::Point;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Down,
    Drag,
    Up,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Event {
    pub kind: Kind,
    pub number: i64,
    pub time: f64,
    pub screen: Point,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    Monitor(u64),
    Presented(u64),
    StopMonitoring(u64),
    Finished(u64, Option<Point>),
    Release(Point, bool),
}

struct Press {
    source: u64,
    window: u64,
    event: Event,
    protected: bool,
    dragged: bool,
    dispatching: bool,
}

impl Press {
    fn original(&self, e: Event) -> bool {
        e.kind == Kind::Down && e.time == self.event.time && e.number == self.event.number
    }
}

#[derive(Default)]
pub struct OpeningPress {
    held: Option<Press>,
}

impl OpeningPress {
    pub fn held(&self) -> bool {
        self.held.is_some()
    }

    pub fn dispatch(
        &mut self,
        source: u64,
        window: Option<u64>,
        event: Event,
        mut emit: impl FnMut(Effect),
        activate: impl FnOnce(&mut Self),
    ) {
        self.finish(None, &mut emit);
        if let Some(window) = window {
            self.held = Some(Press {
                source,
                window,
                event,
                protected: false,
                dragged: false,
                dispatching: true,
            });
            emit(Effect::Monitor(source));
        }
        activate(self);
        if let Some(p) = self.held.as_mut() {
            p.dispatching = false;
        }
    }

    pub fn event(&self, source: u64, window: Option<u64>) -> Option<Event> {
        let p = self.held.as_ref()?;
        (p.source == source && Some(p.window) == window).then_some(p.event)
    }

    pub fn current(&self, window: Option<u64>, event: Option<Event>) -> bool {
        self.held.as_ref().is_some_and(|p| {
            Some(p.window) == window && (p.dispatching || event.is_some_and(|e| p.original(e)))
        })
    }

    pub fn protect(&mut self, mut emit: impl FnMut(Effect)) {
        if let Some(p) = self.held.as_mut()
            && !p.protected
        {
            p.protected = true;
            emit(Effect::Presented(p.source));
        }
    }

    pub fn consume(&mut self, source: Option<u64>, e: Event, mut emit: impl FnMut(Effect)) -> bool {
        let Some(p) = self.held.as_mut() else {
            return false;
        };
        if source.is_some_and(|i| i != p.source) || !(e.time >= p.event.time) {
            return false;
        }
        let take = p.protected;
        match e.kind {
            Kind::Down if p.original(e) => take,
            Kind::Down => {
                self.finish(None, &mut emit);
                false
            }
            Kind::Drag => {
                p.dragged |=
                    (e.screen.x - p.event.screen.x).hypot(e.screen.y - p.event.screen.y) >= 3.;
                take
            }
            Kind::Up => {
                self.finish(take.then_some(e.screen), &mut emit);
                take
            }
            Kind::Other => false,
        }
    }

    pub fn cancel(&mut self, mut emit: impl FnMut(Effect)) {
        self.finish(None, &mut emit);
    }

    fn finish(&mut self, point: Option<Point>, emit: &mut impl FnMut(Effect)) {
        let Some(p) = self.held.take() else { return };
        emit(Effect::StopMonitoring(p.source));
        if p.protected {
            emit(Effect::Finished(p.source, point));
        }
        if let Some(point) = point {
            emit(Effect::Release(point, p.dragged));
        }
    }
}

pub struct OpeningRow<T> {
    under: Option<T>,
    covered: bool,
    left: bool,
}

impl<T: PartialEq + Copy> OpeningRow<T> {
    pub fn new(under: Option<T>, covered: bool) -> Self {
        Self {
            under,
            covered,
            left: false,
        }
    }

    pub fn picks(&mut self, row: Option<T>) -> bool {
        if self.covered && self.under.is_none() {
            self.under = row;
        }
        self.left |= row != self.under;
        self.left && row.is_some()
    }
}

pub fn opening_target(
    dragged: bool,
    levels: usize,
    mut contains: impl FnMut(usize) -> bool,
    row: impl FnOnce(usize) -> Option<usize>,
) -> Option<(usize, usize)> {
    if !dragged {
        return None;
    }
    let level = (0..levels).rev().find(|&i| contains(i))?;
    Some((level, row(level)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use Effect::*;
    use Kind::*;

    fn event(kind: Kind, time: f64) -> Event {
        Event {
            kind,
            number: 3,
            time,
            screen: Point { x: 110., y: 60. },
        }
    }
    fn down() -> Event {
        event(Down, 1.)
    }
    fn press(protect: bool) -> OpeningPress {
        let mut s = OpeningPress::default();
        let mut log = Vec::new();
        s.dispatch(
            1,
            Some(2),
            down(),
            |e| log.push(e),
            |s| assert!(s.current(Some(2), None)),
        );
        assert_eq!(log, [Monitor(1)]);
        if protect {
            s.protect(|e| log.push(e));
            assert_eq!(log, [Monitor(1), Presented(1)]);
        }
        s
    }
    #[test]
    fn an_unprotected_press_leaves_its_events_alone() {
        let mut s = press(false);
        assert!(!s.consume(Some(1), down(), |_| panic!()));
        let mut e = event(Drag, 2.);
        e.screen.x = 160.;
        assert!(!s.consume(Some(1), e, |_| panic!()));
        assert_eq!(s.event(1, Some(2)), Some(down()));
        let mut log = Vec::new();
        assert!(!s.consume(Some(1), event(Up, 3.), |e| log.push(e)));
        assert_eq!(s.event(1, Some(2)), None);
        assert_eq!(log, [StopMonitoring(1)]);
    }
    #[test]
    fn a_protected_press_reports_release() {
        for (distance, dragged) in [(2.9, false), (3., true)] {
            let mut s = press(true);
            s.protect(|_| panic!());
            let mut e = event(Drag, 2.);
            e.screen.x += distance;
            for e in [down(), e, event(Drag, 3.)] {
                assert!(s.consume(Some(1), e, |_| panic!()));
            }
            let mut log = Vec::new();
            let screen = Point { x: 120., y: 80. };
            assert!(s.consume(
                Some(1),
                Event {
                    screen,
                    ..event(Up, 4.)
                },
                |e| log.push(e)
            ));
            assert_eq!(
                log,
                [
                    StopMonitoring(1),
                    Finished(1, Some(screen)),
                    Release(screen, dragged)
                ]
            );
            assert!(!s.consume(Some(1), event(Up, 5.), |_| panic!()));
        }
    }
    #[test]
    fn another_press_or_deactivation_ends_it() {
        for deactivate in [false, true] {
            let mut s = press(true);
            let mut log = Vec::new();
            if deactivate {
                s.cancel(|e| log.push(e));
            } else {
                assert!(!s.consume(Some(1), event(Down, 2.), |e| log.push(e)));
            }
            assert_eq!(log, [StopMonitoring(1), Finished(1, None)]);
            assert_eq!(s.event(1, Some(2)), None);
        }
        let mut s = press(true);
        let mut log = Vec::new();
        s.dispatch(4, Some(2), down(), |e| log.push(e), |_| ());
        assert_eq!(log, [StopMonitoring(1), Finished(1, None), Monitor(4)]);
        assert_eq!(s.event(1, Some(2)), None);
        assert_eq!(s.event(4, Some(2)), Some(down()));
        s.cancel(|_| ());
    }
    #[test]
    fn earlier_and_other_events_pass() {
        let mut s = press(true);
        for (source, e) in [
            (1, event(Up, 0.)),
            (1, event(Other, 2.)),
            (5, event(Up, 2.)),
        ] {
            assert!(!s.consume(Some(source), e, |_| panic!()));
        }
        assert!(s.event(1, Some(2)).is_some());
    }
    #[test]
    fn found_while_opening_and_later_by_event() {
        let mut s = press(false);
        assert!(!s.current(Some(2), None));
        assert!(!s.current(Some(2), Some(event(Down, 2.))));
        assert!(s.current(Some(2), Some(down())));
        assert!(!s.current(Some(3), Some(down())));
        assert!(!s.current(None, Some(down())));
        assert_eq!(s.event(1, Some(3)), None);
        s.cancel(|_| ());
        s.dispatch(
            4,
            None,
            down(),
            |_| panic!(),
            |s| assert!(!s.current(Some(2), None)),
        );
    }
    fn release(opened: Option<usize>, path: &[Option<usize>]) -> bool {
        let mut opening = OpeningRow::new(opened, opened.is_some());
        path.iter().fold(false, |_, &row| opening.picks(row))
    }

    #[test]
    fn a_menu_over_its_button() {
        assert!(!release(Some(0), &[Some(0), Some(0)]));
        assert!(!release(Some(0), &[None]));
        assert!(release(Some(0), &[Some(1), Some(2)]));
        assert!(release(Some(0), &[None, Some(0)]));
    }

    #[test]
    fn a_menu_below_its_button() {
        assert!(release(None, &[Some(2)]));
        assert!(!release(None, &[None]));
    }

    #[test]
    fn a_press_on_the_padding_takes_the_first_row_reached() {
        let release = |path: &[Option<usize>]| {
            let mut opening = OpeningRow::new(None, true);
            path.iter().fold(false, |_, &row| opening.picks(row))
        };
        assert!(!release(&[None, Some(0), Some(0)]));
        assert!(release(&[Some(0), Some(2)]));
        assert!(release(&[Some(0), Some(2), Some(0)]));
    }

    #[test]
    fn a_menu_flipped_above_its_button() {
        let row = |y: f64| (100. ..184.).contains(&y).then(|| ((y - 100.) / 28.) as usize);
        assert!(!release(row(200.), &[row(203.)]));
        assert!(release(row(200.), &[row(170.)]));
        assert!(!release(row(175.), &[row(171.)]));
        assert!(release(row(175.), &[row(140.), row(175.)]));
    }

    #[test]
    fn only_frontmost_containing_level() {
        assert_eq!(opening_target(false, 3, |_| panic!(), |_| panic!()), None);
        let mut checked = Vec::new();
        let mut rows = Vec::new();
        assert_eq!(
            opening_target(
                true,
                3,
                |i| {
                    checked.push(i);
                    i < 2
                },
                |i| {
                    rows.push(i);
                    None
                }
            ),
            None
        );
        assert_eq!(checked, [2, 1]);
        assert_eq!(rows, [1]);
        assert_eq!(
            opening_target(true, 3, |i| i < 2, |_| Some(3)),
            Some((1, 3))
        );
        assert_eq!(opening_target(true, 2, |_| false, |_| panic!()), None);
    }
}
