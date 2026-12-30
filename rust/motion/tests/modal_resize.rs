use loom_motion::{
    Rect, Size,
    modal::resize::{Place, Resize, resize},
};

const WINDOW: Size = Size { width: 400., height: 300. };
const CONTENT: Size = Size { width: 100., height: 50. };
const CENTRE: Rect = Rect::new(150., 125., 100., 50.);

fn moved(animated: bool, opening: bool, place: Place) -> Option<(Rect, Option<f64>)> {
    let answer = resize(CONTENT, animated, opening, Place { bounds: WINDOW, ..place });
    answer.moves.then(|| (answer.container, answer.animates.then_some(answer.duration)))
}

fn sheet(width: f64, height: f64, top: bool, bottom: bool) -> Rect {
    let bounds = Size { width: 320., height: 240. };
    resize(Size { width, height }, false, false, Place { bounds, sheet: true, top, bottom, ..Place::default() }).container
}

fn document(width: f64, height: f64, animated: bool, opening: bool) -> (Size, bool) {
    let Resize { content, animates, .. } = resize(Size { width, height }, animated, opening, Place::default());
    (content, animates)
}

#[test]
fn resizing_moves_to_the_centre_and_keeps_an_equal_frame() {
    assert_eq!(moved(true, false, Place::default()), Some((CENTRE, Some(0.2))));
    assert_eq!(moved(true, true, Place::default()), Some((CENTRE, None)));
    assert_eq!(moved(false, false, Place::default()), Some((CENTRE, None)));
    assert_eq!(moved(true, false, Place { current: CENTRE, ..Place::default() }), None);
    let bordered = Rect::new(149., 124., 102., 52.);
    assert_eq!(moved(false, false, Place { bordered: true, ..Place::default() }), Some((bordered, None)));
}

#[test]
fn a_sheet_sticks_to_its_edge() {
    let bottom = Place { sheet: true, bottom: true, ..Place::default() };
    assert_eq!(moved(false, false, bottom), Some((Rect::new(150., 250., 100., 50.), None)));
}

#[test]
fn sheets_keep_to_their_edge_and_inside_the_window() {
    assert_eq!(sheet(400., 200., false, true), Rect::new(0., 40., 320., 200.));
    assert_eq!(sheet(241., 120., true, false), Rect::new(40., 0., 241., 120.));
    assert_eq!(sheet(200., 101., false, false), Rect::new(60., 70., 200., 101.));
    assert_eq!(sheet(200., 500., true, false), Rect::new(60., 0., 200., 240.));
}

#[test]
fn a_document_keeps_the_size_above_the_smallest_page() {
    assert_eq!(document(320., 260., true, false), (Size { width: 320., height: 260. }, true));
    assert_eq!(document(340., 300., true, false), (Size { width: 340., height: 300. }, true));
    assert_eq!(document(0., -5., false, false).0, Size { width: 2., height: 2. });
    assert_eq!(document(-10., 0., true, true), (Size { width: 2., height: 2. }, false));
}

#[test]
fn a_document_does_not_animate_while_it_still_grows_from_its_control() {
    assert!(!document(320., 260., true, true).1);
    assert!(!document(320., 260., false, false).1);
}
