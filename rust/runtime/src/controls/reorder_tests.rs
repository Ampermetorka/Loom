use super::super::gesture::{Reach, Targets};
use super::*;
use crate::layout::tree::Kind;
fn p(x: f64, y: f64) -> Point {
    Point { x, y }
}
fn drag(flags: usize) -> Drag {
    Drag::new(
        1,
        0..=9,
        p(20., 50.),
        Frame {
            x: 0.,
            y: 40.,
            width: 100.,
            height: 40.,
        },
        Mode {
            horizontal: flags & 1 != 0,
            hold: flags & 2 != 0,
            grid: flags & 4 != 0,
            lazy: flags & 8 != 0,
        },
    )
    .unwrap()
}
#[test]
fn lifts_outside_row() {
    let mut rows = drag(0);
    assert!(!rows.starts_lift(p(500., 79.)));
    assert!(rows.starts_lift(p(20., 80.)));
    assert!(rows.starts_lift(p(20., 39.)));
    let mut strip = drag(1);
    assert!(!strip.starts_lift(p(99., 500.)));
    assert!(strip.starts_lift(p(100., 50.)));
}
#[test]
fn lifts_grid_past_four_points() {
    let mut cell = drag(4);
    assert!(!cell.starts_lift(p(24., 50.)));
    assert!(cell.starts_lift(p(23., 53.)));
}
#[test]
fn held_only_while_still() {
    let mut still = drag(2);
    assert!(!still.starts_lift(p(22., 48.)));
    assert!(still.finish_hold());
    assert_eq!(still.down, p(22., 48.));
    let mut moved = drag(2);
    assert!(!moved.starts_lift(p(20., 90.)));
    assert!(!moved.finish_hold());
    assert_eq!(moved.down, p(20., 50.));
}
#[test]
fn follows_axis_and_clamps() {
    let current = p(7., 40.);
    for (axis, point, start, expected) in [
        (0, p(90., 60.4), None, p(7., 50.)),
        (0, p(90., -90.), None, p(7., 0.)),
        (0, p(90., -90.), Some(-30.), p(7., -30.)),
        (1, p(-40., 0.), None, p(-60., 40.)),
        (1, p(-40., 0.), Some(12.), p(12., 40.)),
    ] {
        assert_eq!(drag(axis).position(point, current, start), expected)
    }
}
#[test]
fn grid_follows_both_axes() {
    let mut cell = drag(4);
    cell.lift(p(10., 40.));
    assert_eq!(
        cell.position(p(-20., -20.), Point::default(), Some(0.)),
        p(-30., -30.)
    );
}
#[test]
fn first_ordinary_step_springs() {
    let mut row = drag(0);
    assert!(row.springs());
    assert!(!row.springs());
    assert!(!drag(4).springs());
    assert!(!drag(3).springs());
    assert!(drag(2).springs());
}
#[test]
fn autoscroll_only_outside() {
    let f = Frame {
        x: 10.,
        y: 100.,
        width: 200.,
        height: 300.,
    };
    assert_eq!(
        [90., 100., 425.].map(|y| drag(0).autoscroll(p(0., y), f)),
        [-10., 0., 25.]
    );
    assert_eq!(
        [0., 215.].map(|x| drag(1).autoscroll(p(x, 0.), f)),
        [-10., 5.]
    );
}
#[test]
fn stay_in_range_and_stop_at_lazy_barrier() {
    let mut d = drag(0);
    d.range = 1..=3;
    assert_eq!(d.destination(9, |_| false), 3);
    assert_eq!(d.destination(0, |_| false), 1);
    let mut visited = Vec::new();
    let d = drag(8);
    assert_eq!(
        d.destination(6, |i| {
            visited.push(i);
            i != 4
        }),
        3
    );
    assert_eq!(visited, [2, 3, 4]);
    assert_eq!(d.destination(0, |_| true), 0);
    assert_eq!(d.destination(1, |_| panic!()), 1);
}
#[test]
fn lazy_row_checks_the_next_neighbor_before_advancing() {
    for (target, hole, next) in [(1, 6, Some(5)), (1, 3, None), (12, 5, Some(6))] {
        let mut row = drag(8);
        row.range = 3..=9;
        row.hole = hole;
        let mut asked = None;
        assert_eq!(row.destination(target, |i| { asked = Some(i); false }), hole);
        assert_eq!(asked, next);
    }
    let mut row = drag(0);
    row.range = 3..=9;
    row.hole = 5;
    assert_eq!(row.destination(12, |_| panic!()), 9);
    let list = Mode { lazy: true, ..Mode::default() };
    assert_eq!(list.target(p(20., 32.), Some(100.), p(3., 5.), &[], 0, |point| {
        assert_eq!(point, p(77., 27.));
        Some(0)
    }), Some(0));
}

#[test]
fn movable_ranges() {
    let sections = [40, 60];
    for (fixed, expected) in [(46, 41..=45), (44, 45..=59)] {
        let loaded = |i| (44..=46).contains(&i).then_some(i != fixed);
        assert_eq!(movable_range(45, 100, 2, Some(&sections), loaded), Some(expected));
    }
    assert_eq!(movable_range(40, 100, 2, Some(&[40]), |_| Some(true)), None);
    assert_eq!(movable_range(0, 2, 1, None, |i| (i == 1).then_some(true)), None);
    for (index, reach, expect) in [
        (3, usize::MAX, Some(0..=5)),
        (3, 1, Some(2..=4)),
        (5, 1, Some(4..=5)),
        (6, 1, None),
    ] {
        assert_eq!(
            movable_range(index, 8, reach, None, |i| Some(i != 6)),
            expect
        )
    }
    let headers = [0, 5, 11];
    assert_eq!(
        movable_range(8, 15, 2, Some(&headers), |i| (i == 8).then_some(true)),
        Some(6..=10)
    );
    assert_eq!(
        movable_range(5, 15, 2, Some(&headers), |_| Some(true)),
        None
    );
}
#[test]
fn waiting_dragging_and_landing() {
    let mut row = Row::new(drag(0));
    assert_eq!(row.drag.phase(), Phase::Waiting);
    assert!(row.lift(Some(1), None, Point::default(), &[]));
    assert_eq!(row.drag.phase(), Phase::Dragging);
    assert!(!row.drag.moved());
    row.moved_to(3, None);
    assert!(row.drag.moved());
    row.drag.land();
    assert_eq!(row.drag.phase(), Phase::Landing);
    row.moved_to(1, None);
    assert!(!row.drag.moved());
}
#[test]
fn accessible_moves_only_in_range() {
    let moves = |i, r| {
        actions(i, r, false, |_| None)
            .map(|v| v.1)
            .collect::<Vec<_>>()
    };
    assert_eq!(moves(1, 0..=2), [-1, 1]);
    assert_eq!(moves(0, 0..=2), [1]);
    assert_eq!(moves(2, 0..=2), [-1]);
    assert!(moves(0, 0..=0).is_empty());
    assert_eq!(
        actions(2, 1..=3, true, |key| Some(
            if key == "VoiceOver.Common.MoveEarlier" {
                "Früher"
            } else {
                assert_eq!(key, "VoiceOver.Common.MoveLater");
                key
            }
            .to_owned()
        ))
        .collect::<Vec<_>>(),
        [("Früher".to_owned(), -1), ("Move Later".to_owned(), 1)]
    );
    assert_eq!(
        actions(2, 1..=3, false, |key| (key != "VoiceOver.Common.MoveUp")
            .then(String::new))
        .collect::<Vec<_>>(),
        [("Move Up".to_owned(), -1), (String::new(), 1)]
    );
}
#[test]
fn accessibility_rechecks_range() {
    let offered = actions(4, 4..=6, false, |_| None).collect::<Vec<_>>();
    assert_eq!(offered, [("Move Down".to_owned(), 1)]);
    let delta = offered[0].1;
    assert_eq!(offset(5, delta, &(4..=6)), Some(6));
    assert_eq!(offset(5, delta, &(4..=5)), None);
    assert_eq!(offset(6, delta, &(4..=6)), None);
}
#[test]
fn new_order_ends_busy_row_reverts_until_landing() {
    for order in [
        &[3, 2, 1, 0][..],
        &[1, 2, 3],
        &[4, 0, 1, 2, 3],
        &[1, 2, 0, 3],
    ] {
        let mut d = drag(0);
        d.hole = 0;
        d.from = 0;
        let mut row = Row::new(d);
        assert!(row.lift(Some(0), None, Point::default(), &[]));
        row.moved_to(2, Some(&[1, 2, 0, 3]));
        assert_eq!(row.drag.fate(true, true), Fate::Revert);
        row.drag.land();
        assert_eq!(row.drag.fate(true, true), Fate::Continue);
        let current = row.current(order.iter().position(|&id| id == 0), Some(order));
        assert_eq!(
            row.drag.fate(false, current),
            if current { Fate::Continue } else { Fate::End }
        );
        assert_eq!(
            row.finish(true, current),
            (order == [1, 2, 0, 3]).then_some((0, 2))
        );
    }
}
#[test]
fn finger_chooses_control_first() {
    for kind in [
        Kind::Slider,
        Kind::StepSlider,
        Kind::ChartPreview,
        Kind::ColorPicker,
    ] {
        for disabled in [true, false] {
            let t = Targets {
                control: Some((kind, disabled)),
                movable_row: true,
                ..Targets::default()
            };
            assert_eq!(
                t.reach(),
                if disabled {
                    Reach::Scroll
                } else {
                    Reach::Immediate
                }
            )
        }
    }
    let mut t = Targets {
        draggable: true,
        ..Targets::default()
    };
    assert_eq!(t.reach(), Reach::Immediate);
    t.menu = true;
    assert_eq!(t.reach(), Reach::AfterHold);
    t.long_press = true;
    assert_eq!(t.reach(), Reach::PressImmediate);
    t.scrolling = true;
    assert_eq!(t.reach(), Reach::AfterHold);
    (t.scrolling, t.long_press) = (false, false);
    t.yields = true;
    t.below_control = true;
    assert_eq!(t.reach(), Reach::Scroll);
    t.movable_row = true;
    assert_eq!(t.reach(), Reach::AfterHold);
    t.control = Some((Kind::TextField, false));
    assert_eq!(t.reach(), Reach::Scroll);
}

#[test]
fn autoscroll_pulls_only_near_an_edge_and_only_where_it_can_go_on() {
    let frame = Frame {
        x: 0.,
        y: 0.,
        width: 400.,
        height: 300.,
    };
    let steps = |value: f64| -> Vec<f64> {
        let scroll = ScrollPosition {
            value,
            furthest: 1760.,
            viewport: 300.,
            page_length: 216.,
            horizontal: false,
            sticks_to_bottom: false,
        };
        [-1., 30., 60., 90., 100., 200., 260., 280., 299., 301.]
            .into_iter()
            .map(|y| Autoscroll::step(scroll, [60., 0.], [0., 0.], p(50., y), frame).round())
            .collect()
    };
    assert_eq!(steps(500.), [0., -24., -24., -6., 0., 0., 0., 12., 23., 0.]);
    assert_eq!(steps(0.), [0., 0., 0., 0., 0., 0., 0., 12., 23., 0.]);
    assert_eq!(steps(1760.), [0., -24., -24., -6., 0., 0., 0., 0., 0., 0.]);
    let scroll = ScrollPosition {
        value: 500.,
        furthest: 1760.,
        viewport: 300.,
        page_length: 216.,
        horizontal: false,
        sticks_to_bottom: false,
    };
    assert_eq!(Autoscroll::step(scroll, [60., 0.], [0., 0.], p(401., 280.), frame), 0.);
    assert_eq!(Autoscroll::step(scroll, [60., 0.], [0., 0.], p(400., 280.), frame), 0.);
    assert_eq!(Autoscroll::step(scroll, [60., 0.], [0., 0.], p(50., 300.), frame), 0.);
}

#[test]
fn autoscroll_respects_scroller_insets_narrow_zones_and_horizontal_axis() {
    let vertical = ScrollPosition {
        value: 100.,
        furthest: 500.,
        viewport: 300.,
        page_length: 200.,
        horizontal: false,
        sticks_to_bottom: false,
    };
    let frame = Frame {
        x: 10.,
        y: 20.,
        width: 400.,
        height: 300.,
    };
    assert_eq!(
        Autoscroll::step(vertical, [20., 10.], [80., 30.], p(50., 130.), frame).round(),
        -6.
    );
    assert_eq!(
        Autoscroll::step(vertical, [20., 10.], [80., 30.], p(50., 140.), frame),
        0.
    );
    assert_eq!(
        Autoscroll::step(vertical, [20., 10.], [80., 30.], p(50., 250.), frame),
        0.
    );
    assert_eq!(
        Autoscroll::step(vertical, [20., 10.], [80., 30.], p(50., 270.), frame).round(),
        12.
    );
    let horizontal = ScrollPosition {
        value: 5.,
        furthest: 500.,
        viewport: 80.,
        page_length: 80.,
        horizontal: true,
        sticks_to_bottom: false,
    };
    let narrow = Frame {
        x: 0.,
        y: 0.,
        width: 80.,
        height: 200.,
    };
    assert_eq!(Autoscroll::distance(20., 0., 80., Autoscroll::EDGE), 0.);
    assert_eq!(Autoscroll::distance(10., 0., 80., Autoscroll::EDGE), -10.);
    assert_eq!(Autoscroll::step(horizontal, [0.; 2], [0.; 2], p(10., 50.), narrow), -5.);
    assert_eq!(Autoscroll::step(horizontal, [0.; 2], [0.; 2], p(70., 50.), narrow), 6.);
}

