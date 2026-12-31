use crate::{desktop_input::Screen, pointer::surface};
use loom_render::{Kind, geometry::Affine, page_paint::PagePaint};
use loom_runtime::{
    controls::Point,
    page::Surface,
    session::Input,
};
use std::collections::HashSet;

struct Art {
    name: String,
    place: Affine,
    width: f64,
    opacity: f64,
}

fn open(source: &str, right_to_left: bool) -> Screen {
    let mut screen = Screen::open(source, Surface { right_to_left, ..surface(200., 200.) });
    screen.page.set_scene_only(true);
    screen.surface.resources += 1;
    screen.frame();
    screen
}

fn plain(source: &str) -> Screen {
    open(source, false)
}

impl Screen {
    fn art(&mut self) -> Vec<Art> {
        let shown = self.page.snapshot().unwrap();
        let paint = PagePaint::new(shown.session);
        let mut art = Vec::new();
        paint
            .visit_controls(shown.layout, shown.display.drawing().unwrap(), true, |kind| kind == Kind::Media, |_, _, layer, place, opacity, hidden, _| {
                let name = paint.media_slot(&layer)?.unwrap().source.to_string();
                let frame = PagePaint::media_geometry(shown.layout, &layer)?.0;
                let (tx, ty) = place.apply(frame.x, frame.y);
                if !hidden {
                    art.push(Art { name, place: Affine { tx, ty, ..place }, width: frame.width, opacity });
                }
                Ok(())
            })
            .unwrap();
        art
    }

    fn painted(&mut self) -> Vec<String> {
        let line = |Art { name, place, width, opacity }: Art| {
            let scale = (place.a * place.d - place.b * place.c).abs().sqrt();
            format!("{name} at {} {} width {} alpha {opacity}", place.tx.round(), place.ty.round(), (width * scale).round())
        };
        self.art().into_iter().map(line).collect()
    }

    fn changes_to(&mut self, change: &str, after: f64) -> &mut Self {
        self.set("change", Input::Text(change));
        self.frame_at(self.now + after);
        self
    }

    fn tapped(&mut self, x: f64, y: f64) -> Vec<String> {
        self.take();
        self.click(x, y);
        self.frame();
        self.take()
    }
}

#[test]
fn a_change_is_painted_like_a_page_that_opens_with_it() {
    let source = |change: &str| format!(r#"
        state change = "{change}"
        ZStack {{
            Media("back").frame(width: 40, height: 40).zIndex(change == "raised" ? 1 : 0)
            VStack {{
                Media("front").frame(width: 40, height: 40)
                    .opacity(change == "faded" ? 0.5 : 1).hidden(change == "hidden")
                    .offset(x: change == "moved" ? 10 : 0).scale(change == "grown" ? 2 : 1).rotation(change == "turned" ? 90 : 0)
            }}.padding(leading: change == "padded" ? 30 : 0)
            if change == "added" {{ Media("extra").frame(width: 20, height: 20) }}
        }}.hidden(change == "empty")"#);
    for right_to_left in [false, true] {
        let mut screen = open(&source(""), right_to_left);
        let rest = screen.painted();
        assert_eq!(rest.len(), 2);
        let mut seen = HashSet::from([rest.clone()]);
        for change in ["raised", "faded", "hidden", "moved", "grown", "turned", "padded", "added", "empty"] {
            let fresh = open(&source(change), right_to_left).painted();
            assert!(seen.insert(fresh.clone()), "{change}");
            for (state, expected) in [(change, &fresh), ("", &rest)] {
                assert_eq!(&screen.changes_to(state, 1.).painted(), expected, "{change}");
                screen.frame_at(screen.now + 0.5);
                assert_eq!(&screen.painted(), expected, "{change}");
            }
        }
    }
}

#[test]
fn a_directional_image_is_mirrored_only_from_right_to_left() {
    let source = r#"ZStack { Media("arrow").frame(width: 40, height: 40).flipsForRightToLeft() }"#;
    assert_eq!(plain(source).painted(), ["arrow at 80 80 width 40 alpha 1"]);
    assert_eq!(open(source, true).painted(), ["arrow at 120 80 width 40 alpha 1"]);
}

#[test]
fn a_padded_image_turns_around_the_point_inside_its_padding() {
    for (modifier, right_to_left, expected) in [
        ("rotation(180)", false, "arrow at 140 120 width 40 alpha 1"),
        ("scale(0.5)", false, "arrow at 110 90 width 20 alpha 1"),
        ("anchor(.leading).scale(0.5)", false, "arrow at 100 90 width 20 alpha 1"),
        ("anchor(.leading).scale(0.5)", true, "arrow at 80 90 width 20 alpha 1"),
        ("flipsForRightToLeft()", true, "arrow at 100 80 width 40 alpha 1"),
    ] {
        let source = format!(r#"ZStack {{ Media("arrow").padding(leading: 40).frame(width: 80, height: 40).{modifier} }}"#);
        assert_eq!(open(&source, right_to_left).painted(), [expected], "{modifier}");
    }
}

#[test]
fn a_padded_image_takes_the_click_where_it_is_drawn() {
    let mut screen = plain(r#"ZStack { Media("arrow").padding(leading: 40).frame(width: 80, height: 40).scale(0.5).onTap { emit("tap") } }"#);
    assert_eq!(screen.painted(), ["arrow at 110 90 width 20 alpha 1"]);
    assert_eq!(screen.tapped(125., 100.), ["tap"]);
    for x in [135., 85.] {
        assert!(screen.tapped(x, 100.).is_empty(), "{x}");
    }
}

#[test]
fn the_topmost_shown_view_takes_the_click() {
    let source = |change: &str| format!(r#"
        state change = "{change}"
        ZStack {{
            Rect().frame(width: 100, height: 100).zIndex(change == "raised" ? 1 : 0).onTap {{ emit("back") }}
            Rect().frame(width: 100, height: 100).hidden(change == "hidden").offset(x: change == "moved" ? 90 : 0).scale(change == "shrunk" ? 0.1 : 1).onTap {{ emit("front") }}
        }}"#);
    let mut screen = plain(&source(""));
    assert_eq!(screen.tapped(55., 60.), ["front"]);
    for change in ["raised", "hidden", "moved", "shrunk"] {
        for (state, expected) in [(change, "back"), ("", "front")] {
            assert_eq!(screen.changes_to(state, 1.).tapped(55., 60.), [expected], "{change}");
        }
    }
    let mut mirrored = open(&source("moved"), true);
    assert_eq!(mirrored.tapped(55., 60.), ["front"]);
    assert_eq!(mirrored.tapped(100., 60.), ["back"]);
    assert!(mirrored.tapped(160., 60.).is_empty());
}

#[test]
fn only_the_frame_of_a_view_without_children_takes_the_click() {
    let mut screen = plain(r#"
        state change = ""
        ZStack(alignment: .topLeading) {
            VStack(alignment: .leading) {
                Rect().frame(width: 20, height: 20).offset(x: 60).onTap { emit("outside") }
            }.frame(width: 40, height: 40).onTap { emit("around") }
            VStack { }.frame(width: 10, height: 10).offset(y: 80).onTap { emit("empty") }
            if change == "shown" { Rect().frame(width: 200, height: 200).onTap { emit("cover") } }
        }.frame(width: 200, height: 200)"#);
    for (x, y, heard) in [(70., 10., "outside"), (50., 10., ""), (30., 30., "around"), (5., 85., "empty"), (15., 85., "")] {
        assert_eq!(screen.tapped(x, y).join(" "), heard, "{x} {y}");
    }
    assert_eq!(screen.changes_to("shown", 1.).tapped(50., 10.), ["cover"]);
}

#[test]
fn a_raised_view_in_a_block_covers_later_views() {
    let each = "for item in [1] key item {";
    for (opening, closing) in [("if shown {".to_owned(), "}"), (each.to_owned(), "}"), (format!("if shown {{ {each}"), "} }"), (each.to_owned(), "}.onMove { emit(\"move\") }")] {
        let mut screen = plain(&format!(r#"
            state shown = true
            ZStack {{
                {opening} Media("menu").frame(width: 40, height: 40).zIndex(1).onTap {{ emit("menu") }} {closing}
                Media("row").frame(width: 40, height: 40).onTap {{ emit("row") }}
            }}"#));
        assert_eq!(screen.painted(), ["row at 80 80 width 40 alpha 1", "menu at 80 80 width 40 alpha 1"], "{opening}{closing}");
        assert_eq!(screen.tapped(100., 100.), ["menu"], "{opening}{closing}");
    }
}

#[test]
fn a_raised_row_covers_later_rows_of_its_loop() {
    let mut screen = plain(r#"ZStack { for name in ["first", "second"] key name { Media(name).frame(width: 40, height: 40).zIndex(name == "first" ? 1 : 0) } }"#);
    assert_eq!(screen.painted(), ["second at 80 80 width 40 alpha 1", "first at 80 80 width 40 alpha 1"]);
}

#[test]
fn scrolling_moves_the_paint_and_the_clicks_together() {
    for horizontal in [false, true] {
        let (axis, stack, width, height) = if horizontal { ("horizontal", "HStack", 150, 200) } else { ("vertical", "VStack", 200, 150) };
        let turned = |along: f64| if horizontal { (along, 10.) } else { (10., along) };
        let drawn = |name: &str, offset: i32| {
            let (x, y) = if horizontal { (offset, 0) } else { (0, offset) };
            format!("{name} at {x} {y} width {width} alpha 1")
        };
        for look in ["", ".shadow()", r#".pathData("M0 0 L200 0 L200 200 Z")"#] {
            let media = ["a", "b", "c"].map(|name| format!(r#"Media("{name}").frame(width: {width}, height: {height}).onTap {{ emit("{name}") }}"#)).join("\n");
            let mut screen = plain(&format!("ScrollView(.{axis}) {{ {stack}(spacing: 0) {{ {media} }} }}{look}"));
            assert_eq!(screen.painted(), [drawn("a", 0), drawn("b", 150)], "{axis} {look}");
            assert_eq!(screen.tapped(10., 10.), ["a"], "{axis} {look}");
            let (dx, dy) = if horizontal { (-160., 0.) } else { (0., -160.) };
            screen.scroll(Point { x: 10., y: 10. }, dx, dy, true);
            screen.frame_at(1.);
            assert_eq!(screen.painted(), [drawn("a", -160), drawn("b", -10), drawn("c", 140)], "{axis} {look}");
            for (along, heard) in [(10., "b"), (145., "c")] {
                let (x, y) = turned(along);
                assert_eq!(screen.tapped(x, y), [heard], "{axis} {look}");
            }
        }
    }
}

#[test]
fn a_perspective_moves_the_far_edge_closer_to_the_anchor() {
    let face = |perspective: u32| {
        plain(&format!(r#"
            ZStack {{ ZStack {{ Media("face").frame(width: 100, height: 40) }}.frame(width: 100, height: 40).anchor("leading").rotation3D(60, perspective: {perspective}) }}.frame(width: 200, height: 200)"#))
            .art().remove(0).place
    };
    let (near, far) = (face(100), face(0));
    for (value, expected) in [(far.a, 0.5), (far.b, 0.), (far.c, 0.), (far.d, 1.), (far.tx, 50.), (far.ty, 80.)] {
        assert!((value - expected).abs() < 1e-9, "{value} {expected}");
    }
    assert!((near.a - far.a).abs() > 0.01);
    let depth = 1. + 50. * 60_f64.to_radians().sin() / 100.;
    let center = near.apply(50., 20.);
    let expected = [50. + 25. / depth, 50. + 25. / (2. - depth)];
    assert!(expected.iter().any(|x| (center.0 - x).abs() < 1e-9) && (center.1 - 100.).abs() < 1e-9, "{center:?} {expected:?}");
}

#[test]
fn a_flipped_card_shows_and_clicks_one_side() {
    let mut screen = plain(r#"
        state angle = 0.0
        ZStack {
            Media("front").frame(width: 100, height: 40).rotation3D(angle).backface(false).onTap { emit("front") }
            Media("back").frame(width: 100, height: 40).rotation3D(angle + 180).backface(false).onTap { emit("back") }
        }.frame(width: 200, height: 200)"#);
    for (angle, side) in [(0., "front"), (180., "back"), (300., "front")] {
        screen.set("angle", Input::Double(angle));
        screen.frame_at(angle);
        assert_eq!(screen.art().into_iter().map(|art| art.name).collect::<Vec<_>>(), [side], "{angle}");
        assert_eq!(screen.tapped(100., 100.), [side], "{angle}");
    }
    assert!(screen.tapped(55., 100.).is_empty());
    assert_eq!(screen.tapped(80., 100.), ["front"]);
}

#[test]
fn a_dragged_view_with_an_animation_stays_under_the_pointer() {
    let mut screen = plain(r#"
        state pos = 0
        ZStack(alignment: .topLeading) {
            ZStack { Media("face").frame(width: 40, height: 40) }.frame(width: 40, height: 40)
                .offset(x: pos).animation(duration: 1, curve: "linear").onDrag { pos = ended ? 0 : dx }
        }.fillWidth().fillHeight()"#);
    let left = |screen: &mut Screen, now: f64| {
        screen.frame_at(now);
        screen.art().remove(0).place.tx
    };
    screen.down(20., 20.);
    screen.drag_to(80., 20.);
    assert!((left(&mut screen, 0.1) - 60.).abs() < 0.001);
    screen.up(80., 20.);
    assert!((left(&mut screen, 0.1) - 60.).abs() < 0.001);
    assert!((left(&mut screen, 0.6) - 30.).abs() < 0.001);
    screen.down(20., 20.);
    screen.drag_to(40., 20.);
    assert!((left(&mut screen, 0.8) - 20.).abs() < 0.001);
}
