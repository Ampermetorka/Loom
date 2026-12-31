use super::{queries::query, stage::{Reply, Stage}};
use loom_runtime::{
    display::{Effect, Step},
    model::Frame,
    session::Input::{self, Double, Int, List, Text},
};

const SIZE: [f64; 2] = [320., 240.];
const WORLD: &str = r#"Physics(gravity: [0, 1200]) {
    Rect().frame(width: 40, height: 40).offset(x: 10, y: 10).opacity(0)
}.frame(width: 320, height: 240).id("world")"#;

fn drawn(source: &str) -> Stage {
    let mut stage = Stage::open(source);
    stage.size = SIZE;
    stage.draw(0., &[]);
    stage
}

fn act(stage: &mut Stage, name: &str, arguments: &[Input<'_>]) {
    let event = [Int(1), Text(name), List(arguments)];
    stage.ask(&[Text("send"), Double(stage.time), List(&event)]);
    stage.draw(stage.time, &[]);
}

fn run(stage: &mut Stage, seconds: f64) {
    for _ in 0..(seconds * 60.).round() as u32 {
        stage.draw(stage.time + 1. / 60., &[]);
    }
}

fn picture(stage: &Stage) -> String {
    stage.page(|live| format!("{:?}", live.page.snapshot().unwrap().display.drawing().unwrap().commands))
}

fn particles(stage: &Stage) -> (usize, Vec<usize>) {
    let answer = query(stage.id, &[Text("confetti"), Text("world")]).unwrap();
    let mut reply = Reply(&answer);
    (reply.count(), (0..reply.count()).map(|_| reply.count()).collect())
}

fn physics(stage: &Stage) -> (usize, u64) {
    let answer = query(stage.id, &[Text("physicsStats")]).unwrap();
    let mut reply = Reply(&answer);
    let worlds = reply.count();
    reply.count();
    (worlds, reply.number().to_bits())
}

fn letters(stage: &Stage) -> [usize; 2] {
    let answer = query(stage.id, &[Text("letterStats")]).unwrap();
    let mut reply = Reply(&answer);
    [reply.count(), reply.count()]
}

fn idle(stage: &Stage) {
    assert_eq!((stage.wake(), stage.due()), (None, None));
}

#[test]
fn burst_and_confetti_render_fade_stop_frames_and_settle_once() {
    let source = format!(r##"
import p2d
state rests = 0
on settle() {{ rests += 1 }}
on colors() {{ p2d.burst(160, 120, 40, 700, ["#ff0000", "#00ff00"]) }}
on shower() {{ p2d.confetti(20) }}
on bad(x) {{ p2d.burst(x, 100, 10) }}
on fire() {{ p2d.burst(160, 120, 40, 700) }}
{WORLD}
"##);
    let mut stage = drawn(&source);
    act(&mut stage, "colors", &[]);
    let (total, colors) = particles(&stage);
    assert_eq!((total, colors.len()), (40, 40));
    assert!(colors.iter().all(|&color| color == 0xff0000 || color == 0x00ff00), "{colors:?}");
    act(&mut stage, "shower", &[]);
    assert_eq!(particles(&stage).0, 60);
    act(&mut stage, "bad", &[Double(f64::NAN)]);
    assert_eq!(particles(&stage).0, 60);
    run(&mut stage, 5.);
    assert_eq!(particles(&stage), (0, Vec::new()));
    assert_eq!(stage.value("rests"), "1");
    idle(&stage);
    let steps = physics(&stage).1;
    run(&mut stage, 0.5);
    assert_eq!(physics(&stage).1, steps);
    assert_eq!(stage.value("rests"), "1");

    let mut stage = drawn(&source);
    let empty = picture(&stage);
    act(&mut stage, "fire", &[]);
    assert_ne!(picture(&stage), empty);
    run(&mut stage, 5.);
    assert_eq!(picture(&stage), empty);
}

fn fills(stage: &Stage) -> Vec<([f32; 3], Option<Frame>)> {
    stage.page(|live| {
        let scene = live.page.snapshot().unwrap().display.drawing().unwrap();
        let (mut fills, mut effects) = (Vec::new(), Vec::new());
        for (index, command) in scene.commands.iter().enumerate() {
            effects.retain(|(end, _)| index < *end);
            match command.step {
                Step::Group { effect, end } => effects.push((end as usize, effect)),
                Step::Fill { shell, color } => {
                    let mut shown = Some(shell.frame);
                    for &(_, effect) in effects.iter().rev() {
                        shown = shown.and_then(|frame| match effect {
                            Effect::Transform(transform) => Some(transform.bounds(frame)),
                            Effect::Clip(clip) | Effect::Viewport(clip) => overlap(frame, clip.frame),
                            _ => Some(frame),
                        });
                    }
                    fills.push(([color[0] as f32, color[1] as f32, color[2] as f32], shown));
                }
                _ => {}
            }
        }
        fills
    })
}

fn overlap(a: Frame, b: Frame) -> Option<Frame> {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    let (width, height) = ((a.x + a.width).min(b.x + b.width) - x, (a.y + a.height).min(b.y + b.height) - y);
    (width > 0. && height > 0.).then_some(Frame { x, y, width, height })
}

#[test]
fn pieces_stay_inside_their_container() {
    let source = r##"
import p2d
on fire() { p2d.burst(50, 30, 200, 500) }
ZStack {
    Rect().fill("#ffffff").frame(width: 320, height: 240)
    Physics(gravity: [0, 1200], bounds: false) {
        Rect().frame(width: 20, height: 20).opacity(0)
    }.frame(width: 100, height: 60).offset(x: 20, y: -30)
    Rect().fill("#000000").frame(width: 100, height: 60).offset(x: 20, y: -30)
}.frame(width: 320, height: 240)
"##;
    let mut stage = drawn(source);
    act(&mut stage, "fire", &[]);
    run(&mut stage, 0.4);
    let fills = fills(&stage);
    let cover = fills.iter().position(|(color, _)| *color == [0.; 3]).unwrap();
    let area = fills[cover].1.unwrap();
    let pieces: Vec<_> = fills.iter().enumerate().filter(|(_, (color, _))| *color != [0.; 3] && *color != [1.; 3]).collect();
    assert!(pieces.iter().any(|(_, (_, shown))| shown.is_some()), "no piece is seen");
    for (at, (_, shown)) in pieces {
        assert!(at < cover, "a piece is drawn over the view that covers the container");
        if let Some(frame) = *shown {
            let inside = frame.x >= area.x - 0.01 && frame.y >= area.y - 0.01 && frame.x + frame.width <= area.x + area.width + 0.01 && frame.y + frame.height <= area.y + area.height + 0.01;
            assert!(inside, "{frame:?} leaves {area:?}");
        }
    }
}

#[test]
fn particle_limit_follows_trust_level() {
    let source = r#"
import p2d
on fire() { p2d.burst(100, 100, 1000, 500) }
Physics(gravity: [0, 1200]) {
    Rect().frame(width: 20, height: 20).opacity(0)
}.frame(width: 320, height: 240).id("world")
"#;
    for (trust, access, count) in [(loom_compiler::Trust::Untrusted, 0, 300), (loom_compiler::Trust::App, 2, 1000)] {
        let options = loom_compiler::Options {
            trust, prelude: None, libraries: &loom_compiler::libraries::Libraries::standard(),
            resolver: None, source_id: None, lints: false, pixels: false,
        };
        let document = loom_compiler::compile(source, &options).unwrap().document;
        let mut stage = Stage::open_document(source, document, access);
        stage.size = SIZE;
        stage.draw(0., &[]);
        act(&mut stage, "fire", &[]);
        assert_eq!(particles(&stage).0, count, "{trust:?}");
    }
}

#[test]
fn letters_actions_render_return_and_settle_once() {
    let source = r#"
import p2d
state rests = 0
on settle() { rests += 1 }
on jump() { p2d.jump("msg") }
on throwAgain() { p2d.push("msg", 20, -40); p2d.velocity("msg", 0, -120); p2d.spin("msg", 90); p2d.toss("msg") }
Physics(gravity: [0, 1500]) {
    Text("Hover me").font(24).padding(20).offset(x: 40, y: 120).letters().id("msg")
}.frame(width: 320, height: 240).id("world")
"#;
    let mut stage = drawn(source);
    assert_eq!(letters(&stage), [0, 0]);
    assert_eq!(stage.wake(), None);
    let plain = picture(&stage);
    assert!(plain.contains("Content(Text"), "{plain}");
    act(&mut stage, "jump", &[]);
    assert_eq!(letters(&stage), [1, 7]);
    run(&mut stage, 0.15);
    assert_eq!(letters(&stage), [1, 7]);
    assert_ne!(picture(&stage), plain);
    act(&mut stage, "throwAgain", &[]);
    assert_eq!(letters(&stage), [1, 7]);
    run(&mut stage, 7.);
    assert_eq!(letters(&stage), [0, 0]);
    assert_eq!(stage.value("rests"), "1");
    idle(&stage);
    assert_eq!(picture(&stage), plain);
    run(&mut stage, 0.5);
    assert_eq!(stage.value("rests"), "1");
}

#[test]
fn document_without_physics_has_no_world_or_frames() {
    let stage = drawn(r#"Text("plain").padding(12)"#);
    assert_eq!(physics(&stage).0, 0);
    idle(&stage);
}
