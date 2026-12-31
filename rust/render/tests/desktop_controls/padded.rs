use crate::{
    desktop_input::{Screen, at, near},
    pointer::surface,
};
use loom_render::{Kind, page_paint::PagePaint};
use loom_runtime::{
    access::ToldRole,
    controls::batch::Input as Touch,
    model::Frame,
    page::{AccessAction, Surface},
};

fn page(view: &str, right_to_left: bool) -> Screen {
    let source = format!(r#"
        state amount = 25
        ZStack(alignment: .topLeading) {{
            Rect().frame(width: 260, height: 400).onTap {{ emit("back") }}
            {view}
        }}"#);
    Screen::open(&source, Surface { right_to_left, ..surface(260., 400.) })
}

fn close(frame: Frame, [x, y, width, height]: [f64; 4], note: &str) {
    let sides = [(frame.x, x), (frame.y, y), (frame.width, width), (frame.height, height)];
    assert!(sides.into_iter().all(|(side, expected)| near(side, expected, 0.001)), "{note}: {frame:?}");
}

impl Screen {
    fn hears_click(&mut self, x: f64, y: f64) -> Vec<String> {
        self.take();
        self.click(x, y);
        self.frame();
        self.take()
    }
}

#[test]
fn a_mirrored_view_takes_clicks_in_its_own_frame() {
    for (view, modifier) in [("Image(\"\")", ".flipsForRightToLeft()"), ("Progress(0.5)", "")] {
        let mut screen = page(&format!(r#"{view}.frame(width: 80, height: 40).padding(leading: 40){modifier}.onTap {{ emit("tap") }}"#), true);
        for (x, heard) in [(145., "back"), (170., "back"), (185., "tap"), (215., "tap"), (255., "tap")] {
            assert_eq!(screen.hears_click(x, 20.), [heard], "{view} {x}");
        }
    }
}

#[test]
fn a_press_on_a_progress_bar_counts_from_the_end_where_its_fill_starts() {
    for (right_to_left, x) in [(false, 20.), (true, 240.)] {
        let mut screen = page(r#"Progress(0.5).frame(width: 80, height: 40).onPress { emit("press", x) }"#, right_to_left);
        screen.take();
        screen.down(x, 20.);
        assert_eq!(screen.take(), ["press 20"], "{right_to_left}");
    }
}

#[test]
fn a_padded_view_stays_clickable_in_its_padding() {
    let mut screen = page(r#"Image("").frame(width: 80, height: 40).padding(leading: 40).onTap { emit("tap") }"#, false);
    for (x, heard) in [(5., "tap"), (45., "tap"), (75., "tap"), (85., "back")] {
        assert_eq!(screen.hears_click(x, 20.), [heard], "{x}");
    }
}

#[test]
fn screen_readers_get_the_frame_of_what_is_drawn() {
    for (modifier, right_to_left, expected) in [
        ("", false, [40., 0., 40., 40.]), (".rotation(180)", false, [40., 0., 40., 40.]), (".scale(0.5)", false, [50., 10., 20., 20.]), (".flipsForRightToLeft()", true, [180., 0., 40., 40.]),
    ] {
        let mut screen = page(&format!(r#"Image("").frame(width: 80, height: 40).padding(leading: 40){modifier}.accessibilityLabel("Face")"#), right_to_left);
        let face = screen.spoken_rows().into_iter().find(|row| row.label == "Face").unwrap();
        close(face.frame, expected, modifier);
    }
}

#[test]
fn turned_segments_are_picked_where_they_are_drawn() {
    let mut screen = page(r#"
        Segments(titles: ["One", "Two"], selected: -1).frame(width: 240, height: 40).padding(leading: 80).rotation(180)
            .onChange { emit("pick", newValue) }.onMenu { emit("menu", segment) }"#, false);
    let rows: Vec<_> = screen.spoken_rows().into_iter().filter(|row| row.role == ToldRole::RadioButton).collect();
    assert_eq!(rows.iter().map(|row| row.label.as_str()).collect::<Vec<_>>(), ["One", "Two"]);
    close(rows[0].frame, [160., 3., 77., 34.], "One");
    close(rows[1].frame, [83., 3., 77., 34.], "Two");
    assert_eq!(screen.hears_click(170., 20.), ["pick 0"]);
    assert_eq!(screen.hears_click(150., 20.), ["pick 1"]);
    let id = screen.page.session().instances()[rows[0].instance as usize].identity;
    for segment in [0, 1] {
        assert!(screen.act_on(id, AccessAction::Segment(segment)));
    }
    assert_eq!(screen.take(), ["pick 0", "pick 1"]);
}

#[test]
fn a_screen_reader_scrolls_to_the_segment_it_reads() {
    let mut screen = page(r#"ScrollView(.horizontal) { Segments(titles: ["One", "Two"], selected: 0).frame(width: 600, height: 40).padding(leading: 200).id("titles") }.frame(width: 260, height: 40).id("scroll")"#, false);
    let titles = screen.page.named_instance("titles").unwrap();
    let id = screen.page.session().instances()[titles as usize].identity;
    assert!(screen.act_on(id, AccessAction::Reveal(Some(1))));
    screen.frame_at(1.);
    assert!(near(screen.offset("scroll").x, 337., 0.001), "{:?}", screen.offset("scroll"));
}

#[test]
fn a_padded_slider_follows_its_track_in_both_directions() {
    for (options, end) in [("", 0.), (", lineWidth: 3", 0.), (", knob: 20", 10.)] {
        for right_to_left in [false, true] {
            let mut screen = page(&format!(r#"Slider(value: $amount, min: 0, max: 100{options}).frame(width: 240, height: 40).padding(leading: 40).onChange {{ emit("value", newValue) }}"#), right_to_left);
            for value in [75., 25.] {
                let along = 40. + end + (200. - 2. * end) * value / 100.;
                let mut told = screen.hears_click(if right_to_left { 260. - along } else { along }, 20.);
                told.dedup();
                assert_eq!(told, [format!("value {value}")], "{options} {right_to_left}");
            }
        }
    }
}

fn row(button: &str, above: &str) -> String {
    format!(r#"
        ZStack(alignment: .topLeading) {{
            HStack(spacing: 0) {{
                Rect().frame(width: 150, height: 40)
                HStack {{ Rect().frame(width: 50, height: 40) }}.id("button").hoverColor(.accent).onTap {{}}{button}
            }}.id("row").hoverColor(.highlight).onTap {{}}
            {above}
        }}"#)
}

impl Screen {
    fn lit_view(&mut self) -> String {
        let lit = self.page.snapshot().unwrap().layout.highlighted();
        lit.map_or(String::new(), |instance| self.id_of(instance))
    }

    fn lit_at(&mut self, x: f64) -> String {
        self.move_to(x, 20.);
        self.lit_view()
    }

    fn shown_images(&mut self) -> Vec<String> {
        let shown = self.page.snapshot().unwrap();
        let paint = PagePaint::new(shown.session);
        let mut names = Vec::new();
        paint
            .visit_controls(shown.layout, shown.display.drawing().unwrap(), true, |kind| kind == Kind::Image, |_, _, layer, _, _, hidden, _| {
                if !hidden {
                    names.push(paint.shown_image_name(shown.layout, &layer)?.to_string());
                }
                Ok(())
            })
            .unwrap();
        names
    }
}

#[test]
fn only_the_frontmost_view_with_a_hover_color_is_lit() {
    let mut screen = Screen::open(&row("", ""), surface(200., 40.));
    for (x, lit) in [(20., "row"), (180., "button"), (20., "row")] {
        assert_eq!(screen.lit_at(x), lit);
    }
    screen.input(&[Touch::Leave, Touch::LeaveLook]);
    assert_eq!(screen.lit_view(), "");
    let mut covered = Screen::open(&row("", "Rect().frame(width: 200, height: 40)"), surface(200., 40.));
    for (step, (x, lit)) in [(20., "row"), (180., "button"), (20., "row")].into_iter().enumerate() {
        covered.frame_at(step as f64 / 10.);
        assert_eq!(covered.lit_at(x), lit);
    }
    assert_eq!(Screen::open(&row(".disabled()", ""), surface(200., 40.)).lit_at(180.), "row");
}

#[test]
fn a_picture_of_a_hovered_button_follows_its_own_button() {
    let mut screen = Screen::open(r#"
        ZStack(alignment: .topLeading) {
            HStack(spacing: 0) {
                Image("outer").hoverImage("outer over").frame(width: 100, height: 40)
                HStack { Image("inner").hoverImage("inner over").frame(width: 50, height: 40) }.onTap {}
                HStack {
                    Rect().frame(width: 50, height: 40)
                    Image("hidden").hoverImage("never").hidden(true)
                }.onTap {}
            }.onTap {}
            Rect().frame(width: 200, height: 40)
        }"#, surface(200., 40.));
    screen.page.set_scene_only(true);
    screen.surface.resources += 1;
    for (x, images) in [(20., ["outer over", "inner"]), (120., ["outer", "inner over"]), (180., ["outer over", "inner"])] {
        screen.input(&[Touch::Hover { point: at(x, 20.), leave_local: None, content_changed: false }]);
        screen.frame();
        assert_eq!(screen.shown_images(), images, "{x}");
    }
}
