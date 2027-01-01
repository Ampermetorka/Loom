use super::stage::Stage;
use loom_runtime::model::Frame;
use loom_runtime::session::Input;

const PAGE: &str = r#"
    state anchor = "target"
    state open = true
    state side = "above"
    state wide = 60
    state left = 70
    state top = 90
    state there = true
    state hidden = false
    state place = ["shown": false, "side": "above", "tail": 0, "x": 0, "y": 0]
    ZStack(alignment: .topLeading) {
        ScrollView {
            ZStack(alignment: .topLeading) {
                Rect().frame(width: 20, height: 400)
                if there {
                    Rect().frame(width: 40, height: 20).offset(x: left, y: top).hidden(hidden).id("target")
                }
            }.frame(width: 200, height: 400, alignment: .topLeading)
        }.fillWidth().fillHeight().id("list")
        if open {
            Image("hint").frame(width: wide, height: 30).id("hint")
                .tooltip(at: anchor, side: side, gap: 4, edge: 10, place: $place)
                .opacity(place.shown ? 1 : 0)
                .offset(x: place.x, y: place.y)
        }
    }.fillWidth().fillHeight()
"#;

fn place(stage: &Stage) -> String {
    stage.value("place")
}

fn hint(stage: &Stage) -> Option<Frame> {
    stage.art().into_iter().find(|picture| picture.name == "hint" && picture.alpha > 0.).map(|picture| picture.frame)
}

fn shown(side: &str, tail: i64, x: i64, y: i64) -> String {
    format!("{{shown: true, side: {side}, tail: {tail}, x: {x}, y: {y}}}")
}

#[test]
fn a_hint_finds_its_element_on_every_side() {
    let mut stage = Stage::ready(PAGE);
    for (time, side, x, y) in [(1., "above", 65, 56), (2., "below", 65, 114), (3., "leading", 16, 85), (4., "trailing", 114, 85)] {
        stage.draw(time, &[("side", Input::Text(side)), ("wide", Input::Int(50))]);
        let found = place(&stage);
        assert_eq!(found, shown(side, 0, x, y));
        assert_eq!(hint(&stage), Some(Frame { x: x as f64, y: y as f64, width: 50., height: 30. }), "{side}");
        assert_eq!(stage.draw(time + 0.5, &[]), None);
        assert_eq!(place(&stage), found);
    }
}

const HIDDEN: &str = "{shown: false, side: above, tail: 0, x: 0, y: 0}";

#[test]
fn a_hint_follows_its_element_through_scrolling_and_goes_when_it_is_out_of_sight() {
    let mut stage = Stage::ready(PAGE);
    assert_eq!(place(&stage), shown("above", 0, 60, 56));
    stage.scroll("list", 30.);
    stage.draw(1., &[]);
    assert_eq!(place(&stage), shown("above", 0, 60, 26));
    stage.scroll("list", 60.);
    stage.draw(2., &[]);
    assert_eq!(place(&stage), shown("below", 0, 60, 54));
    stage.scroll("list", 100.);
    stage.draw(3., &[]);
    assert_eq!(place(&stage), shown("below", 0, 60, 14));
    stage.scroll("list", 110.);
    stage.draw(4., &[]);
    assert_eq!((place(&stage).as_str(), hint(&stage)), (HIDDEN, None));
    stage.scroll("list", 0.);
    stage.draw(5., &[]);
    assert_eq!(place(&stage), shown("above", 0, 60, 56));
}

#[test]
fn a_hint_goes_with_its_element() {
    for (state, gone, back) in [("there", false, true), ("hidden", true, false)] {
        let mut stage = Stage::ready(PAGE);
        stage.draw(1., &[(state, Input::Bool(gone))]);
        assert_eq!((place(&stage).as_str(), hint(&stage)), (HIDDEN, None), "{state}");
        stage.draw(2., &[(state, Input::Bool(back))]);
        assert_eq!(place(&stage), shown("above", 0, 60, 56), "{state}");
        stage.draw(3., &[("anchor", Input::Text("nobody"))]);
        assert_eq!(place(&stage), HIDDEN, "{state}");
    }
}

#[test]
fn a_hint_moves_with_its_element_and_with_a_new_size() {
    let mut stage = Stage::ready(PAGE);
    stage.draw(1., &[("wide", Input::Int(100))]);
    assert_eq!(place(&stage), shown("above", 0, 40, 56));
    stage.draw(2., &[("left", Input::Int(150)), ("top", Input::Int(20))]);
    assert_eq!(place(&stage), shown("below", 30, 90, 44));
    stage.size = [160., 200.];
    stage.draw(3., &[]);
    assert_eq!(place(&stage), shown("below", 55, 50, 44));
    stage.size = [140., 200.];
    stage.draw(4., &[]);
    assert_eq!(place(&stage), HIDDEN);
}

#[test]
fn a_hint_stands_at_a_place_the_app_names() {
    let mut stage = Stage::ready(PAGE);
    let rect = |x, y| [("x", Input::Double(x)), ("y", Input::Double(y)), ("width", Input::Int(20)), ("height", Input::Int(10))];
    stage.draw(1., &[("anchor", Input::Record(&rect(90., 60.)))]);
    assert_eq!(place(&stage), shown("above", 0, 70, 26));
    stage.draw(2., &[("anchor", Input::Record(&rect(180., 20.)))]);
    assert_eq!(place(&stage), shown("below", 30, 130, 34));
    stage.draw(3., &[("anchor", Input::Record(&rect(90., 60.)[..3]))]);
    assert_eq!(place(&stage), HIDDEN);
    stage.draw(4., &[("anchor", Input::Null)]);
    assert_eq!(place(&stage), HIDDEN);
}

#[test]
fn a_hint_stands_right_to_left() {
    let mut stage = Stage::open(PAGE);
    stage.right_to_left = true;
        for (time, side, left, x, y, found) in [
        (0., "above", 70, 80., 56., ("above", 0)),
        (1., "below", 70, 80., 114., ("below", 0)),
        (2., "leading", 40, 56., 85., ("trailing", 0)),
        (3., "leading", 90, 114., 85., ("leading", 0)),
        (4., "trailing", 40, 56., 85., ("trailing", 0)),
        (5., "above", 0, 130., 56., ("above", 20)),
        (6., "above", 160, 10., 56., ("above", -20)),
    ] {
        stage.draw(time, &[("side", Input::Text(side)), ("left", Input::Int(left))]);
        assert_eq!(hint(&stage), Some(Frame { x, y, width: 60., height: 30. }), "{side} {left} {}", place(&stage));
        assert!(place(&stage).contains(&format!("side: {}, tail: {},", found.0, found.1)), "{side} {left}");
    }
}

#[test]
fn a_still_hint_asks_for_no_frames() {
    let mut stage = Stage::ready(PAGE);
    assert_eq!((stage.draw(1., &[]), stage.due()), (None, None));
    stage.draw(2., &[("open", Input::Bool(false))]);
    assert_eq!((hint(&stage), stage.wake(), stage.due()), (None, None, None));
}
