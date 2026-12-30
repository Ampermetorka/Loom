#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust as CompileTrust, libraries::Libraries};
use loom_motion::{Content, Glyph, RadialProgress, RadialState, RingKey, Spin};
use loom_runtime::{
    access::AccessHost,
    display::Endless,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::{SlotId, Trust},
    page::{Page, Surface},
    session::{Event, Input},
};

const FRAME: f64 = Endless::EVERY;

struct Host;

impl AccessHost for Host {}
impl TextHost for Host {
    fn text(&mut self, item: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer {
            size: Size {
                width: item.text.chars().count() as f64 * 8.,
                height: 16.,
            },
            reusable: true,
        }
    }

    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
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

fn surface(width: f64, height: f64, now: f64, reduces_motion: bool) -> Surface {
    let mut surface = Surface {
        viewport: Size { width, height },
        now,
        reduces_motion,
        renders_frames: true,
        ..Surface::default()
    };
    surface.grid.backing = 1.;
    surface
}

fn open_radial(
    kind: &str,
    progress: &str,
    arguments: &str,
    reduces_motion: bool,
) -> (Page<'static>, Surface) {
    let source = format!(
        r#"
state kind = "{kind}"
state progress = {progress}
on show(value, amount) {{ kind = value; progress = amount }}
VStack {{ RadialProgress(kind, progress: progress{arguments}).opacity(env.reduceMotion ? 1 : 0.9).id("ring") }}
"#
    );
    let s = surface(60., 60., 0., reduces_motion);
    let mut page = Page::open_owned(&compiled(&source), Trust::App, &[], &[], s, &mut Host).unwrap();
    page.set_scene_only(true);
    page.step(&[], &[], s, &mut Host).unwrap();
    (page, s)
}

fn show_radial(page: &mut Page<'static>, s: &mut Surface, kind: &str, progress: Input<'_>, at: f64) {
    s.now = at;
    let args = [Input::Text(kind), progress];
    page.step(&[Event::Handler("show", &args)], &[], *s, &mut Host).unwrap();
}

fn step_at(page: &mut Page<'static>, s: &mut Surface, at: f64) {
    s.now = at;
    page.step(&[], &[], *s, &mut Host).unwrap();
}

fn wakes(page: &Page<'static>) -> (Option<f64>, Option<f64>) {
    let snap = page.snapshot().unwrap();
    let scene = snap.display.drawing().unwrap();
    (scene.wake, scene.next_wake())
}

fn radial_model(kind: &str, progress: f64) -> RadialProgress {
    let mut model = RadialProgress::default();
    model.diameter = 40.;
    model.line_width = 2.;
    model.twist = true;
    model.clockwise = true;
    model.scale = 1.;
    model.set(
        RadialState {
            glyph: Glyph::named(kind, None),
            progress,
            force: false,
        },
        false,
        0.,
        false,
    );
    model
}

#[test]
fn radial_arrow_flows_into_the_ring() {
    let (mut page, mut s) = open_radial("remote", "0.2", "", false);
    assert_eq!(wakes(&page).0, None);
    show_radial(&mut page, &mut s, "fetching", Input::Double(0.5), 1.);
    assert!(wakes(&page).0.is_some());

    let mut model = radial_model("remote", 0.2);
    model.set(
        RadialState {
            glyph: Glyph::named("fetching", None),
            progress: 0.5,
            force: false,
        },
        true,
        1.,
        false,
    );
    let flowing = model.frame(1.2);
    let flow = flowing.body.flow.unwrap();
    assert!((flow - 0.5).abs() <= 0.4, "flow={flow}");
    assert_eq!(flowing.ring().alpha, 0.);
    let done = model.frame(3.);
    assert_eq!(done.body.flow, None);
    assert_eq!(done.ring(), RingKey { alpha: 1., progress: 0.5 });
}

#[test]
fn radial_glyph_fades_into_the_next_one_and_rests() {
    let (mut page, mut s) = open_radial("play", "0.2", "", false);
    show_radial(&mut page, &mut s, "success", Input::Double(0.), 1.);

    let mut model = radial_model("play", 0.2);
    model.set(
        RadialState {
            glyph: Glyph::named("success", None),
            progress: 0.,
            force: false,
        },
        true,
        1.,
        false,
    );
    let middle = model.frame(1.1);
    assert_eq!(middle.body.old, Some(Content::Glyph(Glyph::Play)));
    assert!((middle.body.alpha + middle.body.old_alpha - 1.).abs() <= 0.001);

    step_at(&mut page, &mut s, 1.1);
    assert!(wakes(&page).0.is_some());
    step_at(&mut page, &mut s, 2.);
    assert_eq!(wakes(&page).0, None);
    assert_eq!(model.frame(2.).body.old, None);
}

#[test]
fn radial_progress_change_glides_and_ring_keeps_turning() {
    let (mut page, mut s) = open_radial("fetching", "0.2", "", false);
    show_radial(&mut page, &mut s, "fetching", Input::Double(0.8), 1.);

    let mut model = radial_model("fetching", 0.2);
    model.set(
        RadialState {
            glyph: Glyph::named("fetching", None),
            progress: 0.8,
            force: false,
        },
        true,
        1.,
        false,
    );
    let middle = model.frame(1.1).ring().progress;
    assert!(middle > 0.2 && middle < 0.8, "middle={middle}");
    assert!(wakes(&page).1.is_some());

    step_at(&mut page, &mut s, 5.25);
    assert_eq!(wakes(&page).1, Some(FRAME));
    let (mut native, mut ns) = open_radial("fetching", "0.2", "", false);
    ns.renders_frames = false;
    native.set_native_loops();
    show_radial(&mut native, &mut ns, "fetching", Input::Double(0.8), 1.);
    step_at(&mut native, &mut ns, 5.25);
    assert_eq!(wakes(&native).0, None);
    let snap = native.snapshot().unwrap();
    let scene = snap.display.drawing().unwrap();
    assert!((0..scene.commands.len()).any(|i| scene.loop_at(i).is_some()));
    let spin = Spin::new(&model.frames(1.)).unwrap();
    assert_ne!(spin.angle(5.25), spin.angle(5.5));
}

#[test]
fn radial_still_ring_rests_after_its_change() {
    let (mut page, mut s) = open_radial("fetching", "0.2", ", twist: false", false);
    show_radial(&mut page, &mut s, "fetching", Input::Double(0.8), 1.);
    assert!(wakes(&page).1.is_some());
    for step in 1..=20 {
        step_at(&mut page, &mut s, 1. + f64::from(step) / 40.);
    }
    assert_eq!(wakes(&page), (None, None));
}

#[test]
fn radial_without_animation_state_changes_at_once() {
    let (mut page, mut s) = open_radial("play", "0.2", ", animated: false, twist: false", false);
    show_radial(&mut page, &mut s, "success", Input::Double(0.), 1.);
    assert_eq!(wakes(&page).0, None);

    let mut model = radial_model("play", 0.2);
    model.twist = false;
    model.set(
        RadialState {
            glyph: Glyph::named("success", None),
            progress: 0.,
            force: false,
        },
        false,
        1.,
        false,
    );
    assert_eq!(model.frame(1.).body.old, None);
}

#[test]
fn radial_reduced_motion_fades_without_scaling() {
    let (mut page, mut s) = open_radial("play", "0.2", "", true);
    show_radial(&mut page, &mut s, "success", Input::Double(0.), 1.);
    step_at(&mut page, &mut s, 1.1);

    let mut model = radial_model("play", 0.2);
    model.set(
        RadialState {
            glyph: Glyph::named("success", None),
            progress: 0.,
            force: false,
        },
        true,
        1.,
        true,
    );
    let middle = model.frame(1.1);
    assert_eq!(middle.body.old, Some(Content::Glyph(Glyph::Play)));
    assert_eq!([middle.body.scale, middle.body.old_scale], [1., 1.]);
}

#[test]
fn radial_progress_update_can_finish_ring_fade() {
    let fade = |finishes: bool| -> f64 {
        let (mut page, mut s) = open_radial("play", "0.2", "", false);
        let first = [
            ("value", Input::Double(0.2)),
            ("finishFadeOnUpdate", Input::Bool(finishes)),
        ];
        let second = [
            ("value", Input::Double(0.4)),
            ("finishFadeOnUpdate", Input::Bool(finishes)),
        ];
        show_radial(&mut page, &mut s, "impossible", Input::Record(&first), 1.);
        show_radial(&mut page, &mut s, "impossible", Input::Record(&second), 1.05);

        let mut model = radial_model("play", 0.2);
        model.finishes_ring_fade = finishes;
        model.set(
            RadialState {
                glyph: Glyph::named("impossible", None),
                progress: 0.2,
                force: false,
            },
            true,
            1.,
            false,
        );
        model.set(
            RadialState {
                glyph: Glyph::named("impossible", None),
                progress: 0.4,
                force: false,
            },
            true,
            1.05,
            false,
        );
        model.frame(1.05).ring().alpha
    };
    assert_eq!(fade(true), 1.);
    assert!(fade(false) < 1.);
}

#[test]
fn radial_new_update_id_applies_same_state_again() {
    use loom_runtime::display::Step;

    let arc_alpha = |page: &Page<'static>| -> f64 {
        let snap = page.snapshot().unwrap();
        let scene = snap.display.drawing().unwrap();
        scene
            .commands
            .iter()
            .rev()
            .find_map(|cmd| match cmd.step {
                Step::Path { stroke: Some(stroke), .. } => Some(stroke.color[3]),
                _ => None,
            })
            .unwrap()
    };
    let (mut page, mut s) = open_radial("play", "0.2", "", false);
    let amount = |id: i64| {
        [
            ("value", Input::Double(0.4)),
            ("finishFadeOnUpdate", Input::Bool(true)),
            ("updateID", Input::Int(id)),
        ]
    };
    let same = amount(1);
    show_radial(&mut page, &mut s, "impossible", Input::Record(&same), 1.);
    show_radial(&mut page, &mut s, "impossible", Input::Record(&same), 1.05);
    assert!(arc_alpha(&page) < 1.);
    let next = amount(2);
    show_radial(&mut page, &mut s, "impossible", Input::Record(&next), 1.06);
    assert_eq!(arc_alpha(&page), 1.);
}

#[test]
fn infinite_ring_asks_for_frames_only_while_it_moves_in_sight() {
    let make_ring = |progress: &str, args: &str| {
        format!(r##"InfiniteProgress({progress}{args}).color("#ff0000").frame(width: 100, height: 100)"##)
    };
    let open = |ring_src: &str, still: bool| {
        let src = format!(
            "state progress = nil\nZStack(alignment: .topLeading) {{ {ring_src} }}.frame(width: 100, height: 100)"
        );
        let s = surface(100., 100., 0., still);
        let mut page = Page::open_owned(&compiled(&src), Trust::App, &[], &[], s, &mut Host).unwrap();
        page.set_scene_only(true);
        (page, s)
    };
    let check_wakes = |ring_src: &str, times: &[f64], still: bool| -> Vec<Option<f64>> {
        let (mut page, mut s) = open(ring_src, still);
        times
            .iter()
            .map(|&t| {
                step_at(&mut page, &mut s, t);
                wakes(&page).1
            })
            .collect()
    };

    let (mut turning, mut ts) = open(&make_ring("nil", ", lineWidth: 8"), false);
    step_at(&mut turning, &mut ts, 0.6);
    let t0 = wakes(&turning);
    step_at(&mut turning, &mut ts, 60.6);
    let t60 = wakes(&turning);
    assert_eq!([t0.0, t60.0], [None, None]);
    assert_eq!([t0.1, t60.1], [Some(FRAME), Some(FRAME)]);

    let (mut gliding, mut gs) = open(&make_ring("0.4", ", lineWidth: 8"), false);
    step_at(&mut gliding, &mut gs, 0.);
    let g0 = wakes(&gliding).0;
    step_at(&mut gliding, &mut gs, 60.);
    let g60 = wakes(&gliding).0;
    assert_eq!([g0, g60], [Some(0.), Some(FRAME)]);

    assert_eq!(
        check_wakes(&make_ring("nil", ", lineWidth: 8"), &[0., 1.25, 60.], false),
        vec![Some(FRAME), Some(FRAME), Some(FRAME)]
    );
    assert_eq!(
        check_wakes(&make_ring("nil", ", lineWidth: 8"), &[0., 1.25, 60.], true),
        vec![Some(FRAME), Some(FRAME), Some(FRAME)]
    );
    assert_eq!(
        check_wakes(&make_ring("0.4", ", lineWidth: 8"), &[0., 60.], false),
        vec![Some(0.), Some(FRAME)]
    );
    assert_eq!(
        check_wakes(&make_ring("1", ", lineWidth: 8"), &[0., 0.6, 0.7], false),
        vec![Some(0.), Some(0.), None]
    );
    assert_eq!(
        check_wakes(&make_ring("nil", ", inset: 100"), &[0., 1.], false),
        vec![None, None]
    );
    assert_eq!(
        check_wakes(&make_ring("0", ", lineWidth: 8"), &[0., 1.], false),
        vec![None, None]
    );
    assert_eq!(
        check_wakes(&format!("{}.offset(y: 90)", make_ring("nil", ", lineWidth: 8")), &[0., 1.], false),
        vec![Some(FRAME), Some(FRAME)]
    );
    assert_eq!(
        check_wakes(&format!("{}.offset(y: 110)", make_ring("nil", ", lineWidth: 8")), &[0., 1.], false),
        vec![None, None]
    );
    assert_eq!(
        check_wakes(&format!("{}.hidden(true)", make_ring("nil", ", lineWidth: 8")), &[0., 1.], false),
        vec![None, None]
    );
    assert_eq!(
        check_wakes(&format!("{}.speed(0)", make_ring("nil", ", lineWidth: 8")), &[0., 1.], false),
        vec![None, None]
    );
}

#[test]
fn radial_progress_slot_updates_without_panic() {
    let (mut page, mut s) = open_radial("play", "0.2", "", false);
    let slot = {
        let snap = page.snapshot().unwrap();
        let mut slots = snap.session.document().slots.iter();
        SlotId(
            slots
                .position(|sl| snap.session.values().string(sl.name).unwrap() == "kind")
                .unwrap() as u32,
        )
    };
    s.now = 0.5;
    page.step(&[Event::Set(slot, Input::Text("fetching"))], &[], s, &mut Host).unwrap();
    assert!(wakes(&page).0.is_some());
}
