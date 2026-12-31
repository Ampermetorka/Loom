use crate::{
    desktop_input::{Host, Screen, at, near},
    pointer::surface,
};
use loom_runtime::{
    access::{AccessHost, Told, ToldRole},
    controls::Point,
    model::Frame,
    page::{AccessAction, Surface},
    session::Input,
};

const TALL: &str = r#"ScrollView { VStack(spacing: 0) { Text("First").frame(width: 100, height: 40); Rect().frame(width: 100, height: 600) } }.frame(width: 200, height: 100).id("area")"#;
const WIDE: &str = r#"ScrollView(.horizontal) { HStack(spacing: 0) { Rect().frame(width: 600, height: 50) } }.frame(width: 200, height: 100).id("area")"#;

struct Reader;

impl AccessHost for Reader {
    fn reads_sensitive(&self) -> bool {
        true
    }
}

fn open(source: &str) -> Screen {
    Screen::open(source, surface(200., 100.))
}

fn area(height: u32, modifiers: &str, width: u32) -> String {
    format!("ScrollView {{ Rect().frame(width: 100, height: {height}) }}{modifiers}.frame(width: {width}, height: 100)")
}

impl Screen {
    fn bars(&mut self) -> Vec<Told> {
        self.spoken_rows().into_iter().filter(|row| row.role == ToldRole::ScrollBar).collect()
    }

    fn percent(&mut self) -> f64 {
        self.bars()[0].range.unwrap()[0]
    }

    fn turn_bar(&mut self, bar: &Told, action: AccessAction) -> bool {
        let id = self.page.session().instances()[bar.instance as usize].identity;
        self.act_on(id, action)
    }

    fn rests(&mut self) {
        for _ in 0..4 {
            self.frame_at(self.now + 1.);
        }
    }

    fn scrolls_to(&mut self, action: AccessAction, along: impl Fn(Point) -> f64, offset: f64) {
        let bar = self.bars().pop().unwrap();
        self.turn_bar(&bar, action);
        self.rests();
        assert!(near(along(self.offset("area")), offset, 0.01), "{:?} is not {offset}", self.offset("area"));
    }

    fn sensitive(&mut self) -> Vec<(String, String)> {
        let area = Frame { width: self.surface.viewport.width, height: self.surface.viewport.height, ..Frame::default() };
        self.page.told(&Reader, area, &mut Host).unwrap().unwrap().into_iter().map(|row| (row.label, row.value)).collect()
    }
}

fn down(offset: Point) -> f64 {
    offset.y
}

fn across(offset: Point) -> f64 {
    offset.x
}

#[test]
fn a_scroll_area_tells_its_place_its_position_and_its_page() {
    let mut screen = open(TALL);
    let rows = screen.spoken_rows();
    assert_eq!(rows.iter().map(|row| row.role).collect::<Vec<_>>(), [ToldRole::ScrollBar, ToldRole::Text]);
    let bar = &rows[0];
    assert_eq!(bar.frame, Frame { width: 200., height: 100., ..Frame::default() });
    assert_eq!(bar.range, Some([0., 0., 100.]));
    let (jump, horizontal) = bar.scroll.unwrap();
    assert!(near(jump, 76. / 540. * 100., 0.0001) && !horizontal, "{jump}");
    assert!(bar.is_enabled);
}

#[test]
fn a_scroll_area_follows_the_wheel() {
    let mut screen = open(TALL);
    screen.scroll(at(60., 50.), 0., -150., true);
    screen.frame_at(1.);
    let moved = screen.offset("area").y;
    assert!(moved > 0.);
    assert_eq!(screen.percent(), (moved / 540. * 100.).round());
}

#[test]
fn a_strip_tells_its_axis_and_turns_sideways() {
    let mut screen = open(WIDE);
    let (jump, horizontal) = screen.bars()[0].scroll.unwrap();
    assert!(near(jump, 44., 0.0001) && horizontal, "{jump}");
    screen.scrolls_to(AccessAction::Increment, across, 176.);
    screen.scrolls_to(AccessAction::Decrement, across, 0.);
}

#[test]
fn areas_that_cannot_scroll_are_not_told() {
    for source in [area(40, "", 200), r#"Text("Only")"#.to_owned(), area(600, r#".accessibility(role: "group")"#, 200)] {
        assert!(open(&source).bars().is_empty(), "{source}");
    }
}

#[test]
fn a_page_action_turns_one_visible_page_and_stops_at_the_ends() {
    let mut screen = open(TALL);
    screen.scrolls_to(AccessAction::Increment, down, 76.);
    assert_eq!(screen.percent(), 14.);
    for (action, offset) in [(AccessAction::Increment, 152.), (AccessAction::Decrement, 76.), (AccessAction::Decrement, 0.), (AccessAction::Decrement, 0.)] {
        screen.scrolls_to(action, down, offset);
    }
    for step in 1..=10 {
        screen.scrolls_to(AccessAction::Increment, down, f64::min(76. * f64::from(step), 540.));
    }
    assert_eq!(screen.percent(), 100.);
}

#[test]
fn a_second_page_turn_goes_on_from_the_goal_of_the_first() {
    let mut screen = open(TALL);
    let bar = screen.bars().remove(0);
    assert!(screen.turn_bar(&bar, AccessAction::Increment));
    screen.frame_at(0.016);
    assert!(screen.turn_bar(&bar, AccessAction::Increment));
    screen.rests();
    assert_eq!(screen.offset("area").y, 152.);

    let column = area(640, "", 100);
    let mut pair = open(&format!("HStack(spacing: 0) {{ {column}.id(\"left\"); {column}.id(\"right\") }}"));
    let bars = pair.bars();
    for bar in &bars {
        pair.turn_bar(bar, AccessAction::Increment);
        pair.frame_at(pair.now + 0.016);
    }
    pair.rests();
    assert_eq!([pair.offset("left").y, pair.offset("right").y], [76., 76.]);

    let mut calm = Screen::open(TALL, Surface { reduces_motion: true, ..surface(200., 100.) });
    let bar = calm.bars().remove(0);
    calm.turn_bar(&bar, AccessAction::Increment);
    calm.frame_at(0.016);
    calm.scrolls_to(AccessAction::ScrollTo(50.), down, 270.);
}

#[test]
fn a_set_value_scrolls_to_that_part_of_the_area() {
    let mut screen = open(TALL);
    for (percent, offset) in [(50., 270.), (250., 540.), (-3., 0.), (f64::NAN, 0.)] {
        screen.scrolls_to(AccessAction::ScrollTo(percent), down, offset);
    }
}

#[test]
fn a_disabled_area_does_not_move() {
    let mut screen = open(&format!("{}.id(\"area\")", area(600, ".disabled(true)", 200)));
    assert!(!screen.bars()[0].is_enabled);
    screen.scrolls_to(AccessAction::Increment, down, 0.);
}

#[test]
fn a_sensitive_text_is_told_only_to_a_screen_reader() {
    let mut screen = open(r#"
        VStack {
            Text("Code")
            Text("amber leaf").accessibility(role: "sensitive")
            HStack { Text("river"); Text("stone") }.accessibility(role: "sensitive")
        }"#);
    let labels = |rows: Vec<Told>| rows.into_iter().map(|row| row.label).collect::<Vec<_>>();
    assert_eq!(labels(screen.spoken_rows()), ["Code"]);
    assert_eq!(screen.sensitive().into_iter().map(|row| row.0).collect::<Vec<_>>(), ["Code", "amber leaf", "river, stone"]);
    assert_eq!(labels(screen.spoken_rows()), ["Code"]);
}

#[test]
fn a_secure_field_gives_nothing_to_a_screen_reader() {
    let mut screen = open(r#"
        state code = "amber leaf"
        VStack {
            TextField("Password", text: $code).secure()
            TextField("Hidden", text: $code).secure().accessibility(role: "sensitive")
        }"#);
    assert_eq!(screen.sensitive(), [("Password".to_owned(), String::new()), ("Hidden".to_owned(), String::new())]);
}

fn names(screen: &mut Screen, x: f64, y: f64) -> Vec<String> {
    let hits = screen.page.hits_at(at(x, y)).unwrap();
    hits.iter().map(|hit| screen.id_of(hit.instance)).filter(|id| !id.is_empty()).collect()
}

#[test]
fn views_outside_their_parent_are_found_where_they_are_now() {
    let mut screen = Screen::open(r#"
        state x = 0
        state open = false
        ZStack(alignment: .topLeading) {
            HStack(spacing: 0) {
                ZStack { Rect().frame(width: 20, height: 20).offset(x: x).id("moved") }.frame(width: 20, height: 20)
            }.frame(width: 40, height: 20)
            if open { Rect().frame(width: 20, height: 20).margin(top: 100, leading: 0).id("late") }
        }.frame(width: 260, height: 220)"#, surface(260., 220.));
    let near = |screen: &mut Screen| [(10., 10.), (160., 10.), (10., 110.)].map(|(x, y)| names(screen, x, y).join(""));
    assert_eq!(near(&mut screen), ["moved", "", ""]);
    screen.set("x", Input::Int(150));
    screen.frame_at(0.1);
    assert_eq!(near(&mut screen), ["", "moved", ""]);
    screen.set("open", Input::Bool(true));
    screen.frame_at(0.2);
    assert_eq!(near(&mut screen), ["", "moved", "late"]);
}

#[test]
fn a_view_is_found_after_its_offset_is_mirrored_in_place() {
    let mut screen = Screen::open(r#"
        state turned = false
        ZStack(alignment: .topLeading) {
            ZStack(alignment: .topLeading) {
                Rect().frame(width: 50, height: 40).offset(x: 70).id("mirrored")
            }.margin(top: 0, leading: 100).layoutDirection(turned ? .leftToRight : .rightToLeft)
        }.frame(width: 260, height: 220).layoutDirection(.leftToRight)"#, Surface { right_to_left: true, ..surface(260., 220.) });
    let found = |screen: &mut Screen| [50., 200.].map(|x| !names(screen, x, 20.).is_empty());
    assert_eq!(found(&mut screen), [true, false]);
    screen.set("turned", Input::Bool(true));
    screen.frame_at(0.1);
    assert_eq!(found(&mut screen), [false, true]);
}

#[test]
fn a_header_pinned_below_the_last_row_is_found() {
    let mut screen = Screen::open(r#"
        ScrollView {
            List(spacing: 0) {
                for i in range(4) key i { Rect().frame(width: 260, height: 30).sticky(i == 0 ? "fixed" : false).id("row" + str(i)) }
            }.frame(height: 600)
        }.frame(width: 260, height: 220)"#, surface(260., 220.));
    screen.scroll(at(100., 100.), 0., -200., true);
    screen.frame_at(0.1);
    assert_eq!(names(&mut screen, 100., 10.), ["row0"]);
    assert!(names(&mut screen, 100., 60.).is_empty());
}

#[test]
fn only_the_row_under_the_point_is_found() {
    let mut screen = Screen::open(r#"
        VStack(spacing: 0) {
            for i in range(10) key i { HStack { HStack { Rect().frame(width: 200, height: 20) }.id("row" + str(i)) } }
        }.frame(width: 260)"#, surface(260., 220.));
    for i in 0..10_u32 {
        for y in [0., 10., 19.] {
            assert_eq!(names(&mut screen, 130., f64::from(20 * i) + 10. + y), [format!("row{i}")]);
        }
    }
}
