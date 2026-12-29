#![forbid(unsafe_code)]

mod desktop_input;

use desktop_input::{Host, Screen, at};
use loom_runtime::{
    access::ToldRole, controls::batch::Input as Touch, layout::box_model::Size, model::Frame, page::Surface,
};

fn open(modifiers: &str, right_to_left: bool) -> Screen {
    let source = format!(
        r#"Segments(titles: ["One", "Two", "Three"], selected: -1).fillWidth(){modifiers}.onChange {{ emit("pick", newValue) }}"#
    );
    let viewport = Size { width: 306., height: 40. };
    Screen::open(&source, Surface { viewport, right_to_left, accessibility: true, ..Surface::default() })
}

impl Screen {
    fn pick(&mut self, x: f64) -> String {
        let point = at(x, 20.);
        self.input(&[Touch::ClickPress { point, clicks: 1 }]);
        self.input(&[Touch::Release { point, window_local: None, cancelled: false }]);
        self.take().pop().unwrap_or("none".to_owned())
    }

    fn slots(&mut self) -> Vec<Frame> {
        let area = Frame { width: 306., height: 40., ..Frame::default() };
        let told = self.page.told(&Host, area, &mut Host).unwrap().unwrap();
        told.into_iter().filter(|row| row.role == ToldRole::RadioButton).map(|row| row.frame).collect()
    }
}

#[test]
fn a_click_in_a_padded_control_picks_the_title_that_is_drawn_there() {
    let padding = ".padding(leading: 40, trailing: 20)";
    let left = [
        (20., "none"),
        (39., "none"),
        (42., "pick 0"),
        (122., "pick 0"),
        (124., "pick 1"),
        (202., "pick 1"),
        (204., "pick 2"),
        (282., "pick 2"),
        (290., "none"),
    ];
    let right = [
        (286., "none"),
        (264., "pick 0"),
        (184., "pick 0"),
        (182., "pick 1"),
        (104., "pick 1"),
        (102., "pick 2"),
        (24., "pick 2"),
        (18., "none"),
    ];
    for (right_to_left, places) in [(false, &left[..]), (true, &right)] {
        let mut screen = open(padding, right_to_left);
        for &(x, picked) in places {
            assert_eq!(screen.pick(x), picked, "{x} {right_to_left}");
        }
    }
    let mut pressed = open(&format!("{padding}.tapOnPress()"), false);
    assert_eq!([20., 42., 290.].map(|x| pressed.pick(x)), ["none", "pick 0", "none"]);
}

#[test]
fn a_screen_reader_hears_the_titles_of_a_padded_control_where_they_are_drawn() {
    let slots = open(".padding(leading: 40, top: 4, trailing: 20)", false).slots();
    let slot = |x| Frame { x, y: 7., width: 80., height: 30. };
    assert_eq!(slots, [slot(43.), slot(123.), slot(203.)]);
}
