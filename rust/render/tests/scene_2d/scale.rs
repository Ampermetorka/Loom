use super::*;
use loom_runtime::{
    controls::Point,
    display::{Affine, Effect, Step},
};

fn drawn(page: &Page<'_>, name: &str) -> Affine {
    let shown = page.snapshot().unwrap();
    let instance = page.named_instance(name).unwrap() as usize;
    let element = shown.layout.element(instance).unwrap();
    let commands = &shown.display.drawing().unwrap().commands;
    let own = |step| match step {
        Step::Group {
            effect: Effect::Transform(pose),
            ..
        } => Some(pose),
        _ => None,
    };
    let mut poses = commands.iter().filter(|command| command.element == element);
    poses.find_map(|command| own(command.step)).unwrap()
}

#[test]
fn a_body_changes_its_size_over_its_own_animation() {
    for speed in [50., 0.] {
        let bytes = compile(
            r##"
import p2d
state big = false
on launch(speed) { p2d.velocity("box", speed, 0) }
Physics(gravity: [0, 0]) {
    Rect().frame(width: 40, height: 40).fill("#ff0000").offset(x: 100, y: 100).rotation(30).body(.dynamic).scale(big ? 2 : 1).animation(1).id("box")
}.frame(width: 400, height: 400)
"##,
        );
        let mut s = surface(400., 400.);
        let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
        let launch = Event::Handler("launch", &[Input::Double(speed)]);
        page.step(&[launch], &[], s, &mut Host).unwrap();
        play(&mut page, &mut s, 30);
        let size = |pose: Affine| pose.a.hypot(pose.b);
        let turn = |pose: Affine| pose.b.atan2(pose.a).to_degrees();
        let before = drawn(&page, "box");
        assert!((size(before) - 1.).abs() <= 1e-3, "{before:?}");
        let big = Event::Set(loom_runtime::model::SlotId(0), Input::Bool(true));
        assert!(page.step(&[big], &[], s, &mut Host).unwrap().moves_on);
        s.now += 0.5;
        assert!(page.step(&[], &[], s, &mut Host).unwrap().moves_on);
        let mid = drawn(&page, "box");
        assert!(size(mid) > 1.2 && size(mid) < 1.9, "{mid:?}");
        assert!((turn(mid) - turn(before)).abs() <= 3., "{mid:?} {before:?}");
        s.now += 1.5;
        page.step(&[], &[], s, &mut Host).unwrap();
        let end = drawn(&page, "box");
        assert!((size(end) - 2.).abs() <= 1e-3, "{end:?}");
        let body = page.named_instance("box").unwrap();
        let x = 20. * (end.a + end.c) + end.tx + 35.;
        let y = 20. * (end.b + end.d) + end.ty;
        let hits = page.hits_at(Point { x, y }).unwrap();
        assert!(hits.iter().any(|hit| hit.instance == body), "{x} {y}");
    }
}
