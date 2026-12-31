use crate::{desktop_input::Screen, pointer::surface};
use loom_runtime::{
    controls::{Point, batch::Input as Touch},
    model::Frame,
    page::Surface,
    session::Input,
};

fn open(views: &str, right_to_left: bool) -> Screen {
    let source = format!(r#"
        state y = 0
        state turned = false
        ZStack(alignment: .topLeading) {{
            ScrollView(offset: $y) {{ Rect().frame(height: 2000).fillWidth().onTap {{ emit("page") }} }}.fillWidth().fillHeight().id("scroll")
            {views}
        }}.fillWidth().fillHeight()"#);
    Screen::open(&source, Surface { right_to_left, ..surface(200., 300.) })
}

fn frame(x: f64, y: f64, width: f64, height: f64) -> Frame {
    Frame { x, y, width, height }
}

impl Screen {
    fn scrolled(&mut self, to: f64) {
        let by = self.offset("scroll").y - to;
        self.scroll(Point { x: 199., y: 299. }, 0., by, true);
        self.frame_at(self.now + 0.001);
        assert_eq!(self.offset("scroll").y, to);
    }

    fn path_place(&mut self, id: &str) -> Frame {
        let instance = self.page.named_instance(id).unwrap();
        self.page.scroll_frame(instance, None).unwrap().unwrap()
    }

    fn taps(&mut self, x: f64, y: f64) -> Vec<String> {
        self.take();
        self.click_again(x, y, 1);
        self.frame();
        self.take()
    }
}

#[test]
fn a_view_with_a_fixed_offset_is_clicked_where_the_path_puts_it_at_every_scroll() {
    let mut page = open(r#"
        Rect().frame(width: 40, height: 20).offset(x: 10, y: 100).scrollPath(offset: 0, at: [0, 200], x: [10, 50], y: [100, 0], scale: [1, 0.5]).onTap { emit("view") }.id("view")
    "#, false);
    for (offset, place) in [
        (0., frame(10., 100., 40., 20.)), (100., frame(30., 50., 30., 15.)), (200., frame(50., 0., 20., 10.)), (900., frame(50., 0., 20., 10.)),
        (0., frame(10., 100., 40., 20.)),
    ] {
        page.scrolled(offset);
        assert_eq!(page.path_place("view"), place, "{offset}");
        let (right, bottom) = (place.x + place.width, place.y + place.height);
        assert_eq!(page.taps(right - 1., bottom - 1.), ["view"], "{offset}");
        assert_eq!(page.taps(right + 1., bottom + 1.), ["page"], "{offset}");
    }
}

#[test]
fn a_view_that_a_path_shrinks_to_nothing_takes_no_click() {
    let mut page = open(r#"Rect().frame(width: 40, height: 40).scrollPath(offset: 0, at: [0, 100], scale: [1, 0]).onTap { emit("view") }"#, false);
    for (offset, heard) in [(0., "view"), (50., "view"), (100., "page")] {
        page.scrolled(offset);
        assert_eq!(page.taps(1., 1.), [heard], "{offset}");
    }
}

#[test]
fn a_view_placed_from_the_offset_is_not_moved_twice() {
    let mut page = open(r#"
        Rect().frame(width: 40, height: 20).anchor(.topLeading).scale(1 - clamp(y / 200, 0, 1) * 0.5).opacity(1 - clamp(y / 200, 0, 1) * 0.5).offset(x: 10, y: max(8, 108 - y))
            .scrollPath(offset: y, at: [-1000, 0, 100, 200], x: [10, 10, 10, 10], y: [1108, 108, 8, 8], scale: [1, 1, 0.75, 0.5], opacity: [1, 1, 0.75, 0.5]).id("view")
    "#, false);
    for (offset, y, scale) in [(50., 58., 0.875), (100., 8., 0.75), (200., 8., 0.5), (0., 108., 1.)] {
        page.scrolled(offset);
        assert_eq!(page.path_place("view"), frame(10., y, 40. * scale, 20. * scale), "{offset}");
    }
}

#[test]
fn a_view_that_the_path_brings_out_of_its_parent_is_clicked() {
    let mut page = open(r#"
        ZStack(alignment: .topLeading) { Rect().frame(width: 20, height: 20).scrollPath(offset: 0, at: [0, 100], x: [0, 60], y: [0, 40]).onTap { emit("view") } }.frame(width: 30, height: 30).offset(x: 10, y: 100)
    "#, false);
    assert_eq!(page.taps(80., 150.), ["page"]);
    page.scrolled(100.);
    assert_eq!(page.taps(80., 150.), ["view"]);
    assert_eq!(page.taps(20., 110.), ["page"]);
}

#[test]
fn a_path_goes_the_other_way_in_a_right_to_left_interface() {
    let mut page = open(r#"
        Rect().frame(width: 40, height: 20).offset(x: 10, y: 100).scrollPath(offset: 0, at: [0, 200], x: [10, 50], y: [100, 0], scale: [1, 0.5]).onTap { emit("view") }.id("view")
    "#, true);
    assert_eq!(page.path_place("view"), frame(150., 100., 40., 20.));
    page.scrolled(100.);
    assert_eq!(page.path_place("view"), frame(140., 50., 30., 15.));
    assert_eq!(page.taps(141., 51.), ["view"]);
    assert_eq!(page.taps(139., 51.), ["page"]);
}

#[test]
fn a_path_turns_with_the_direction_of_the_page_around_it() {
    let mut page = open(r#"
        ZStack(alignment: .topLeading) {
            Rect().frame(width: 40, height: 20).offset(x: 10, y: 100).scrollPath(offset: 0, at: [0, 200], x: [10, 50], y: [100, 0], scale: [1, 0.5]).id("view")
        }.fillWidth().fillHeight().layoutDirection(turned ? .rightToLeft : .leftToRight)
    "#, true);
    page.scrolled(100.);
    for (turned, left) in [(false, 30.), (true, 140.), (false, 30.)] {
        page.set("turned", Input::Bool(turned));
        page.frame_at(page.now + 0.001);
        assert_eq!(page.path_place("view"), frame(left, 50., 30., 15.), "{turned}");
    }
}

#[test]
fn the_pointer_is_over_a_view_that_the_path_brings_under_it() {
    let mut page = open(r#"Rect().frame(width: 40, height: 20).offset(x: 10, y: 100).scrollPath(offset: 0, at: [0, 200], x: [10, 10], y: [100, 0]).onHover { emit("hover", hovering) }"#, false);
    let point = Point { x: 15., y: 55. };
    page.input(&[Touch::Hover { point, leave_local: None, content_changed: false }]);
    assert!(page.take().is_empty());
    for (offset, heard) in [(100., "hover true"), (200., "hover false")] {
        page.scrolled(offset);
        page.input(&[Touch::Hover { point, leave_local: None, content_changed: true }]);
        assert_eq!(page.take(), [heard]);
    }
}

#[test]
fn a_turned_view_is_clicked_where_the_path_draws_it() {
    let mut page = open(r#"
        Rect().frame(width: 100, height: 100).rotation3D(40, axis: "y", perspective: 300).offset(x: 10, y: 150).scrollPath(offset: 0, at: [0, 100], x: [10, 90], y: [150, 20], scale: [1, 0.5]).onTap { emit("view") }
    "#, false);
    let mut twin = open(r#"
        ZStack(alignment: .topLeading) { Rect().frame(width: 50, height: 50).onTap { emit("view") } }.frame(width: 100, height: 100).rotation3D(40, axis: "y", perspective: 300).offset(x: 90, y: 20)
    "#, false);
    page.scrolled(100.);
    for x in (81..160).step_by(3) {
        for y in (10..90).step_by(7) {
            assert_eq!(page.taps(x.into(), y.into()), twin.taps(x.into(), y.into()), "{x} {y}");
        }
    }
    assert_eq!(page.taps(120., 45.), ["view"]);
}

#[test]
fn a_view_leans_towards_the_pointer_where_the_path_draws_it() {
    let mut page = open(r#"
        VStack { ZStack { Rect().frame(width: 100, height: 80).pointerTransform(reference: "card", parallaxX: 40, raw: true).id("layer") }.frame(width: 100, height: 80).id("card") }
            .offset(y: 200).scrollPath(offset: 0, at: [0, 200], y: [200, 0])
    "#, false);
    page.scrolled(200.);
    let mut aim = |y| {
        page.input(&[Touch::Hover { point: Point { x: 90., y }, leave_local: None, content_changed: false }]);
        for _ in 0..5 {
            page.frame_at(page.now + 1.);
        }
        page.page.snapshot().unwrap().layout.pointer_target(page.element("layer")).unwrap()[0]
    };
    assert_ne!(aim(40.), 0.);
    assert_eq!(aim(240.), 0.);
}
