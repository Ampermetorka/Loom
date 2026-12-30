#![forbid(unsafe_code)]

use loom_motion::FireTimerEvents;
use loom_runtime::{
    display::{FireTimerMarks, FireTimerMotion, FireTimerStyle, Ink, Rgba, Theme},
    model::Frame,
};

#[derive(Debug, PartialEq)]
enum Mark {
    Circle(Frame, Rgba),
    Arc(Frame, f64, f64, f64, f64, Rgba),
}

#[derive(Default)]
struct Marks {
    drawing: Vec<Mark>,
    wait: Option<f64>,
    due: Option<f64>,
    events: Option<FireTimerEvents>,
}

impl FireTimerMarks for Marks {
    fn circle(&mut self, frame: Frame, color: Rgba) {
        self.drawing.push(Mark::Circle(frame, color));
    }

    fn arc(&mut self, frame: Frame, radius: f64, from: f64, to: f64, width: f64, color: Rgba) {
        self.drawing.push(Mark::Arc(frame, radius, from, to, width, color));
    }

    fn events(&mut self, events: FireTimerEvents) {
        self.events = Some(events);
    }

    fn again(&mut self, seconds: f64) {
        self.wait = Some(self.wait.map_or(seconds, |wait| wait.min(seconds)));
    }

    fn due(&mut self, seconds: f64) {
        self.due = Some(seconds);
    }
}

#[test]
fn the_host_burns_the_timer_without_the_screen() {
    let area = Frame { width: 50., height: 50., ..Frame::default() };
    let accent = Theme::standard(false).color(Ink::NONE, "accent");
    for (disc, colors, sparks, paused, due) in [
        (0., vec![], false, false, Some(9.)),
        (36., vec![[0., 1., 0., 1.], [1., 0., 0., 1.]], false, false, Some(9.)),
        (0., vec![], true, false, Some(9.)),
        (0., vec![], true, true, None),
    ] {
        let draw = |motion: &mut FireTimerMotion, time: f64, sends| {
            let style = FireTimerStyle::new(1010., 20., paused, sparks, sends, Some(2.), disc, colors.clone());
            let mut marks = Marks::default();
            style.mark(motion, true, area, time, 1000. + time, 1., accent, &mut marks);
            marks
        };
        let mut screen = FireTimerMotion::default();
        let mut host = FireTimerMotion::default();
        let initial = draw(&mut host, 1., true);
        assert_eq!(initial.due, due);
        assert_eq!(initial.drawing, draw(&mut screen, 1., true).drawing);
        for time in [1.1, 1.2, 5., 8.9] {
            let part = draw(&mut host, time, false);
            assert_eq!(part.wait, Some(1. / 60.));
            assert_eq!((part.due, part.events), (None, None));
            assert!(!part.drawing.is_empty());
            assert_eq!(part.drawing, draw(&mut screen, time, true).drawing, "{time}");
        }
    }
}
