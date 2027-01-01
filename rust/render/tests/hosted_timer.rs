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

#[path = "desktop_input/mod.rs"]
#[allow(dead_code)]
mod desktop_input;

#[test]
fn a_visible_timer_disc_wakes_for_its_events_without_a_ring() {
    use loom_runtime::{display::Step, layout::box_model::Size, model::{SlotId, Trust}, page::{Page, Surface}, session::{Event, Input}};
    for (width, linewidth) in [(50, 0), (12, 16)] {
        for (paused, hidden, has_change) in [(false, false, true), (true, false, true), (false, true, true), (false, false, false)] {
            let callback = if has_change { r#".onChange { events = events + newValue + ";" }"# } else { "" };
            let source = format!(r##"state deadline = 0.0
state events = ""
FireTimer(deadline: deadline, timeout: 10, colors: ["#00FF00"], disc: 8, lineWidth: {linewidth}, paused: {paused})
    .frame(width: {width}, height: {width}).hidden({hidden}){callback}"##);
            let bytes = desktop_input::compiled(&source);
            let surface = Surface { viewport: Size { width: width as f64, height: width as f64 }, ..Surface::default() };
            let mut page = Page::open_owned(&bytes, Trust::App, &[], &[], surface, &mut desktop_input::Host).unwrap();
            let step = |page: &mut Page<'_>, wall: f64, now: f64, events: &[Event<'_>]| {
                page.set_timer_wall(Some(wall));
                page.step(events, &[], Surface { now, ..surface }, &mut desktop_input::Host).unwrap();
                let session = page.session();
                session.values().text(session.state()[1]).unwrap().to_owned()
            };
            let scenario = format!("{width}/{linewidth} paused={paused} hidden={hidden} has_change={has_change}");
            assert_eq!(step(&mut page, 100., 1., &[Event::Set(SlotId(0), Input::Double(110.))]), "", "{scenario}");
            let shown = page.snapshot().unwrap();
            let drawing = shown.display.drawing().unwrap();
            assert_eq!(drawing.commands.iter().filter(|command| matches!(command.step, Step::Fill { .. })).count(), usize::from(!hidden), "disc: {scenario}");
            assert!(!drawing.commands.iter().any(|command| matches!(command.step, Step::Path { .. })), "no ring: {scenario}");
            let sends = has_change && !hidden;
            assert_eq!(page.motion_schedule(), (false, if sends { 6. } else { f64::INFINITY }), "half wake: {scenario}");
            assert_eq!(step(&mut page, 105., 6., &[]), if sends { "half;" } else { "" }, "{scenario}");
            assert_eq!(page.motion_schedule(), (false, if sends && !paused { 11. } else { f64::INFINITY }), "timeout wake: {scenario}");
            let reported = if !sends { "" } else if paused { "half;" } else { "half;timeout;" };
            assert_eq!(step(&mut page, 110., 11., &[]), reported, "{scenario}");
            assert_eq!(page.motion_schedule(), (false, f64::INFINITY), "{scenario}");
            assert_eq!(step(&mut page, 111., 12., &[]), reported, "{scenario}");
        }
    }
}
