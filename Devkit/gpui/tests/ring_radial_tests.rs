#![forbid(unsafe_code)]
#![cfg(feature = "capture")]

use loom_compiler::{Options, Trust as CompileTrust, libraries::Libraries};
use loom_gpui::runtime_render::{Capture, DesktopMeasurer, Input, NativePage};
use loom_render::{
    list::{Revision, Trust},
    runtime::{
        Grid, Page, PageEvent, PageInput as Touch, PageSurface, Point, Size, SlotId, StateInput,
        Tap, Theme, TimedInput,
    },
};
use std::{
    collections::HashSet,
    f64::consts::PI,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

const DAY_BG: u32 = 0xffff_ffff;
const NIGHT_BG: u32 = 0x1e1e_1eff;
const RING: &str = "M30 1A29 29 0 1 1 30 59A29 29 0 1 1 30 1Z";
const ARCS: &str = "M32 1A29 29 0 0 1 58 38M56 43A29 29 0 0 1 4 43";
const SQUARE: &str = "M21 1H39A20 20 0 0 1 59 21V39A20 20 0 0 1 39 59H21A20 20 0 0 1 1 39V21A20 20 0 0 1 21 1Z";
const CORNER: &str = "M2 50L30 -6L58 50";

static EXCLUSIVE: Mutex<()> = Mutex::new(());
static REV: AtomicU64 = AtomicU64::new(1);

fn lock() -> std::sync::MutexGuard<'static, ()> {
    EXCLUSIVE.lock().unwrap_or_else(|e| e.into_inner())
}

fn compiled(source: &str) -> Vec<u8> {
    let options = Options {
        trust: CompileTrust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(source, &options)
        .unwrap()
        .document
        .encoded()
        .unwrap()
}

struct ShotPage {
    page: Page<'static>,
    surface: PageSurface,
    native: NativePage,
    capture: Capture,
    scale: f64,
}

impl ShotPage {
    fn open(source: &str, size: [f64; 2], scale: f64, dark: bool) -> Self {
        Self::open_with(source, size, scale, dark, false)
    }

    fn open_with(source: &str, size: [f64; 2], scale: f64, dark: bool, inactive: bool) -> Self {
        let mut surface = PageSurface {
            viewport: Size { width: size[0], height: size[1] },
            dark,
            inactive,
            app_active: !inactive,
            renders_frames: true,
            ..PageSurface::default()
        };
        surface.grid = Grid { backing: scale, ..Grid::default() };
        let mut measure = DesktopMeasurer::new(scale);
        let page = Page::open_owned(&compiled(source), Trust::App, &[], &[], surface, &mut measure).unwrap();
        let bg = if dark { NIGHT_BG } else { DAY_BG };
        let capture = Capture::open_on(size[0] as f32, size[1] as f32, scale as f32, Some(bg)).unwrap();
        Self { page, surface, native: NativePage::default(), capture, scale }
    }

    fn slot(&self, name: &str) -> SlotId {
        let snap = self.page.snapshot().unwrap();
        let mut slots = snap.session.document().slots.iter();
        SlotId(
            slots
                .position(|slot| snap.session.values().string(slot.name).unwrap() == name)
                .unwrap() as u32,
        )
    }

    fn set_at(&mut self, now: f64, name: &str, value: StateInput<'_>) {
        self.surface.now = now;
        let slot = self.slot(name);
        let mut measure = DesktopMeasurer::new(self.scale);
        let _ = self
            .page
            .step(&[PageEvent::Set(slot, value)], &[], self.surface, &mut measure)
            .unwrap();
    }

    fn press_at(&mut self, now: f64, x: f64, y: f64) {
        self.surface.now = now;
        let point = Point { x, y };
        let events = [
            Touch::DragBegin { point },
            Touch::PressHandlerBegin { point, replacing: true },
            Touch::ClickPress { point, clicks: 1 },
        ];
        let inputs: Vec<_> = events.iter().map(|&event| TimedInput { time: now, event }).collect();
        let tap = |_, local: Option<Point>, _| Tap {
            local: local.unwrap_or_default(),
            ..Tap::default()
        };
        let mut measure = DesktopMeasurer::new(self.scale);
        let _ = self
            .page
            .step_inputs(&[], &inputs, self.surface, &mut measure, tap)
            .unwrap();
    }

    fn shot_at(&mut self, now: f64) -> image::RgbaImage {
        self.surface.now = now;
        let mut measure = DesktopMeasurer::new(self.scale);
        let _ = self.page.step(&[], &[], self.surface, &mut measure).unwrap();
        let snap = self.page.snapshot().unwrap();
        let scene = self.native.shot_scene(&snap).unwrap();
        let id = REV.fetch_add(1, Ordering::Relaxed);
        let rev = Revision { session: id, display: id, resources: id };
        match self.capture.render(rev, Input::Runtime(scene.frame())).unwrap() {
            Some(img) => img,
            None => self.capture.expose().unwrap(),
        }
    }
}

struct ReusableCapture {
    capture: Capture,
    size: [f64; 2],
    dark: bool,
}

impl ReusableCapture {
    fn new(size: [f64; 2], dark: bool) -> Self {
        let bg = if dark { NIGHT_BG } else { DAY_BG };
        let capture = Capture::open_on(size[0] as f32, size[1] as f32, 1., Some(bg)).unwrap();
        Self { capture, size, dark }
    }

    fn shot(&mut self, source: &str, times: &[f64]) -> image::RgbaImage {
        let mut surface = PageSurface {
            viewport: Size { width: self.size[0], height: self.size[1] },
            dark: self.dark,
            renders_frames: true,
            ..PageSurface::default()
        };
        surface.grid.backing = 1.;
        let mut measure = DesktopMeasurer::new(1.);
        let mut page = Page::open_owned(&compiled(source), Trust::App, &[], &[], surface, &mut measure).unwrap();
        for &t in times {
            surface.now = t;
            let _ = page.step(&[], &[], surface, &mut measure).unwrap();
        }
        let snap = page.snapshot().unwrap();
        let mut native = NativePage::default();
        let scene = native.shot_scene(&snap).unwrap();
        let id = REV.fetch_add(1, Ordering::Relaxed);
        let rev = Revision { session: id, display: id, resources: id };
        match self.capture.render(rev, Input::Runtime(scene.frame())).unwrap() {
            Some(img) => img,
            None => self.capture.expose().unwrap(),
        }
    }
}

fn max_diff(a: &image::RgbaImage, b: &image::RgbaImage) -> i32 {
    a.as_raw()
        .iter()
        .zip(b.as_raw())
        .map(|(&x, &y)| (i32::from(x) - i32::from(y)).abs())
        .max()
        .unwrap_or(255)
}

#[test]
fn stroked_mask_paints_the_same_ring_as_a_masked_picture() {
    let _guard = lock();
    let mut cap = ReusableCapture::new([90., 80.], false);
    let paints = [
        r##".gradient(colors: ["#34C76F", "#3DA1FD"], angle: 90)"##,
        r##".gradient(colors: ["#ff0000", "#00ff00", "#0000ff"], angle: 30)"##,
        r##".gradient(colors: ["#ff0000", "#00ff00", "#0000ff"], stops: [0.2, 0.3, 0.9], angle: 200)"##,
        r##".gradient(colors: ["#ff000080", "#0000ff"], angle: 0)"##,
        r##".gradient(type: "radial", colors: ["#ff0000", "#0000ff"])"##,
        r##".gradient(type: "conic", colors: ["#ff0000", "#0000ff"])"##,
        r##".fill("#3DA1FD")"##,
        r##".fill("#3DA1FD80")"##,
    ];
    for (index, paint) in paints.iter().enumerate() {
        for (path, width) in [(RING, 2.0), (ARCS, 2.0), (SQUARE, 2.0), (CORNER, 6.0)] {
            for place in ["", ".offset(x: 3.3, y: 4.6)", ".scale(1.2)", ".opacity(0.5)"] {
                let view = |mask: &str| {
                    format!("ZStack {{ Rect(){paint}.frame(width: 60, height: 60){mask}{place} }}.frame(width: 90, height: 80)")
                };
                let picture = format!(
                    r##"Path("{path}").contentMode("original").border("#FFFFFFFF", {width}).lineCap("round").frame(width: 60, height: 60)"##
                );
                let masked = cap.shot(&view(&format!(".mask {{ {picture} }}")), &[0.]);
                let drawn = cap.shot(
                    &view(&format!(r#".mask(path: "{path}", stroke: {width}, cap: "round")"#)),
                    &[0.],
                );
                let unique: HashSet<u8> = masked.as_raw().iter().copied().collect();
                assert!(unique.len() > 8, "{index} {path} {place}");
                assert!(
                    max_diff(&masked, &drawn) <= 3,
                    "{index} {path} {place}: diff={}",
                    max_diff(&masked, &drawn)
                );
            }
        }
    }
}

#[test]
fn gradient_keeps_its_place_on_open_ends_corners_and_loose_points() {
    let _guard = lock();
    let mut cap = ReusableCapture::new([90., 80.], false);
    let paint = r##".gradient(colors: ["#ff0000", "#0000ff"], angle: 30)"##;
    let loose = "M30 1A29 29 0 1 1 30 59M100 100";
    let cases = [
        ("M10 20L50 20", "butt", "miter"),
        ("M5 50L30 5L55 50", "butt", "round"),
        ("M5 50L30 5L55 50", "round", "bevel"),
        ("M5 50L30 5L55 50Z", "butt", "bevel"),
        (ARCS, "square", "round"),
        (loose, "round", "round"),
    ];
    for (path, cap_name, join) in cases {
        let view = |mask: &str| {
            format!("ZStack {{ Rect(){paint}.frame(width: 60, height: 60){mask} }}.frame(width: 90, height: 80)")
        };
        let picture = format!(
            r##"Path("{path}").contentMode("original").border("#FFFFFFFF", 8).lineCap("{cap_name}").lineJoin("{join}").frame(width: 60, height: 60)"##
        );
        let masked = cap.shot(&view(&format!(".mask {{ {picture} }}")), &[0.]);
        let drawn = cap.shot(
            &view(&format!(r#".mask(path: "{path}", stroke: 8, cap: "{cap_name}", join: "{join}")"#)),
            &[0.],
        );
        assert!(
            max_diff(&masked, &drawn) <= 2,
            "{path} {cap_name} {join}: diff={}",
            max_diff(&masked, &drawn)
        );
    }
}

#[test]
fn moving_ring_is_painted_like_a_still_one() {
    let _guard = lock();
    let mut cap = ReusableCapture::new([90., 80.], false);
    let gradient = r##"Rect().gradient(colors: ["#34C76F", "#3DA1FD"], angle: 90)"##;
    let solid = r##"Rect().fill("#3DA1FD")"##;
    let pairs = [
        (
            format!(r#"{gradient}.frame(width: 60, height: 60).mask(path: "{RING}", stroke: 4)"#),
            format!(r#"{gradient}.frame(width: 60, height: 60).mask(path: "{RING}", stroke: 2).keyframes(lineWidth: [2, 6], duration: 2, curve: "linear")"#),
        ),
        (
            format!(r#"{gradient}.frame(width: 60, height: 60).mask(path: "{RING}", stroke: 2).scale(1.5)"#),
            format!(r#"{gradient}.frame(width: 60, height: 60).mask(path: "{RING}", stroke: 2).keyframes(scale: [1, 2], duration: 2, curve: "linear")"#),
        ),
        (
            format!(r##"Rect().fill("#FF8000").frame(width: 60, height: 60).mask(path: "{RING}", stroke: 2)"##),
            format!(r##"{solid}.frame(width: 60, height: 60).mask(path: "{RING}", stroke: 2).keyframes(foreground: ["#FF8000", "#FF8000"], duration: 2)"##),
        ),
    ];
    for (still, moving) in &pairs {
        let a = cap.shot(&format!("ZStack {{ {still} }}.frame(width: 90, height: 80)"), &[0.]);
        let b = cap.shot(&format!("ZStack {{ {moving} }}.frame(width: 90, height: 80)"), &[0., 1.]);
        assert!(max_diff(&a, &b) <= 2, "{moving}: diff={}", max_diff(&a, &b));
    }
    for track in ["strokeEnd: [0, 1]", "strokeStart: [0.2, 0.6]"] {
        let view = |mask: &str| {
            format!(r##"ZStack {{ Rect().gradient(colors: ["#34C76F", "#3DA1FD"], angle: 0).frame(width: 60, height: 60){mask} }}.frame(width: 90, height: 80)"##)
        };
        let picture = format!(
            r##"Path("{RING}").contentMode("original").border("#FFFFFFFF", 2).lineCap("round").frame(width: 60, height: 60).keyframes({track}, duration: 2, curve: "linear")"##
        );
        let masked = cap.shot(&view(&format!(".mask {{ {picture} }}")), &[0., 1.]);
        let drawn = cap.shot(
            &view(&format!(r#".mask(path: "{RING}", stroke: 2, cap: "round").keyframes({track}, duration: 2, curve: "linear")"#)),
            &[0., 1.],
        );
        assert!(max_diff(&masked, &drawn) <= 2, "{track}: diff={}", max_diff(&masked, &drawn));
    }
}

#[test]
fn ripple_is_shown_inside_a_stroked_mask() {
    let _guard = lock();
    for paint in [r##".fill("#00ff00")"##, r##".gradient(colors: ["#00ff00", "#0000ff"])"##] {
        let src = format!(
            r##"ZStack {{ Rect(){paint}.ripple("#ff0000").frame(width: 60, height: 60).mask(path: "{RING}", stroke: 8).onTap {{}} }}.frame(width: 90, height: 80)"##
        );
        let mut page = ShotPage::open(&src, [90., 80.], 1., false);
        let still = page.shot_at(0.);
        page.press_at(0., 45., 15.);
        let rippled = page.shot_at(0.2);
        assert!(
            max_diff(&still, &rippled) > 100,
            "{paint}: diff={}",
            max_diff(&still, &rippled)
        );
    }
}

#[test]
fn turned_outlines_are_drawn_as_they_are() {
    let _guard = lock();
    let mut cap = ReusableCapture::new([90., 80.], false);
    let line = format!(r##"Path("{RING}").contentMode("original").border("#3DA1FD", 2).lineCap("round").frame(width: 60, height: 60)"##);
    let moving = format!(
        r#"{line}.stroke(start: 0, end: 0.0333).keyframes(strokeStart: [0, 0.0333, 0.0333, 0], times: [0, 0.45, 0.55, 1], duration: 2.5, repeat: true, curve: "linear")"#
    );
    let turning = r#".keyframes(rotation: [0, 360], duration: 4, repeat: true, curve: "linear")"#;
    let cases = [
        (moving, format!(".replicate(count: 30, rotation: 12, delay: 0.025){turning}")),
        (format!("{line}.rotation(20)"), ".opacity(0.5).rotation(30)".to_owned()),
        (line.clone(), ".cornerRadius(20).clip().rotation(30)".to_owned()),
        (line, ".scale(x: 1.4, y: 0.8)".to_owned()),
    ];
    for (inside, around) in &cases {
        let view = |other: &str| {
            format!("ZStack {{ ZStack {{ {inside} }}.frame(width: 60, height: 60){other}{around} }}.frame(width: 90, height: 80)")
        };
        for time in [0., 0.4, 1.3, 2.2] {
            let drawn = cap.shot(&view(""), &[0., time]);
            let unique: HashSet<u8> = drawn.as_raw().iter().copied().collect();
            assert!(unique.len() > 8, "{around} {time}");
            let hovered = cap.shot(&view(r#".hoverColor("card")"#), &[0., time]);
            assert_eq!(max_diff(&drawn, &hovered), 0, "{around} {time}");
        }
    }
}

fn is_red(img: &image::RgbaImage, x: f64, y: f64) -> bool {
    let p = img.get_pixel(x as u32, y as u32).0;
    p[0] > 150 && p[1] < 110 && p[2] < 110
}

fn arc_of(img: &image::RgbaImage, center: [f64; 2], radius: f64, width: f64) -> (f64, f64) {
    let red: Vec<bool> = (0..720)
        .map(|step| {
            let angle = (f64::from(step) / 2. - 90.) * PI / 180.;
            is_red(img, center[0] + angle.cos() * radius, center[1] + angle.sin() * radius)
        })
        .collect();
    let Some(gap) = red.iter().position(|&v| !v) else {
        return (0., 360.);
    };
    let Some(first) = (gap..gap + 720).find(|&i| red[i % 720]) else {
        return (0., 0.);
    };
    let cap = (width / 4. / radius).asin() * 360. / PI;
    let from = (first as f64 / 2. + cap) % 360.;
    let length = red.iter().filter(|&&v| v).count() as f64 / 2. - 2. * cap;
    (from, length)
}

fn check_arc(shown: (f64, f64), from: f64, length: f64, slack: f64, label: &str) {
    assert!((shown.0 - from).abs() <= slack, "{label}: from={} expected={from}", shown.0);
    assert!(
        (shown.1 - length).abs() <= slack * 2.,
        "{label}: length={} expected={length}",
        shown.1
    );
}

fn infinite_stage(ring_src: &str) -> String {
    format!("state progress = nil\nZStack(alignment: .topLeading) {{ {ring_src} }}.frame(width: 100, height: 100)")
}

fn infinite_ring(progress: &str, args: &str, width: i32, height: i32) -> String {
    format!(r##"InfiniteProgress({progress}{args}).color("#ff0000").frame(width: {width}, height: {height})"##)
}

#[test]
fn infinite_endless_arc_grows_and_shrinks_as_on_mac() {
    let _guard = lock();
    let mut cap = ReusableCapture::new([100., 100.], false);
    let src = infinite_stage(&infinite_ring("nil", ", lineWidth: 8", 100, 100));
    for (time, from, length) in [
        (0.6, 357.5, 85.1),
        (0.9, 69.0, 194.9),
        (1.5, 334.6, 238.6),
        (1.8, 167.9, 117.4),
        (3.0, 213.2, 58.4),
    ] {
        let img = cap.shot(&src, &[0., time]);
        check_arc(arc_of(&img, [50., 50.], 46., 8.), from, length, 3., &format!("{time}"));
    }
    let full = cap.shot(&src, &[0., 1.25]);
    assert_eq!(arc_of(&full, [50., 50.], 46., 8.).1, 360.);
    for time in [0., 2.5] {
        let empty = cap.shot(&src, &[0., time]);
        assert_eq!(arc_of(&empty, [50., 50.], 46., 8.).1, 0., "{time}");
    }
}

#[test]
fn infinite_new_fraction_glides_from_shown() {
    let _guard = lock();
    let src = infinite_stage(&infinite_ring("progress", ", lineWidth: 8", 100, 100));
    let shown = |time: f64| {
        let mut page = ShotPage::open(&src, [100., 100.], 1., false);
        page.set_at(0., "progress", StateInput::Double(0.4));
        let _ = page.shot_at(0.);
        if time >= 1. {
            page.set_at(1., "progress", StateInput::Double(0.6));
            let _ = page.shot_at(1.);
        }
        let img = page.shot_at(time);
        arc_of(&img, [50., 50.], 46., 8.)
    };
    check_arc(shown(0.3), 285.3, 86.2, 3., "from nothing");
    check_arc(shown(0.8), 45.2, 144., 3., "at the first fraction");
    check_arc(shown(1.1), 117.2, 180., 3., "half of the way");
    check_arc(shown(1.3), 165.2, 216., 3., "at the second fraction");
}

#[test]
fn infinite_ring_takes_line_and_inset_from_view() {
    let _guard = lock();
    let mut cap = ReusableCapture::new([100., 100.], false);
    let left = |cap: &mut ReusableCapture, ring_src: &str, row: f64| -> [Option<u32>; 2] {
        let img = cap.shot(&infinite_stage(ring_src), &[0., 1.]);
        let red: Vec<u32> = (0..40).filter(|&x| is_red(&img, f64::from(x), row)).collect();
        [red.first().copied(), red.last().copied()]
    };
    assert_eq!(left(&mut cap, &infinite_ring("1", "", 80, 80), 40.), [Some(3), Some(5)]);
    assert_eq!(
        left(&mut cap, &infinite_ring("1", ", lineWidth: 10, inset: 20", 100, 100), 50.),
        [Some(10), Some(19)]
    );
}

#[test]
fn infinite_reduced_motion_draws_the_same_ring() {
    let _guard = lock();
    let src = infinite_stage(&infinite_ring("nil", ", lineWidth: 8", 100, 100));
    let mut still = ShotPage::open(&src, [100., 100.], 1., false);
    still.surface.reduces_motion = true;
    let _ = still.shot_at(0.);
    let a = still.shot_at(0.6);

    let mut normal = ShotPage::open(&src, [100., 100.], 1., false);
    let _ = normal.shot_at(0.);
    let b = normal.shot_at(0.6);
    assert_eq!(a, b);
}

#[test]
fn infinite_ring_runs_on_the_clock_of_its_view() {
    let _guard = lock();
    let mut cap = ReusableCapture::new([100., 100.], false);
    let slow = infinite_stage(&format!("{}.speed(0.5)", infinite_ring("nil", ", lineWidth: 8", 100, 100)));
    let normal = infinite_stage(&infinite_ring("nil", ", lineWidth: 8", 100, 100));
    assert_eq!(cap.shot(&slow, &[0., 1.2]), cap.shot(&normal, &[0., 0.6]));

    let source = infinite_stage(&format!(
        "ZStack {{ {}.beginTime(1) }}.replicate(count: 2, x: 50, delay: 0.5)",
        infinite_ring("nil", ", lineWidth: 8", 50, 50)
    ));
    let copies = cap.shot(&source, &[0., 2.4]);
    check_arc(arc_of(&copies, [25., 25.], 21., 8.), 263., 286.2, 5., "the first");
    check_arc(arc_of(&copies, [75., 25.], 21., 8.), 69., 194.9, 5., "the second");

    let held = cap.shot(&source, &[0., 1.708]);
    let mut paused = ShotPage::open_with(&source, [100., 100.], 1., false, true);
    for time in [0., 0.5, 2.] {
        assert_eq!(paused.shot_at(time), held, "paused at {time}");
    }
    paused.surface.inactive = false;
    paused.surface.app_active = true;
    assert_eq!(held, paused.shot_at(2.));
}

#[test]
fn infinite_wide_ring_is_wide_as_frame_and_cut_by_it() {
    let _guard = lock();
    let mut cap = ReusableCapture::new([100., 100.], false);
    let src = infinite_stage(&infinite_ring("1", ", lineWidth: 8", 100, 40));
    let img = cap.shot(&src, &[0., 1.]);
    for x in [3., 96.] {
        assert!(is_red(&img, x, 20.), "{x}");
    }
    for y in [0., 39., 41., 64.] {
        assert!(!is_red(&img, 50., y), "{y}");
    }
    assert!(!is_red(&img, 12., 44.));
}

struct Fade<'a> {
    colors: &'a [&'a str],
    stops: &'a [f64],
    start: [f64; 2],
    end: [f64; 2],
    size: [f64; 2],
    opacity: f64,
}

impl<'a> Fade<'a> {
    fn simple(colors: &'a [&'a str]) -> Self {
        Self {
            colors,
            stops: &[],
            start: [0.5, 0.5],
            end: [1., 1.],
            size: [60., 60.],
            opacity: 1.,
        }
    }

    fn source(&self) -> String {
        let names = self
            .colors
            .iter()
            .map(|c| format!(r#""{c}""#))
            .collect::<Vec<_>>()
            .join(", ");
        let stops = if self.stops.is_empty() {
            String::new()
        } else {
            let list = self
                .stops
                .iter()
                .map(|s| format!("{s}"))
                .collect::<Vec<_>>()
                .join(", ");
            format!(", stops: [{list}]")
        };
        format!(
            r#"Rect().gradient(colors: [{names}]{stops}, type: "radial", start: [{}, {}], end: [{}, {}]).frame(width: {}, height: {}).opacity({})"#,
            self.start[0],
            self.start[1],
            self.end[0],
            self.end[1],
            self.size[0] as i32,
            self.size[1] as i32,
            self.opacity
        )
    }

    fn color(&self, x: f64, y: f64, theme: &Theme) -> [f64; 3] {
        let inks: Vec<[f64; 4]> = self.colors.iter().map(|c| resolve_color(c, theme)).collect();
        let places: Vec<f64> = if self.stops.is_empty() {
            (0..inks.len()).map(|i| i as f64 / (inks.len() - 1) as f64).collect()
        } else {
            self.stops.to_vec()
        };
        let at = ((x - self.start[0]) / (self.end[0] - self.start[0]))
            .hypot((y - self.start[1]) / (self.end[1] - self.start[1]))
            .min(1.);
        let next = places.iter().position(|&p| p > at).unwrap_or(inks.len());
        let i = next.saturating_sub(1).min(inks.len() - 2);
        let part = ((at - places[i]) / (places[i + 1] - places[i])).clamp(0., 1.);
        let from = inks[i];
        let to = inks[i + 1];
        let mixed = |a: f64, b: f64| a + (b - a) * part;
        let alpha = mixed(from[3], to[3]) * self.opacity;
        [
            (mixed(from[0], to[0]) * alpha + (128. / 255.) * (1. - alpha)) * 255.,
            (mixed(from[1], to[1]) * alpha + (128. / 255.) * (1. - alpha)) * 255.,
            (mixed(from[2], to[2]) * alpha + (128. / 255.) * (1. - alpha)) * 255.,
        ]
    }
}

fn resolve_color(spec: &str, theme: &Theme) -> [f64; 4] {
    if spec == "clear" {
        return [0., 0., 0., 0.];
    }
    if let Some(hex) = spec.strip_prefix('#') {
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap() as f64 / 255.;
        return match hex.len() {
            6 => [byte(0), byte(2), byte(4), 1.],
            8 => [byte(0), byte(2), byte(4), byte(6)],
            _ => panic!("unexpected hex {spec}"),
        };
    }
    if let Some((name, op)) = spec.split_once('@') {
        let mut c = theme.token(name);
        c[3] *= op.parse::<f64>().unwrap();
        return c;
    }
    theme.token(spec)
}

fn check_every_pixel(fade: &Fade<'_>, dark: bool, limit: f64, rows: usize) {
    let w = fade.size[0] as u32;
    let h = fade.size[1] as u32;
    let src = format!(
        r##"ZStack {{ {} }}.fillWidth().fillHeight().background("#808080")"##,
        fade.source()
    );
    let mut page = ShotPage::open(&src, [fade.size[0] + 20., fade.size[1] + 20.], 1., dark);
    let shown = page.shot_at(0.);
    let theme = page.page.snapshot().unwrap().layout.theme.clone();
    assert_eq!(shown.width(), w + 20);
    let mut furthest = 0.0_f64;
    let mut jump = 0.0_f64;
    for y in (0..h).step_by(rows) {
        let mut before: Option<([f64; 3], [f64; 3])> = None;
        for x in 0..w {
            let p = shown.get_pixel(x + 10, y + 10).0;
            let found = [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])];
            let goal = fade.color((f64::from(x) + 0.5) / f64::from(w), (f64::from(y) + 0.5) / f64::from(h), &theme);
            for i in 0..3 {
                furthest = furthest.max((found[i] - goal[i]).abs());
                if let Some((bf, bg)) = before {
                    jump = jump.max((found[i] - bf[i]).abs() - (goal[i] - bg[i]).abs());
                }
            }
            before = Some((found, goal));
        }
    }
    assert!(furthest <= limit, "{}: furthest={furthest} > {limit}", fade.source());
    assert!(jump <= limit, "{}: jump={jump} > {limit}", fade.source());
}

#[test]
fn radial_gradient_every_pixel_has_its_own_color() {
    let _guard = lock();
    let blue = ["#ffffff", "#1060c0"];
    check_every_pixel(&Fade::simple(&blue), false, 2., 1);
    check_every_pixel(
        &Fade {
            colors: &["#ff0000", "#00ff00", "#0000ff"],
            stops: &[0.1, 0.45, 0.9],
            ..Fade::simple(&[])
        },
        false,
        2.,
        1,
    );
    check_every_pixel(
        &Fade {
            colors: &["#ffffff", "#ffffff", "#ffffff00"],
            stops: &[0., 0.72, 1.],
            ..Fade::simple(&[])
        },
        false,
        2.,
        1,
    );
    check_every_pixel(&Fade::simple(&["#ffffff", "clear"]), false, 2., 1);
    check_every_pixel(
        &Fade {
            colors: &["#ffb62766", "#0040ff"],
            opacity: 0.5,
            ..Fade::simple(&[])
        },
        false,
        2.5,
        1,
    );
    check_every_pixel(
        &Fade {
            size: [90., 40.],
            ..Fade::simple(&blue)
        },
        false,
        2.,
        1,
    );
    check_every_pixel(
        &Fade {
            start: [0.3, 0.1],
            end: [0.8, 0.9],
            size: [80., 50.],
            ..Fade::simple(&blue)
        },
        false,
        2.,
        1,
    );
}

#[test]
fn radial_gradient_large_is_as_smooth_as_small() {
    let _guard = lock();
    let size = [900., 640.];
    check_every_pixel(&Fade { size, ..Fade::simple(&["#ffffff", "#000000"]) }, false, 2.5, 7);
    check_every_pixel(
        &Fade {
            colors: &["#ffffff", "#1060c0"],
            start: [0.1, 0.2],
            end: [0.9, 1.],
            size,
            ..Fade::simple(&[])
        },
        false,
        2.5,
        7,
    );
    check_every_pixel(
        &Fade {
            colors: &["#ffffff", "#ffffff", "clear"],
            stops: &[0., 0.78, 1.],
            size,
            ..Fade::simple(&[])
        },
        false,
        4.,
        7,
    );
}

#[test]
fn radial_gradient_theme_colors_mixed_day_and_night() {
    let _guard = lock();
    for dark in [false, true] {
        check_every_pixel(&Fade::simple(&["accent", "background"]), dark, 2., 1);
        check_every_pixel(&Fade::simple(&["text@0.8", "text@0"]), dark, 2., 1);
    }
}

#[test]
fn radial_gradient_turned_circle_keeps_its_colors() {
    let _guard = lock();
    let fade = r##"Rect().gradient(colors: ["#ffffff", "#1060c0"], type: "radial").frame(width: 60, height: 60)"##;
    let wrap = |body: &str| format!(r##"ZStack {{ {body} }}.fillWidth().fillHeight().background("#808080")"##);
    let mut cap = ReusableCapture::new([100., 100.], false);
    let straight = cap.shot(&wrap(fade), &[0.]);
    let turned = cap.shot(&wrap(&format!("{fade}.rotation(30)")), &[0.]);
    for y in 20..80 {
        for x in 20..80 {
            if (f64::from(x) - 49.5).hypot(f64::from(y) - 49.5) < 28. {
                let a = straight.get_pixel(x, y).0;
                let b = turned.get_pixel(x, y).0;
                let diff = (i32::from(a[0]) - i32::from(b[0]))
                    .abs()
                    .max((i32::from(a[1]) - i32::from(b[1])).abs())
                    .max((i32::from(a[2]) - i32::from(b[2])).abs());
                assert!(diff <= 2, "{x}, {y}: diff={diff}");
            }
        }
    }
}
