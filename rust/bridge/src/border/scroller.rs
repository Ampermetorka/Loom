use super::Scroller;
use crate::scroll::{ScrollBar, test_bar};
use loom_runtime::controls::scroll::ScrollerPress;

fn scroller() -> ScrollBar {
    test_bar(10., 200., 300., 1200.)
}

#[test]
fn visible_share_and_minimum_length() {
    assert_eq!(Scroller::from(scroller()).length(0.), 50.);
    assert_eq!(Scroller::from(scroller()).length(900.), 50.);
    assert_eq!(Scroller::from(test_bar(0., 200., 200., 100_000.)).length(0.), 24.);
    assert_eq!(Scroller::from(test_bar(0., 6., 200., 1000.)).length(0.), 6.);
}

#[test]
fn overscroll_squeezes() {
    for (offset, length) in [(-10., 40.), (915., 35.), (-500., 8.)] {
        assert_eq!(Scroller::from(scroller()).length(offset), length);
    }
    assert_eq!(Scroller::from(test_bar(0., 6., 200., 1000.)).length(-500.), 6.);
}

#[test]
fn stays_in_track() {
    for (offset, position) in [(-30., 10.), (450., 85.), (2000., 160.)] {
        assert_eq!(Scroller::from(scroller()).position(offset, 50.), position);
    }
}

#[test]
fn drag_preserves_grab() {
    for (point, offset) in [(110., 450.), (0., 0.), (500., 900.)] {
        assert_eq!(Scroller::from(scroller()).offset(point, 0.5, 50.), offset);
    }
    let short = test_bar(0., 24.5, 30., 90.);
    assert_eq!(Scroller::from(short).offset(0.5, 0., 24.), 30.);
}

#[test]
fn press_pages_jumps_or_grabs() {
    for (point, jumps, grab, moves) in [
        (85., false, 0., false),
        (95., true, 0.2, false),
        (135., false, 1., false),
        (40., true, 0.5, true),
    ] {
        let press = Scroller::press(point, 85., 50., jumps, 276.);
        assert_eq!(press, ScrollerPress::Holds { grab, moves });
    }
    for (point, distance) in [(40., -276.), (136., 276.)] {
        let press = Scroller::press(point, 85., 50., false, 276.);
        assert_eq!(press, ScrollerPress::Pages(distance));
    }
}

#[test]
fn overflow_exceeds_one_point() {
    assert!(!Scroller::from(test_bar(0., 200., 200., 201.)).needed());
    assert!(Scroller::from(test_bar(0., 200., 200., 202.)).needed());
}
