#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_glass::{
    wave::{WaveFields, WaveModel, WaveSpec},
    wave_rules::{BAR_ALPHAS, WaveColors, WaveShapes, should_animate_wave, step as wave_step},
};
use loom_render::{
    Frame,
    geometry::Affine as RenderAffine,
    list::Surface as RenderSurface,
    scene_drawing::SceneDrawing,
    scene_lens::Panel,
    software::paint,
};
use loom_runtime::{
    access::AccessHost,
    controls::{
        Point,
        actions::Tap,
        batch::{Input as Touch, TimedInput},
        page::{GlassPress, PointerRoute},
        tab_feedback::Stretch,
    },
    display::{
        Affine, Op, Step,
        glass_wave::{Arc as WaveArc, WaveArea},
    },
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::{SlotId, Trust},
    page::{Page, Surface},
    session::{Event, Input as StateInput},
};
use std::collections::{HashMap, HashSet};

struct Host;

impl AccessHost for Host {}
impl TextHost for Host {
    fn text(&mut self, item: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer {
            size: Size {
                width: item.text.chars().count().max(1) as f64 * 8.,
                height: 16.,
            },
            reusable: true,
        }
    }

    fn image(&mut self, _: &str) -> Size {
        Size {
            width: 20.,
            height: 20.,
        }
    }
}

fn compiled(source: &str) -> Vec<u8> {
    let options = Options {
        trust: loom_compiler::Trust::App,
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

struct Screen {
    page: Page<'static>,
    surface: Surface,
}

impl Screen {
    fn open(source: &str, width: f64, height: f64) -> Self {
        let surface = Surface {
            viewport: Size { width, height },
            now: 0.,
            resources: 1,
            ..Surface::default()
        };
        let mut page =
            Page::open_owned(&compiled(source), Trust::App, &[], &[], surface, &mut Host).unwrap();
        page.set_scene_only(true);
        let mut screen = Self { page, surface };
        screen.step_at(0.);
        screen
    }

    fn step_at(&mut self, time: f64) -> bool {
        self.surface.now = time;
        self.page
            .step(&[], &[], self.surface, &mut Host)
            .unwrap()
            .moves_on
    }

    fn set_bool(&mut self, slot: u32, value: bool, time: f64) -> bool {
        self.surface.now = time;
        self.page
            .step(
                &[Event::Set(SlotId(slot), StateInput::Bool(value))],
                &[],
                self.surface,
                &mut Host,
            )
            .unwrap()
            .moves_on
    }

    fn set_int(&mut self, slot: u32, value: i64, time: f64) -> bool {
        self.surface.now = time;
        self.page
            .step(
                &[Event::Set(SlotId(slot), StateInput::Int(value))],
                &[],
                self.surface,
                &mut Host,
            )
            .unwrap()
            .moves_on
    }

    fn touch(&mut self, time: f64, events: &[Touch<'_>]) -> bool {
        self.surface.now = time;
        let timed: Vec<_> = events
            .iter()
            .copied()
            .map(|event| TimedInput { time, event })
            .collect();
        self.page
            .step_inputs(&[], &timed, self.surface, &mut Host, |_, _, _| {
                Tap::default()
            })
            .unwrap()
            .0
            .moves_on
    }

    fn down(&mut self, time: f64, x: f64, y: f64) -> bool {
        self.touch(time, &[Touch::Press { point: Point { x, y } }])
    }

    fn drag(&mut self, time: f64, x: f64, y: f64) -> bool {
        self.touch(
            time,
            &[Touch::MovePress {
                point: Point { x, y },
                threshold: 4.,
            }],
        )
    }

    fn up(&mut self, time: f64, x: f64, y: f64) -> bool {
        self.touch(
            time,
            &[Touch::Release {
                point: Point { x, y },
                window_local: None,
                cancelled: false,
            }],
        )
    }

    fn cancel(&mut self, time: f64) -> bool {
        self.touch(time, &[Touch::CancelPress])
    }

    fn forward_by_id(&mut self, presses: &[(&str, [f64; 4])]) -> usize {
        let mut items = Vec::new();
        for &(id, pose) in presses {
            if let Some(instance) = self.page.named_instance(id) {
                let snap = self.page.snapshot().unwrap();
                if let Some(el) = snap.layout.element(instance as usize) {
                    items.push((snap.layout.identity(el), pose, None));
                }
            }
        }
        let count = items.len();
        self.page.forward_glass_presses(items);
        count
    }

    fn clear_forwarded(&mut self) {
        self.page.forward_glass_presses(std::iter::empty());
    }

    fn icons(&self) -> HashMap<String, Frame> {
        let snap = self.page.snapshot().unwrap();
        let Some(scene) = snap.display.drawing() else {
            return HashMap::new();
        };
        let instances = snap.session.instances();
        let properties = snap.session.properties();
        let values = snap.session.values();
        let mut open: Vec<(usize, Affine)> = vec![(usize::MAX, Affine::moved(0., 0.))];
        let mut found = HashMap::new();
        for (at, cmd) in scene.commands.iter().enumerate() {
            while open.last().unwrap().0 <= at {
                open.pop();
            }
            let turn = open.last().unwrap().1;
            match cmd.step {
                Step::Group { effect, end } => {
                    let inner = scene.flat_turn(effect).map_or(turn, |t| t.then(turn));
                    open.push((end as usize, inner));
                }
                Step::Content(Op::Picture { frame, .. }) => {
                    if let Some(props) = instances
                        .get(cmd.instance as usize)
                        .and_then(|item| item.properties.slice(properties))
                        && let Some(prop) = props.iter().rfind(|p| p.key == 29 && p.action.is_none())
                        && let loom_runtime::model::Value::String(id) = prop.value
                        && let Ok(name) = values.string(id)
                    {
                        found.insert(name.to_owned(), turn.bounds(frame));
                    }
                }
                _ => {}
            }
        }
        found
    }

    fn glass_panels(&self) -> Vec<(u32, Frame, f64, [f64; 2])> {
        let snap = self.page.snapshot().unwrap();
        let scene = snap.display.drawing().unwrap();
        let mut open: Vec<(usize, Affine)> = vec![(usize::MAX, Affine::moved(0., 0.))];
        let mut panels = Vec::new();
        for &(range, style) in &scene.glass {
            let start = range.start as usize;
            let end = start + range.count as usize;
            open.clear();
            open.push((usize::MAX, Affine::moved(0., 0.)));
            for (at, cmd) in scene.commands.iter().enumerate().take(start + 1) {
                while open.last().unwrap().0 <= at {
                    open.pop();
                }
                if at < start
                    && let Step::Group { effect, end: g_end } = cmd.step
                {
                    let turn = open.last().unwrap().1;
                    let inner = scene.flat_turn(effect).map_or(turn, |t| t.then(turn));
                    open.push((g_end as usize, inner));
                }
            }
            let turn = open.last().unwrap().1;
            let render_t = RenderAffine {
                a: turn.a,
                b: turn.b,
                c: turn.c,
                d: turn.d,
                tx: turn.tx,
                ty: turn.ty,
            };
            if let Some(cmd) = scene.commands.get(start..end).and_then(|slice| {
                slice
                    .iter()
                    .find(|c| matches!(c.step, Step::Fill { .. }))
            }) && let Step::Fill { shell, .. } = cmd.step
            {
                let radius = style.radius.unwrap_or(shell.radii[0]);
                let p = Panel::rounded(render_t, shell.frame, radius);
                panels.push((cmd.element, p.frame, p.radius, p.stretch));
            }
        }
        panels
    }

    fn glass_frame_for_id(&self, id: &str) -> Option<Frame> {
        let instance = self.page.named_instance(id)?;
        let snap = self.page.snapshot().unwrap();
        let el = snap.layout.element(instance as usize)?;
        self.glass_panels()
            .into_iter()
            .find(|(e, ..)| *e == el)
            .map(|(_, frame, ..)| frame)
    }

    fn bgra(&self) -> Vec<u8> {
        let snap = self.page.snapshot().unwrap();
        let viewport = Frame {
            x: 0.,
            y: 0.,
            width: self.surface.viewport.width,
            height: self.surface.viewport.height,
        };
        let Some(scene) = snap.display.drawing() else {
            return vec![0; viewport.width as usize * viewport.height as usize * 4];
        };
        let drawing = SceneDrawing::new(scene, viewport, &(), &snap.display).unwrap();
        let surface = RenderSurface {
            width: viewport.width as f32,
            height: viewport.height as f32,
            scale: 1.,
            effects: true,
        };
        paint(surface, drawing.list(), &drawing.content)
            .unwrap()
            .bgra()
            .to_vec()
    }
}

fn mid_x(f: Frame) -> f64 {
    f.x + f.width * 0.5
}

fn mid_y(f: Frame) -> f64 {
    f.y + f.height * 0.5
}

fn near(a: f64, b: f64, eps: f64, label: &str) {
    assert!((a - b).abs() <= eps, "{label}: {a} != {b} (eps {eps})");
}

fn stretch_pose(w: f64, h: f64, dx: f64, dy: f64) -> [f64; 4] {
    let s = Stretch::tracking(Point { x: w, y: h }, Point { x: dx, y: dy }, 4.);
    [s.scale.x, s.scale.y, s.translation.x, s.translation.y]
}

fn analytic_spring(mass: f64, stiffness: f64, damping: f64, t: f64) -> f64 {
    let decay = damping / (2. * mass);
    let speed = (stiffness / mass - decay * decay).sqrt();
    1. - (-decay * t).exp() * ((speed * t).cos() + decay / speed * (speed * t).sin())
}

fn button_source(w: f64, h: f64, x: f64, y: f64, icon: &str) -> String {
    let r = h / 2.;
    format!(
        r#"ZStack {{ Image("{icon}").frame(width: 20, height: 20) }}.frame(width: {w}, height: {h}).glass(radius: {r}, interactive: true).onTap {{ emit("tap") }}.offset(x: {x}, y: {y})"#
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rgb([f64; 3]);

fn mix_rgb(a: &Rgb, b: &Rgb, t: f64) -> Rgb {
    Rgb(std::array::from_fn(|i| a.0[i] + (b.0[i] - a.0[i]) * t))
}

struct WaveTracker {
    spec: WaveSpec,
    shapes: WaveShapes,
    colors: WaveColors<Rgb, Rgb>,
    active: bool,
    still: bool,
    drawn: Option<f64>,
}

impl WaveTracker {
    fn new(fields: WaveFields) -> Self {
        let spec = WaveSpec::new(fields);
        let mut shapes = WaveShapes::default();
        shapes.configure(&spec, &WaveSpec::default());
        Self {
            spec,
            shapes,
            colors: WaveColors::default(),
            active: false,
            still: false,
            drawn: None,
        }
    }

    fn flows(&self) -> bool {
        should_animate_wave(
            self.spec.flat,
            || self.still,
            self.shapes.disc().map(|d| d.is_settled()),
            self.spec.animated,
            || self.active,
        )
    }

    fn is_moving(&self) -> bool {
        self.flows() || self.colors.is_fading()
    }

    fn update(&mut self, level: f64, ends: [Rgb; 2], active: bool, still: bool, time: f64) {
        self.active = active;
        self.still = still;
        if self.shapes.hears(level) {
            self.shapes.set_level(level, &self.spec);
        }
        if let Some(last) = self.drawn
            && time > last
        {
            let seconds = wave_step(time - last);
            if self.flows() {
                self.shapes.advance(seconds);
            }
            self.colors.advance(seconds);
        }
        self.drawn = Some(time);
        self.colors.change(ends.to_vec(), !still);
        self.colors.show(ends.to_vec(), mix_rgb);
    }
}

#[test]
fn glass_wave_bar_moves_only_in_an_active_app() {
    let ends = [Rgb([0., 0., 0.]), Rgb([1., 1., 1.])];
    let mut bar = WaveTracker::new(WaveFields {
        seed: Some(7),
        ..Default::default()
    });
    bar.update(1., ends, false, false, 0.);
    assert!(!bar.is_moving());
    bar.update(1., ends, true, false, 1.);
    assert!(bar.is_moving());
    bar.update(1., ends, true, false, 9.);
    assert!(bar.is_moving());
    bar.update(1., ends, false, false, 10.);
    assert!(!bar.is_moving());

    let mut page = Screen::open("GlassWave(level: 1, seed: 7)", 400., 100.);
    page.surface.inactive = true;
    page.surface.app_active = false;
    assert!(!page.step_at(1.));
    page.surface.app_active = true;
    assert!(page.step_at(2.));
    page.surface.app_active = false;
    assert!(!page.step_at(3.));
    page.surface.inactive = false;
    assert!(page.step_at(4.));
}

#[test]
fn an_active_app_moves_only_the_wave_of_a_native_page_behind_another_window() {
    let show = |source: &str, app_active| {
        let mut page = Screen::open(source, 100., 100.);
        page.page.set_native_loops();
        (page.surface.inactive, page.surface.app_active) = (true, app_active);
        [1., 1.25, 1.5].map(|time| {
            page.step_at(time);
            let scene = page.page.snapshot().unwrap().display.drawing().unwrap();
            (page.page.motion_schedule(), scene.dust_time(), format!("{:?}", scene.commands))
        })
    };
    for source in [
        r#"Text(spans: [["text": "hidden", "spoiler": true]])"#,
        r#"Rect().frame(width: 50, height: 50).particles(style: "spoiler", stationary: true, revealed: false)"#,
        r#"Rect().frame(width: 50, height: 50).particles(birthRate: 20, lifetime: 2, velocity: 30)"#,
        "Spinner().frame(width: 40, height: 40)",
        "InfiniteProgress().frame(width: 40, height: 40)",
        r#"Rect().frame(width: 50, height: 50).particles(birthRate: 10, lifetime: 1, velocity: 40, engine: "spritekit")"#,
        r##"Rect().fill("#ff0000").frame(width: 20, height: 20).keyframes(x: [0, 60], duration: 1, repeat: true, curve: "linear")"##,
    ] {
        assert_eq!(show(source, true), show(source, false), "{source}");
    }
    for app_active in [true, false] {
        let shown = show("GlassWave(level: 1, seed: 7)", app_active);
        assert!(shown.iter().all(|((moves, due), ..)| (*moves || due.is_finite()) == app_active));
    }
}

#[test]
fn glass_wave_flat_or_still_bar_rests() {
    let ends = [Rgb([0., 0., 0.]), Rgb([1., 1., 1.])];
    for fields in [
        WaveFields {
            flat: true,
            ..Default::default()
        },
        WaveFields {
            animated: Some(false),
            ..Default::default()
        },
    ] {
        let mut bar = WaveTracker::new(fields);
        bar.update(1., ends, true, false, 0.);
        assert!(!bar.is_moving());
    }
}

#[test]
fn glass_wave_reduced_motion_stops_wave_and_color_fade() {
    let black = Rgb([0., 0., 0.]);
    let white = Rgb([1., 1., 1.]);
    for disc in [None, Some(40.)] {
        let mut wave = WaveTracker::new(WaveFields {
            seed: Some(7),
            disc,
            ..Default::default()
        });
        wave.update(1., [black, black], true, false, 0.);
        assert!(wave.is_moving());
        wave.update(1., [white, white], true, true, 1.);
        assert!(!wave.is_moving());
        assert_eq!(wave.colors.shown(), &[white, white]);
    }
}

#[test]
fn glass_wave_disc_rests_after_its_rings_are_back() {
    let mut screen = Screen::open(
        "state on = false\nGlassWave(level: 1, animated: on, disc: 40, seed: 7)",
        400.,
        200.,
    );
    assert!(!screen.step_at(0.));
    screen.set_bool(0, true, 0.);
    for i in 0..30 {
        assert!(screen.step_at(f64::from(i) / 60.), "frame {i}");
    }
    assert!(screen.set_bool(0, false, 0.5));
    let mut moving = true;
    for i in 31..45 {
        moving = screen.step_at(f64::from(i) / 60.);
    }
    assert!(!moving);
}

#[test]
fn glass_wave_without_room_asks_for_no_frames() {
    for width in [0, 40] {
        let source =
            format!("ZStack {{ GlassWave(level: 1, disc: 40).frame(width: {width}, height: 40) }}");
        let mut screen = Screen::open(&source, 400., 200.);
        for time in [0.0, 1.0] {
            assert_eq!(!screen.step_at(time), width == 0, "width {width} at {time}");
        }
    }
}

#[test]
fn glass_wave_bar_flat_bar_and_disc_draw_distinct_pictures() {
    let cases = [
        "Spacer()",
        "GlassWave(seed: 7).frame(width: 100, height: 100)",
        "GlassWave(flat: true, seed: 7).frame(width: 100, height: 100)",
        "GlassWave(seed: 7, disc: 40).frame(width: 100, height: 100)",
    ];
    let pictures: Vec<Vec<u8>> = cases
        .iter()
        .map(|body| Screen::open(&format!("ZStack {{ {body} }}"), 120., 120.).bgra())
        .collect();
    let unique: HashSet<&Vec<u8>> = pictures.iter().collect();
    assert_eq!(unique.len(), pictures.len());
}

#[test]
fn glass_wave_color_change_fades_and_then_rests() {
    let black = Rgb([0., 0., 0.]);
    let white = Rgb([1., 1., 1.]);
    let mut wave = WaveTracker::new(WaveFields {
        animated: Some(false),
        seed: Some(7),
        ..Default::default()
    });
    wave.update(0., [black, black], true, false, 0.);
    assert!(!wave.is_moving());
    wave.update(0., [white, white], true, false, 1.);
    assert!(wave.is_moving());
    assert_eq!(wave.colors.shown()[0].0[0], 0.);
    for time in [1.03, 1.06, 1.09, 1.12, 1.15] {
        wave.update(0., [white, white], true, false, time);
    }
    assert!(wave.is_moving());
    near(wave.colors.shown()[0].0[0], 0.5, 1e-9, "mid fade");
    wave.update(0., [white, white], true, false, 9.);
    near(wave.colors.shown()[0].0[0], 2. / 3., 1e-9, "50ms clamped late frame");
    for time in [9.05, 9.11, 9.2] {
        wave.update(0., [white, white], true, false, time);
    }
    assert!(!wave.is_moving());
    assert_eq!(wave.colors.shown(), &[white, white]);
}

#[test]
fn glass_wave_crests_join_the_ends_of_the_bar() {
    let spec = WaveSpec::new(WaveFields {
        seed: Some(7),
        ..Default::default()
    });
    let mut model = WaveModel::new(3, Some(7));
    model.set_level(1.);
    for _ in 0..40 {
        model.advance(1. / 60.);
    }
    let values = model.parameters(400., &spec);
    let area = WaveArea::Bar {
        width: 400.,
        rest: spec.rest,
        amplitude: spec.amplitude,
    };
    for shape in 0..3 {
        let mut arcs = vec![WaveArc::default(); area.arc_count()];
        let (_, opacity) = area.crest(&values, shape, &mut arcs).unwrap();
        assert_eq!(arcs.len(), 5);
        near(arcs[0].start[0], 17.5, 0.001, "start x");
        near(arcs[0].start[1], 35., 0.001, "start y");
        near(arcs[4].end[0], 382.5, 0.001, "end x");
        near(arcs[4].end[1], 35., 0.001, "end y");
        for pair in arcs.windows(2) {
            assert_eq!(pair[0].end, pair[1].start);
        }
        assert_eq!(opacity, BAR_ALPHAS[shape]);
    }
    let mut arcs = vec![WaveArc::default(); area.arc_count()];
    assert!(area.crest(&values[..values.len() - 1], 0, &mut arcs).is_none());
    assert!(area.crest(&values, 3, &mut arcs).is_none());
}

#[test]
fn glass_wave_disc_respects_crests_and_computes_exact_cubic_horizontal_bounds() {
    let one = Screen::open(
        r##"ZStack { GlassWave(level: 1.5, animated: false, disc: 40, crests: 1, colors: ["#FF3B30", "#0A84FF"], seed: 7).frame(width: 40, height: 40) }.frame(width: 100, height: 100).background("#FFFFFF")"##,
        100.,
        100.,
    )
    .bgra();
    let three = Screen::open(
        r##"ZStack { GlassWave(level: 1.5, animated: false, disc: 40, crests: 3, colors: ["#FF3B30", "#0A84FF"], seed: 7).frame(width: 40, height: 40) }.frame(width: 100, height: 100).background("#FFFFFF")"##,
        100.,
        100.,
    )
    .bgra();
    assert_ne!(one, three);

    let knots: [f32; 16] = [
        1., -1., 1., 1., 0.5, 1., -0.5, 1., -1., 1., -1., -1., -0.5, -1., 0.5, -1.,
    ];
    let mut ring = Vec::with_capacity(34);
    ring.extend_from_slice(&knots);
    ring.extend_from_slice(&knots);
    ring.extend_from_slice(&[0., 1.]);
    let mut values = Vec::with_capacity(34 * 3 + 2);
    for _ in 0..3 {
        values.extend_from_slice(&ring);
    }
    values.extend_from_slice(&[1., 0.5]);

    let area = WaveArea::Disc {
        center: [10., 10.],
    };
    let mut arcs = vec![WaveArc::default(); area.arc_count()];
    let ([low, high], _) = area.crest(&values, 2, &mut arcs).unwrap();
    assert_eq!(arcs.len(), 8);
    assert!(low < 10.);
    assert!(high > 10.);
    near(low, 9. - 0.75 / 17.0_f64.sqrt(), 1e-12, "disc low");
    near(high, 11. + 0.75 / 17.0_f64.sqrt(), 1e-12, "disc high");
}

#[test]
fn glass_wave_half_opacity_matches_half_of_opaque_wave_and_turns_gradient() {
    let opaque = Screen::open(
        r##"GlassWave(level: 1.5, animated: false, colors: ["#FF3B30", "#0A84FF"], seed: 7).frame(width: 220, height: 80).background("#FFFFFF")"##,
        220.,
        80.,
    )
    .bgra();
    let half = Screen::open(
        r##"ZStack { GlassWave(level: 1.5, animated: false, colors: ["#FF3B30", "#0A84FF"], seed: 7).frame(width: 220, height: 80).opacity(0.5) }.frame(width: 220, height: 80).background("#FFFFFF")"##,
        220.,
        80.,
    )
    .bgra();
    for y in 2..78 {
        let idx = (y * 220 + 110) * 4;
        for c in 0..3 {
            let a = i32::from(opaque[idx + c]);
            let b = i32::from(half[idx + c]);
            assert!((b - (a + 255) / 2).abs() <= 2, "y={y} c={c}: {b} vs {}", (a + 255) / 2);
        }
    }

    let turned = Screen::open(
        r##"ZStack { GlassWave(level: 1.5, animated: false, colors: ["#FF3B30", "#0A84FF"], seed: 7).frame(width: 150, height: 70).rotation(90) }.frame(width: 180, height: 180).background("#FFFFFF")"##,
        180.,
        180.,
    )
    .bgra();
    let top_idx = (30 * 180 + 105) * 4;
    let bot_idx = (150 * 180 + 105) * 4;
    assert!(i32::from(turned[top_idx + 2]) > i32::from(turned[bot_idx + 2]) + 40);
    assert!(i32::from(turned[bot_idx]) > i32::from(turned[top_idx]) + 40);
}

#[test]
fn glass_pull_released_glass_asks_for_no_frames_once_still() {
    let source = format!(
        "ZStack(alignment: .topLeading) {{\n{}\n}}.frame(width: 400, height: 300)",
        button_source(40., 40., 100., 120., "icon")
    );
    let mut screen = Screen::open(&source, 400., 300.);
    let rest = screen.icons()["icon"];
    screen.down(0., 120., 140.);
    screen.step_at(1.);
    screen.up(1., 120., 140.);
    let mut frames = Vec::new();
    while frames.len() < 200 {
        let moving = screen.step_at(1. + frames.len() as f64 / 60.);
        frames.push(screen.icons()["icon"]);
        if !moving {
            break;
        }
    }
    assert_eq!(*frames.last().unwrap(), rest);
    near(frames[frames.len() - 2].x, rest.x, 0.03, "penultimate minX");
    assert!((30..60).contains(&frames.len()), "count {}", frames.len());
}

#[test]
fn glass_pull_icon_and_glass_stand_where_mac_puts_them() {
    for (w, h) in [(36., 36.), (40., 40.), (200., 40.)] {
        for scale in [1., 2.] {
            let source = format!(
                "ZStack(alignment: .topLeading) {{\n{}\n}}.frame(width: 400, height: 300)",
                button_source(w, h, 100., 120., "icon")
            );
            let mut screen = Screen::open(&source, 400., 300.);
            screen.surface.grid.backing = scale;
            screen.step_at(0.);
            let (start_x, start_y) = (106., 140.);
            let (center_x, center_y) = (100. + w / 2., 120. + h / 2.);
            screen.down(0., start_x, start_y);
            let mut next = 2.0;
            for pull in [0.0, 10., 30., 60., 120.] {
                for (dx, dy) in [(pull, 0.), (0., pull), (pull, pull), (-pull, 0.)] {
                    let note = format!("{w}x{h} @{scale}: {dx},{dy}");
                    if pull > 0. {
                        screen.drag(next, start_x + dx, start_y + dy);
                    }
                    screen.step_at(next);
                    next += 0.1;
                    let mac = Stretch::tracking(Point { x: w, y: h }, Point { x: dx, y: dy }, 4.);
                    let icon = screen.icons()["icon"];
                    near(mid_x(icon), center_x + mac.translation.x, 0.01, &note);
                    near(mid_y(icon), center_y + mac.translation.y, 0.01, &note);
                    near(icon.width, 20. * mac.scale.x, 0.01, &note);
                    near(icon.height, 20. * mac.scale.y, 0.01, &note);
                    let (_, glass_frame, radius, stretch) = screen.glass_panels()[0];
                    near(mid_x(glass_frame), center_x + mac.translation.x, 0.01, &note);
                    near(mid_y(glass_frame), center_y + mac.translation.y, 0.01, &note);
                    near(glass_frame.width, w * mac.scale.x, 0.01, &note);
                    near(glass_frame.height, h * mac.scale.y, 0.01, &note);
                    near(stretch[0] / stretch[1], mac.scale.x / mac.scale.y, 0.001, &note);
                    near(radius * stretch[1], (h / 2.) * mac.scale.y, 0.01, &note);
                }
            }
            screen.up(next, start_x, start_y);
            screen.step_at(next);
            screen.step_at(next + 8.);
            near(screen.icons()["icon"].width, 20., 0.001, "settled icon width");
        }
    }
}

#[test]
fn glass_pull_press_and_release_move_with_mac_springs() {
    let source = format!(
        "ZStack(alignment: .topLeading) {{\n{}\n}}.frame(width: 400, height: 300)",
        button_source(40., 40., 100., 120., "icon")
    );
    let mut screen = Screen::open(&source, 400., 300.);
    screen.down(0., 120., 140.);
    for t in [0.02, 0.05, 0.1, 0.15, 0.3] {
        screen.step_at(t);
        let expected = 20. * (1. + 0.1 * analytic_spring(1.36, 568., 39.7, t));
        near(screen.icons()["icon"].width, expected, 0.002, &format!("press {t}"));
    }
    screen.step_at(3.);
    screen.drag(3., 180., 140.);
    screen.step_at(3.);
    let mac = Stretch::tracking(Point { x: 40., y: 40. }, Point { x: 60., y: 0. }, 4.);
    near(screen.icons()["icon"].width, 20. * mac.scale.x, 0.001, "pulled width");
    screen.up(3., 180., 140.);
    for t in [0.02, 0.05, 0.1, 0.2, 0.4] {
        screen.step_at(3. + t);
        let left = 1. - analytic_spring(2., 460., 21.8, t);
        let icon = screen.icons()["icon"];
        near(
            icon.width,
            20. * (1. + (mac.scale.x - 1.) * left),
            0.002,
            &format!("release w {t}"),
        );
        near(
            mid_x(icon),
            120. + mac.translation.x * left,
            0.002,
            &format!("release x {t}"),
        );
    }
}

#[test]
fn glass_pull_only_pressed_block_of_group_stretches() {
    let blocks = [(20., 20.), (100., 20.), (180., 20.)];
    let body: String = blocks
        .iter()
        .enumerate()
        .map(|(i, &(x, y))| button_source(60., 40., x, y, &format!("icon{i}")))
        .collect::<Vec<_>>()
        .join("\n");
    let source = format!(
        "ZStack(alignment: .topLeading) {{\nZStack(alignment: .topLeading) {{\n{body}\n}}.frame(width: 400, height: 300).glassGroup(spacing: 5)\n}}.frame(width: 400, height: 300)"
    );
    for pressed in 0..blocks.len() {
        let mut screen = Screen::open(&source, 400., 300.);
        let resting = screen.icons();
        assert_eq!(screen.glass_panels().len(), 3);
        let bx = blocks[pressed].0;
        screen.down(0., bx + 30., 40.);
        screen.drag(0., bx + 50., 40.);
        screen.step_at(2.);
        let mac = Stretch::tracking(Point { x: 60., y: 40. }, Point { x: 20., y: 0. }, 4.);
        let panels = screen.glass_panels();
        near(mid_x(panels[pressed].1), bx + 30. + mac.translation.x, 0.01, "pressed glass x");
        for i in 0..blocks.len() {
            assert_eq!(
                screen.icons()[&format!("icon{i}")] == resting[&format!("icon{i}")],
                i != pressed,
                "block {i} pressed {pressed}"
            );
        }
    }
}

#[test]
fn glass_pull_flat_panel_follows_pointer_without_glass_lens() {
    let source = format!(
        "ZStack(alignment: .topLeading) {{\n{}\n}}.frame(width: 400, height: 300)",
        button_source(40., 40., 100., 120., "icon")
    );
    let mut screen = Screen::open(&source, 400., 300.);
    screen.surface.reduces_transparency = true;
    screen.step_at(0.);
    screen.down(0., 120., 140.);
    screen.drag(0., 150., 140.);
    screen.step_at(2.);
    let mac = Stretch::tracking(Point { x: 40., y: 40. }, Point { x: 30., y: 0. }, 4.);
    let icon = screen.icons()["icon"];
    near(icon.width, 20. * mac.scale.x, 0.001, "flat width");
    near(mid_x(icon), 120. + mac.translation.x, 0.001, "flat midX");
    assert!(!screen.page.snapshot().unwrap().display.drawing().unwrap().allows_lenses());
}

#[test]
fn glass_pull_reduced_motion_keeps_glass_still() {
    let source = format!(
        "ZStack(alignment: .topLeading) {{\n{}\n}}.frame(width: 400, height: 300)",
        button_source(40., 40., 100., 120., "icon")
    );
    for flat in [false, true] {
        let mut screen = Screen::open(&source, 400., 300.);
        screen.surface.reduces_transparency = flat;
        screen.step_at(0.);
        let resting = screen.icons();
        screen.surface.reduces_motion = true;
        screen.step_at(0.);
        screen.down(0., 120., 140.);
        screen.drag(0., 150., 140.);
        screen.step_at(2.);
        assert_eq!(screen.icons(), resting);
    }
}

#[test]
fn glass_pull_stops_when_reduced_motion_turns_on() {
    let source = format!(
        "ZStack(alignment: .topLeading) {{\n{}\n}}.frame(width: 400, height: 300)",
        button_source(40., 40., 100., 120., "icon")
    );
    for flat in [false, true] {
        for released in [false, true] {
            let mut screen = Screen::open(&source, 400., 300.);
            screen.surface.reduces_transparency = flat;
            screen.step_at(0.);
            let resting = screen.icons();
            screen.down(0., 120., 140.);
            screen.drag(0., 160., 140.);
            screen.step_at(1.);
            if released {
                screen.up(1., 160., 140.);
                screen.step_at(1.02);
            }
            assert_ne!(screen.icons(), resting, "flat {flat}, released {released}");
            screen.surface.reduces_motion = true;
            screen.step_at(1.03);
            assert_eq!(screen.icons(), resting, "flat {flat}, released {released}");
            if !released {
                screen.drag(1.04, 170., 140.);
                screen.step_at(1.05);
                assert_eq!(screen.icons(), resting, "flat {flat}, dragged");
            }
        }
    }
}

#[test]
fn glass_pull_ends_when_release_is_lost() {
    let source = format!(
        "ZStack(alignment: .topLeading) {{\n{}\n}}.frame(width: 400, height: 300)",
        button_source(40., 40., 100., 120., "icon")
    );
    let mut screen = Screen::open(&source, 400., 300.);
    let resting = screen.icons();
    screen.down(0., 120., 140.);
    screen.drag(0., 160., 140.);
    screen.step_at(1.);
    assert_ne!(screen.icons(), resting);
    screen.cancel(1.);
    screen.step_at(1.);
    screen.step_at(8.);
    assert_eq!(screen.icons(), resting);
}

#[test]
fn outside_glass_press_reaches_host_and_distinguishes_glass_toggle_drag_and_segments() {
    let mut screen = Screen::open(
        r#"
        ZStack(alignment: .topLeading) {
            Rect().frame(width: 40, height: 40).margin(leading: 10, top: 10).id("attach").onTap { }
            ZStack { Rect().frame(width: 20, height: 20).onTap { } }.frame(width: 60, height: 40).margin(leading: 100, top: 10).glass(interactive: true).id("pane")
        }.fillWidth().fillHeight()
        "#,
        240.,
        120.,
    );
    let attach = screen.page.named_instance("attach").unwrap();
    let pane = screen.page.named_instance("pane").unwrap();
    assert_eq!(
        screen.page.glass_press(Point { x: 20., y: 20. }).unwrap(),
        GlassPress::Outside(attach)
    );
    assert_eq!(
        screen.page.glass_press(Point { x: 130., y: 30. }).unwrap(),
        GlassPress::Glass(pane)
    );
    let lift = stretch_pose(40., 40., 0., 0.);
    let right = stretch_pose(40., 40., 12., 0.);
    let down = stretch_pose(40., 40., 0., 70.);
    assert!(lift[0] > 1.09 && right[2] > 0. && down[3] > 0. && right[0] > right[1] && down[1] > down[0]);

    let mut controls = Screen::open(
        r#"
        ZStack(alignment: .topLeading) {
            Toggle(value: false).onChange { emit("on", newValue) }.frame(width: 44, height: 24).margin(leading: 10, top: 10).id("toggle")
            Rect().frame(width: 40, height: 40).margin(leading: 100, top: 10).id("pulled").onTap { }.onDrag { emit("drag") }
            Segments(titles: ["One", "Two"], selected: 0).frame(width: 80, height: 30).margin(leading: 150, top: 70)
        }.fillWidth().fillHeight()
        "#,
        240.,
        120.,
    );
    let toggle = controls.page.named_instance("toggle").unwrap();
    let pulled = controls.page.named_instance("pulled").unwrap();
    assert_eq!(
        controls.page.glass_press(Point { x: 20., y: 20. }).unwrap(),
        GlassPress::Outside(toggle)
    );
    assert_eq!(
        controls.page.glass_press(Point { x: 120., y: 30. }).unwrap(),
        GlassPress::Outside(pulled)
    );
    assert!(
        controls
            .page
            .pointer_route(Point { x: 120., y: 30. }, true)
            .unwrap()
            == PointerRoute::Drag
    );
    assert_eq!(
        controls.page.glass_press(Point { x: 170., y: 85. }).unwrap(),
        GlassPress::Nobody
    );
}

#[test]
fn outside_glass_press_forwarded_icon_and_separate_glass_swell_and_settle() {
    let mut composer = Screen::open(
        r#"
        ZStack(alignment: .topLeading) {
            ZStack(alignment: .topLeading) {
                Rect().frame(width: 40, height: 40).margin(leading: 10, top: 10).glass(interactive: true).id("slot")
                Image("clip").frame(width: 20, height: 20).margin(leading: 20, top: 20).id("icon")
            }
        }.fillWidth().fillHeight()
        "#,
        240.,
        120.,
    );
    composer.step_at(0.1);
    let resting = composer.icons()["clip"];
    assert_eq!(resting.width, 20.);
    let mac = stretch_pose(40., 40., 30., 0.);
    assert_eq!(composer.forward_by_id(&[("slot", mac), ("icon", mac)]), 2);
    composer.step_at(0.2);
    let icon = composer.icons()["clip"];
    near(icon.width, 20. * mac[0], 0.001, "forwarded icon width");
    near(icon.height, 20. * mac[1], 0.001, "forwarded icon height");
    near(mid_x(icon), mid_x(resting) + mac[2], 0.001, "forwarded icon midX");
    composer.clear_forwarded();
    composer.step_at(6.);
    assert_eq!(composer.icons()["clip"], resting);
    assert_eq!(composer.forward_by_id(&[("missing", mac)]), 0);

    let mut target = Screen::open(
        r#"
        ZStack(alignment: .topLeading) {
            Rect().frame(width: 64, height: 44).margin(leading: 120, top: 10).glass(interactive: true).id("slot")
        }.fillWidth().fillHeight()
        "#,
        240.,
        120.,
    );
    near(target.glass_frame_for_id("slot").unwrap().width, 64., 0.001, "slot rest");
    let lift = stretch_pose(40., 40., 0., 0.);
    assert_eq!(target.forward_by_id(&[("slot", lift)]), 1);
    target.step_at(2.);
    near(target.glass_frame_for_id("slot").unwrap().width, 64. * 1.1, 0.01, "slot swell");
    target.clear_forwarded();
    target.step_at(5.);
    near(target.glass_frame_for_id("slot").unwrap().width, 64., 0.001, "slot settled");
}

#[test]
fn forwarded_glass_press_grouped_standalone_and_transformed() {
    for (grouped, transformed) in [(true, false), (false, false), (true, true)] {
        let anchor = if transformed { ".anchor(x: 0.25, y: 1)" } else { "" };
        let parent = if transformed { ".scale(1.25).offset(x: 7, y: -4)" } else { "" };
        let group = if grouped { ".glassGroup(spacing: 4)" } else { "" };
        let source = format!(
            r#"
            state generation = 0
            ZStack {{
                HStack(spacing: 48) {{
                    if generation == 0 {{
                        ZStack {{ Image("targetFace").frame(width: 32, height: 20) }}
                            .frame(width: 64, height: 44).glass(interactive: true){anchor}.id("target")
                    }} else if generation == 2 {{
                        ZStack {{ Image("targetFace").frame(width: 32, height: 20).id("newFace") }}
                            .frame(width: 64, height: 44).glass(interactive: true){anchor}.id("target")
                    }} else {{
                        Spacer().frame(width: 64, height: 44)
                    }}
                    ZStack {{ Image("otherFace").frame(width: 32, height: 20) }}
                        .frame(width: 64, height: 44).glass(interactive: true).id("other")
                }}{group}{parent}
            }}.fillWidth().fillHeight()
            "#
        );
        let mut screen = Screen::open(&source, 240., 120.);
        let check = |screen: &mut Screen, id: &str, label: &str| -> Frame {
            let face = screen.icons()[&format!("{id}Face")];
            let glass = screen.glass_frame_for_id(id).unwrap();
            near(mid_x(glass), mid_x(face), 0.001, label);
            near(mid_y(glass), mid_y(face), 0.001, label);
            near(glass.width, face.width * 64. / 32., 0.001, label);
            near(glass.height, face.height * 44. / 20., 0.001, label);
            face
        };
        let resting = check(&mut screen, "target", "rest target");
        let other = check(&mut screen, "other", "rest other");
        let (exp_w, exp_h) = if transformed { (40., 25.) } else { (32., 20.) };
        near(resting.width, exp_w, 0.001, "resting w");
        near(resting.height, exp_h, 0.001, "resting h");
        assert!(other.x > resting.x + resting.width);

        let target_instance = screen.page.named_instance("target").unwrap();
        let target_box = {
            let snap = screen.page.snapshot().unwrap();
            let el = snap.layout.element(target_instance as usize).unwrap();
            snap.layout.layout.tree.n(el).frame
        };
        let lift = stretch_pose(target_box.width, target_box.height, 0., 0.);
        assert_eq!(screen.forward_by_id(&[("missing", lift)]), 0);
        assert_eq!(check(&mut screen, "target", "missing no-op"), resting);

        assert_eq!(screen.forward_by_id(&[("target", lift)]), 1);
        screen.step_at(0.2);
        let lifted = check(&mut screen, "target", "lifted");
        assert!(lifted.width > resting.width);
        assert!(lifted.height > resting.height);
        assert_eq!(check(&mut screen, "other", "other during lift"), other);

        let drag = stretch_pose(target_box.width, target_box.height, 72., 0.);
        assert_eq!(screen.forward_by_id(&[("target", drag)]), 1);
        screen.step_at(1.1);
        let dragged = check(&mut screen, "target", "dragged");
        let layout_box = screen.page.resting_frame_in(target_instance, None).unwrap();
        near(mid_x(layout_box), mid_x(resting), 0.001, "layout rect stays at rest");
        assert!(mid_x(dragged) > mid_x(lifted));
        assert_eq!(check(&mut screen, "other", "other during drag"), other);

        screen.clear_forwarded();
        screen.step_at(2.7);
        assert_eq!(check(&mut screen, "target", "released"), resting);
        assert_eq!(check(&mut screen, "other", "other after release"), other);

        assert_eq!(screen.forward_by_id(&[("target", drag)]), 1);
        screen.step_at(3.0);
        assert!(mid_x(check(&mut screen, "target", "before hide")) > mid_x(resting));
        screen.set_int(0, 1, 3.0);
        assert!(!screen.icons().contains_key("targetFace"));
        assert!(screen.glass_frame_for_id("target").is_none());
        assert_eq!(screen.forward_by_id(&[("target", [1., 1., 0., 0.])]), 0);
        screen.set_int(0, 2, 3.0);
        assert_eq!(check(&mut screen, "target", "reappeared"), resting);
        assert_ne!(screen.page.named_instance("target").unwrap(), target_instance);

        let replacement = Screen::open(&source.replace("newFace", "replacementFace"), 240., 120.);
        assert!(replacement.glass_frame_for_id("target").is_some());
    }
}
