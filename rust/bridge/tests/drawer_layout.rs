#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust as CompileTrust, compile, libraries::Libraries};
use loom_runtime::{
    access::AccessHost,
    display::{Effect, Grid, HostWallpaper, LoopPart, Step, named_timing},
    host,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::{Frame, Trust, Value},
    page::{LoopPause, Page, Surface},
    session::{Event, Input},
};

const SOURCE: &str = include_str!("../../compiler/plans/DrawerLayout.loom");

struct DummyHost;

impl AccessHost for DummyHost {}

impl TextHost for DummyHost {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: Size::default(), reusable: true }
    }

    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

fn compile_drawer() -> Vec<u8> {
    let options = Options {
        trust: CompileTrust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: Some("DrawerLayout"),
        lints: false,
        pixels: false,
    };
    compile(SOURCE, &options).unwrap().document.encoded().unwrap()
}

struct DrawerPage {
    page: Box<Page<'static>>,
    now: f64,
    width: f64,
    height: f64,
    native_loops: bool,
    emitted: Vec<String>,
}

impl DrawerPage {
    fn new(width: f64, height: f64, native_loops: bool) -> Self {
        let bytes = compile_drawer();
        let wallpaper = (HostWallpaper::Plain, 0);
        let mut page = Page::prepare_hosted(
            &bytes,
            Trust::App,
            &[],
            None,
            &[],
            Default::default(),
            Surface {
                viewport: Size { width, height },
                grid: Grid { factor: 1., backing: 2. },
                renders_frames: !native_loops,
                ..Surface::default()
            },
            None,
            vec![],
            wallpaper,
            true,
            false,
            false,
            LoopPause::FollowWindow,
            &mut DummyHost,
        )
        .unwrap();
        if native_loops {
            page.set_native_loops();
        }
        Self { page, now: 10.0, width, height, native_loops, emitted: Vec::new() }
    }

    fn surface(&self) -> Surface {
        Surface {
            viewport: Size { width: self.width, height: self.height },
            grid: Grid { factor: 1., backing: 2. },
            now: self.now,
            renders_frames: !self.native_loops,
            ..Surface::default()
        }
    }

    fn collect_emits(&mut self) {
        let snap = self.page.snapshot().unwrap();
        for effect in snap.session.effects() {
            if let host::Effect::Emit { name, .. } = effect {
                if let Ok(text) = snap.session.values().string(*name) {
                    self.emitted.push(text.to_owned());
                }
            }
        }
    }

    fn step_events(&mut self, events: &[Event<'_>]) -> bool {
        let surface = self.surface();
        let snap = self.page.step(events, &[], surface, &mut DummyHost).unwrap();
        let moves = snap.moves_on;
        self.collect_emits();
        moves
    }

    fn call(&mut self, name: &str, args: &[Input<'_>]) {
        let now = self.now;
        self.page
            .with_session(|s| s.step_at(now, vec![Event::Handler(name, args)], false, false, false))
            .unwrap();
        self.collect_emits();
        self.step_events(&[]);
    }

    fn advance(&mut self, seconds: f64) {
        let end = self.now + seconds;
        while let Some(due) = self.page.snapshot().unwrap().session.next_deadline().filter(|due| *due <= end) {
            self.now = self.now.max(due);
            let now = self.now;
            self.page.with_session(|s| s.step_at(now, vec![Event::Timer(0)], false, false, false)).unwrap();
            self.collect_emits();
            self.step_events(&[]);
        }
        self.now = end;
        self.step_events(&[]);
    }

    fn open(&mut self) {
        self.call("place", &[]);
        self.call("open", &[]);
    }

    fn set(&mut self, name: &str, value: Input<'_>) {
        let slot = self.slot(name);
        self.step_events(&[Event::Set(loom_runtime::model::SlotId(slot as u32), value)]);
    }

    fn slot(&self, name: &str) -> usize {
        let snap = self.page.snapshot().unwrap();
        let document = snap.session.document();
        document.slots.iter().position(|s| document.constants.string(s.name) == Some(name)).unwrap()
    }

    fn flag(&self, name: &str) -> bool {
        let slot = self.slot(name);
        matches!(self.page.snapshot().unwrap().session.state()[slot], Value::Bool(true))
    }

    fn typed(&mut self, code: i64, command: bool, here: bool) -> bool {
        self.call("typed", &[Input::Int(code), Input::Bool(command), Input::Bool(here)]);
        self.flag("consumed")
    }

    fn motion(&mut self, name: Option<&str>, milliseconds: Option<f64>) -> (f64, [String; 3]) {
        self.call("motion", &[name.map_or(Input::Null, Input::Text), milliseconds.map_or(Input::Null, Input::Double)]);
        let slot = self.slot("plan");
        let snap = self.page.snapshot().unwrap();
        let values = snap.session.values();
        let plan = snap.session.state()[slot];
        let text = |field| match values.lookup(plan, field).unwrap() {
            Value::String(id) => values.string(id).unwrap().to_owned(),
            other => panic!("unexpected {field}: {other:?}"),
        };
        (values.double(values.lookup(plan, "duration").unwrap()).unwrap(), [text("enter"), text("exit"), text("fade")])
    }

    fn scrim(&self) -> f64 {
        let snap = self.page.snapshot().unwrap();
        let scene = snap.display.drawing().unwrap();
        let commands = &scene.commands;
        1. - commands.iter().enumerate().fold(1., |clear, (at, command)| {
            let Step::Fill { color, .. } = command.step else { return clear };
            clear * (1. - commands[..at].iter().fold(color[3], |shown, group| match group.step {
                Step::Group { effect: Effect::Opacity(part), end } if end as usize > at => shown * part,
                _ => shown,
            }))
        })
    }

    fn panel(&mut self) -> Frame {
        let at = self.page.named_instance("panel").unwrap();
        self.page.resting_frame_in(at, None).unwrap()
    }
}

fn drawer() -> DrawerPage {
    let mut drawer = DrawerPage::new(800., 500., false);
    drawer.set("curve", Input::Text("desktop"));
    drawer.set("milliseconds", Input::Double(200.));
    drawer
}

fn frame(x: f64, width: f64, height: f64) -> Frame {
    Frame { x, y: 0., width, height }
}

#[test]
fn named_curves_and_defaults() {
    let mut drawer = DrawerPage::new(800., 500., false);
    let named = |curves: [&str; 3]| curves.map(str::to_owned);
    assert_eq!(drawer.motion(None, None), (0.23, named(["easeOut", "easeIn", "easeIn"])));
    let circ = "cubic-bezier(0, 0.55, 0.45, 1)";
    assert_eq!(drawer.motion(Some("easeOutCirc"), Some(300.)), (0.3, named([circ, circ, "linear"])));
    let leave = "cubic-bezier(0.4, 0, 0.8, 0.4)";
    assert_eq!(drawer.motion(Some("desktop"), Some(-50.)), (0., named(["cubic-bezier(0.16, 0.72, 0.24, 1)", leave, leave])));
    assert_eq!(drawer.motion(Some("easeInOut"), Some(f64::INFINITY)), (0., named(["easeInOut"; 3])));
    assert_eq!(drawer.motion(Some("easeOut"), Some(f64::NAN)), (0., named(["easeOut"; 3])));
    assert_eq!(drawer.motion(Some("unknown"), Some(200.)), (0.2, named(["easeOut", "easeIn", "easeIn"])));
}

#[test]
fn every_curve_has_the_timing_of_its_name() {
    let points = |name| named_timing(name).unwrap().control_points().map(|v| (v * 100.).round() / 100.);
    assert_eq!(points("linear"), [0., 0., 1., 1.]);
    assert_eq!(points("easeIn"), [0.42, 0., 1., 1.]);
    assert_eq!(points("easeOut"), [0., 0., 0.58, 1.]);
    assert_eq!(points("easeInOut"), [0.42, 0., 0.58, 1.]);
    assert_eq!(points("cubic-bezier(0, 0.55, 0.45, 1)"), [0., 0.55, 0.45, 1.]);
}

#[test]
fn the_panel_keeps_a_gap_and_closes_towards_its_edge() {
    for (width, rtl, open, closed, panel) in [
        (800., false, 0., -304., 304.),
        (800., true, 496., 800., 304.),
        (300., false, 0., -264., 264.),
        (500., true, 196., 500., 304.),
        (300., true, 36., 300., 264.),
        (20., false, 0., 0., 0.),
    ] {
        let mut drawer = DrawerPage::new(width, 200., false);
        drawer.set("rtl", Input::Bool(rtl));
        drawer.call("place", &[]);
        assert_eq!(drawer.panel(), frame(closed, panel, 200.), "{width} {rtl}");
        drawer.call("open", &[]);
        assert_eq!(drawer.panel(), frame(open, panel, 200.), "{width} {rtl}");
    }
}

#[test]
fn opening_slides_in_and_closing_leaves_when_the_motion_ends() {
    let mut drawer = drawer();
    drawer.open();
    assert_eq!((drawer.panel(), drawer.scrim()), (frame(0., 304., 500.), 0.));
    drawer.advance(0.1);
    assert!(drawer.scrim() > 0.16 && drawer.scrim() < 0.32);
    drawer.advance(0.11);
    assert!((drawer.scrim() - 0.32).abs() < 1e-6);
    drawer.call("close", &[]);
    drawer.call("close", &[]);
    assert_eq!(drawer.panel(), frame(-304., 304., 500.));
    assert!((drawer.scrim() - 0.32).abs() < 1e-6);
    drawer.advance(0.19);
    assert!(drawer.scrim() > 0. && drawer.scrim() < 0.1);
    assert!(drawer.emitted.is_empty());
    drawer.advance(0.02);
    assert_eq!(drawer.emitted, ["closed"]);
    assert_eq!(drawer.scrim(), 0.);
}

#[test]
fn without_motion_it_opens_and_leaves_at_once() {
    for (name, value) in [("still", Input::Bool(true)), ("milliseconds", Input::Double(0.))] {
        let mut drawer = drawer();
        drawer.set(name, value);
        drawer.open();
        assert_eq!(drawer.panel(), frame(0., 304., 500.));
        assert!((drawer.scrim() - 0.32).abs() < 1e-6);
        drawer.call("close", &[]);
        assert_eq!((drawer.emitted.as_slice(), drawer.scrim()), (["closed".to_owned()].as_slice(), 0.));
    }
}

#[test]
fn a_drawer_opened_again_while_it_closes_starts_over_and_stays() {
    let mut drawer = drawer();
    drawer.open();
    drawer.advance(0.21);
    drawer.call("close", &[]);
    drawer.advance(0.05);
    assert!(drawer.scrim() > 0.);
    drawer.call("place", &[]);
    assert_eq!((drawer.panel(), drawer.scrim()), (frame(-304., 304., 500.), 0.));
    drawer.call("open", &[]);
    drawer.advance(0.5);
    assert!(drawer.emitted.is_empty());
    assert_eq!(drawer.panel(), frame(0., 304., 500.));
    assert!((drawer.scrim() - 0.32).abs() < 1e-6);
    drawer.call("close", &[]);
    drawer.advance(0.21);
    assert_eq!(drawer.emitted, ["closed"]);
}

#[test]
fn a_drawer_closed_while_it_opens_turns_back_from_what_is_shown() {
    let mut drawer = drawer();
    drawer.open();
    drawer.advance(0.04);
    let shown = drawer.scrim();
    assert!(shown > 0.05 && shown < 0.31);
    drawer.call("close", &[]);
    assert!((drawer.scrim() - shown).abs() < 1e-6);
    drawer.advance(0.1);
    let middle = drawer.scrim();
    assert!(middle < shown && middle > 0.6 * shown, "{middle} of {shown}");
    drawer.advance(0.11);
    assert_eq!((drawer.emitted.as_slice(), drawer.scrim()), (["closed".to_owned()].as_slice(), 0.));
}

#[test]
fn keys_and_presses() {
    let mut drawer = drawer();
    drawer.open();
    assert!(!drawer.typed(0, false, false));
    assert!(!drawer.typed(53, false, false));
    assert!(!drawer.typed(12, true, true));
    assert!(drawer.typed(12, false, true));
    drawer.call("press", &[Input::Double(100.)]);
    assert!(!drawer.flag("closing"));
    drawer.call("press", &[Input::Double(304.)]);
    assert!(drawer.flag("closing"));
    assert!(!drawer.typed(0, false, true));
    assert!(!drawer.typed(53, false, true));
    drawer.open();
    assert!(drawer.typed(53, true, true));
    assert!(drawer.flag("closing"));
    drawer.set("rtl", Input::Bool(true));
    drawer.open();
    drawer.call("press", &[Input::Double(496.)]);
    assert!(!drawer.flag("closing"));
    drawer.call("press", &[Input::Double(495.)]);
    assert!(drawer.flag("closing"));
}

#[test]
fn removing_at_once_and_another_page() {
    let mut drawer = drawer();
    drawer.open();
    drawer.advance(0.1);
    drawer.call("replace", &[]);
    assert_eq!(drawer.panel(), frame(0., 304., 500.));
    assert!(drawer.scrim() > 0.16 && drawer.scrim() < 0.32);
    drawer.call("close", &[]);
    drawer.call("replace", &[]);
    assert_eq!(drawer.panel(), frame(-304., 304., 500.));
    drawer.call("remove", &[]);
    assert_eq!(drawer.emitted, ["closed"]);
    assert!(drawer.flag("closing"));
    drawer.advance(1.);
    drawer.call("close", &[]);
    assert_eq!(drawer.emitted, ["closed"]);
}

#[test]
fn a_new_window_size_lands_at_once() {
    let mut drawer = drawer();
    drawer.set("rtl", Input::Bool(true));
    drawer.open();
    drawer.advance(0.21);
    (drawer.width, drawer.height) = (300., 400.);
    assert!(!drawer.step_events(&[]));
    assert_eq!(drawer.panel(), frame(36., 264., 400.));
}

#[test]
fn the_mac_gets_the_shade_once_and_draws_no_frame_for_it() {
    let mut drawer = DrawerPage::new(800., 500., true);
    drawer.set("milliseconds", Input::Double(200.));
    drawer.call("place", &[]);
    drawer.now += 0.01;
    let now = drawer.now;
    drawer.page.with_session(|s| s.step_at(now, vec![Event::Handler("open", &[])], false, false, false)).unwrap();
    assert!(!drawer.step_events(&[]));
    let at = drawer.page.named_instance("scrim").unwrap();
    let snap = drawer.page.snapshot().unwrap();
    let scene = snap.display.drawing().unwrap();
    let index = scene.commands.iter().position(|c| c.instance == at).unwrap();
    let rows = scene.loop_at(index).unwrap().0.rows(LoopPart::Fade);
    assert!((rows[0][4] - 0.2).abs() < 1e-6);
    assert!((rows[1][2], rows.last().unwrap()[2]) == (0., 0.32));
}
