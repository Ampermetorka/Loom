#![forbid(unsafe_code)]
use loom_runtime::{
    access::AccessHost,
    display::SceneShader,
    layout::{box_model::Size, engine::TextAnswer, page::{TextHost, TextItem}},
    model::Trust,
    page::{Page, Surface},
    session::Event,
};

const MESH: usize = 0;
const STILL: usize = 1;
const PLAIN: usize = 2;
const BLURRED: usize = 3;
const GRAY: usize = 4;
const SOFT: usize = 5;
const WAVE: usize = 6;
const HIDDEN: usize = 7;

struct Host;

impl AccessHost for Host {}
impl TextHost for Host {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: Size::default(), reusable: true }
    }

    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

struct Screen {
    page: Page<'static>,
    surface: Surface,
}

impl Screen {
    fn open(reduces_motion: bool) -> Self {
        Self::of(include_str!("fixtures/shader-glide.txt").trim(), reduces_motion)
    }

    fn of(hex: &str, reduces_motion: bool) -> Self {
        let digits = (0..hex.len()).step_by(2);
        let data: Vec<u8> = digits.map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect();
        let viewport = Size { width: 40., height: 80. };
        let surface = Surface { viewport, now: 10., reduces_motion, ..Surface::default() };
        let page = Page::open_bytes(data.leak(), Trust::App, &[], &[], surface, &mut Host).unwrap();
        let mut screen = Self { page, surface };
        assert!(!screen.at(0.));
        screen
    }

    fn step(&mut self, time: f64, events: &[Event<'_>]) -> bool {
        self.surface.now = 10. + time;
        self.page.step(events, &[], self.surface, &mut Host).unwrap().moves_on
    }

    fn at(&mut self, time: f64) -> bool {
        self.step(time, &[])
    }

    fn send(&mut self, time: f64, handler: &str) -> bool {
        self.step(time, &[Event::Handler(handler, &[])])
    }

    fn shaders(&self) -> Vec<SceneShader> {
        let shown = self.page.snapshot().unwrap();
        shown.display.drawing().unwrap().shaders.clone()
    }

    fn first(&self, shader: usize) -> [f32; 4] {
        self.shaders()[shader].arguments[0]
    }
}

#[test]
fn arguments_glide_with_the_animation_of_their_view() {
    let mut screen = Screen::open(false);
    assert_eq!(screen.first(MESH), [1., 0., 0., 1.]);
    assert!(screen.send(1., "go"));
    assert_eq!((screen.first(MESH), screen.first(GRAY)[0]), ([1., 0., 0., 1.], 1.));
    assert!(screen.at(1.25));
    assert_eq!((screen.first(MESH), screen.first(GRAY)[0]), ([0.75, 0., 0.25, 1.], 0.75));
    assert!(screen.shaders()[MESH].moving);
    assert!(!screen.at(2.));
    assert_eq!(screen.first(MESH), [0., 0., 1., 1.]);
    assert!(!screen.shaders()[MESH].moving);
}

#[test]
fn a_change_on_the_way_starts_from_what_is_shown() {
    let mut screen = Screen::open(false);
    screen.send(1., "go");
    screen.send(1.5, "go");
    assert_eq!(screen.first(MESH), [0.5, 0., 0.5, 1.]);
    assert!(screen.at(2.));
    assert_eq!(screen.first(MESH), [0.75, 0., 0.25, 1.]);
    assert!(!screen.at(2.5));
    assert_eq!(screen.first(MESH), [1., 0., 0., 1.]);
}

#[test]
fn arguments_that_do_not_ask_for_it_change_at_once() {
    let mut screen = Screen::open(false);
    screen.send(1., "go");
    assert_eq!(screen.first(PLAIN)[0], 1.);
}

#[test]
fn blurs_glide_and_a_chain_of_another_kind_does_not() {
    let mut screen = Screen::open(false);
    screen.send(1., "go");
    screen.at(1.5);
    let shaders = screen.shaders();
    let (fill, effect) = (shaders[BLURRED].blurs[0], shaders[SOFT].blurs[0]);
    assert_eq!((fill.radius, fill.within), ([4., 4.], [5., 0., 20., 10.]));
    assert_eq!(effect.radius, [4., 4.]);
    assert_eq!(shaders[WAVE].blurs[0].radius, [8., 8.]);
}

#[test]
fn reduced_motion_shows_the_new_arguments_at_once() {
    let mut screen = Screen::open(true);
    assert!(!screen.send(1., "go"));
    let shaders = screen.shaders();
    assert_eq!((shaders[MESH].arguments[0], shaders[BLURRED].blurs[0].radius), ([0., 0., 1., 1.], [8., 8.]));
    assert_eq!(shaders.len(), HIDDEN);
}

#[test]
fn arguments_that_changed_unseen_do_not_glide() {
    let mut screen = Screen::open(false);
    assert_eq!(screen.first(HIDDEN)[0], 0.);
    screen.send(1., "leave");
    screen.at(3.);
    assert_eq!(screen.shaders().len(), HIDDEN);
    screen.send(4., "appear");
    screen.at(4.25);
    assert_eq!((screen.first(HIDDEN)[0], screen.first(STILL)[0]), (1., 0.25));
}

#[test]
fn a_glide_follows_the_clock_of_its_view() {
    let mut screen = Screen::of(include_str!("fixtures/shader-glide-clocks.txt").trim(), false);
    let shown = |screen: &Screen| screen.shaders().iter().map(|shader| shader.arguments[0][0]).collect::<Vec<_>>();
    assert_eq!(shown(&screen), [0., 0., 0., 0.]);
    assert!(screen.send(1., "go"));
    assert!(screen.at(1.125));
    assert_eq!(shown(&screen), [0.0625, 0., 0.5, 0.]);
    assert!(screen.at(1.5));
    assert_eq!(shown(&screen), [0.25, 0., 1., 0.]);
    assert!(screen.at(1.625));
    assert_eq!(shown(&screen), [0.3125, 0., 1., 0.5]);
    assert!(!screen.shaders()[1].moving);
    assert!(!screen.at(3.));
    assert_eq!(shown(&screen), [1., 0., 1., 1.]);
}
