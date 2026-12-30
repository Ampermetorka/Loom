use super::{stage::*, *};
use loom_runtime::display::physics_plans::{Budget, RunPause};

fn bounded(source: &str) -> Stage {
    Stage::open(source, Trust::User, [400., 600.], Some(budget()), Words)
}

const FALLING: &str = r#"
import p2d
state shown = true
on go() { }
if shown {
    Physics(gravity: [0, 300], hz: 240, substeps: 8, maxBodies: 4000) {
        Rect().frame(width: 20, height: 20).offset(x: 100, y: 0).body(.dynamic).id("a")
    }.frame(width: 400, height: 6000).id("rain")
}
"#;

fn seconds(page: &mut Stage, seconds: f64) {
    page.run((seconds * 30.).round() as usize, 30.);
}

fn frozen(page: &Stage) -> bool {
    !matches!(page.budget_run().pause, RunPause::None | RunPause::Focus)
}

fn push(page: &mut Stage) {
    page.act("p2d.push", &[Input::Text("a"), Input::Int(0), Input::Int(-900)]);
}

#[test]
fn a_bounded_world_caps_bodies_frames_and_steps() {
    let page = bounded(
        r#"
state n = range(400)
Physics(hz: 240, substeps: 8) { for i in n key i { Rect().frame(width: 4, height: 4).offset(x: (i % 80) * 5, y: (i / 80) * 5).body(.dynamic) } }.frame(width: 400, height: 600)
"#,
    );
    let used = page.usage();
    assert_eq!(used.bodies, 300);
    close(used.fps, 60., 1e-9);
    assert!(used.hz <= 120 && used.substeps <= 4 && used.max_steps <= 4);
}

#[test]
fn a_run_freezes_by_itself_at_the_cap() {
    let mut page = bounded(FALLING);
    assert!(page.usage().running, "the first run of a surface is free");
    assert_eq!(page.budget_run().runs, 1);
    seconds(&mut page, 1.);
    assert!(page.usage().running && !frozen(&page));
    seconds(&mut page, 1.2);
    assert!(frozen(&page), "the world stops stepping after two seconds");
    assert!(!page.usage().running);
    assert!(page.budget_run().seconds <= 2.04);
    assert!(page.usage().steps <= 240);
    let ball = page.ask("p2d.body", &[Input::Text("a")]);
    assert!(matches!(ball, Is::Record(_)));
    push(&mut page);
    assert!(!page.usage().running, "a page can't restart the clock on its own");
    seconds(&mut page, 0.5);
    assert_eq!(page.ask("p2d.body", &[Input::Text("a")]), ball, "a frozen world doesn't step");
    assert!(page.budget_run().refused > 0);
}

#[test]
fn every_new_run_needs_a_click_or_a_key() {
    let mut page = bounded(FALLING);
    seconds(&mut page, 2.2);
    assert!(frozen(&page));
    page.set("shown", Input::Bool(false));
    page.set("shown", Input::Bool(true));
    assert!(!page.usage().running, "a scene shown again by a timer doesn't start a run");
    page.click("go");
    push(&mut page);
    assert!(page.usage().running, "a click or key starts the next run");
    assert_eq!(page.budget_run().runs, 2);
    page.handle("go", &[]);
    seconds(&mut page, 2.2);
    assert!(frozen(&page), "a handler without a click doesn't extend the run");
    assert_eq!(page.budget_run().runs, 2);
}

#[test]
fn a_click_during_a_run_replaces_it() {
    let mut page = bounded(FALLING);
    seconds(&mut page, 1.5);
    page.click("go");
    seconds(&mut page, 1.5);
    assert!(page.usage().running, "the new run has its own two seconds");
    assert!(!frozen(&page));
    assert_eq!(page.budget_run().runs, 2);
    seconds(&mut page, 0.7);
    assert!(frozen(&page));
}

#[test]
fn confetti_is_capped_takes_the_named_colors_and_needs_a_run() {
    let mut page = bounded(FALLING);
    let colors = [Input::Text("#ff0000"), Input::Text("accent")];
    let burst = [200., 300., 5000., 900.].map(Input::Double);
    page.act("p2d.burst", &[&burst[..], &[Input::List(&colors)]].concat());
    assert_eq!(page.usage().particles, 300);
    let (count, colors) = page.confetti("rain").unwrap();
    assert_eq!(count, 300);
    let colors: std::collections::BTreeSet<_> = colors.into_iter().collect();
    assert_eq!(colors.len(), 2, "pieces take only the colors the page names");
    assert!(colors.contains(&0xff0000));
    seconds(&mut page, 2.2);
    assert_eq!(page.usage().particles, 0, "a frozen run releases its pieces");
    let burst = [200., 300., 50.].map(Input::Double);
    page.act("p2d.burst", &burst);
    assert_eq!(page.usage().particles, 0, "no new pieces without a click");
    page.click("go");
    page.act("p2d.burst", &burst);
    assert_eq!(page.usage().particles, 50);
}

#[test]
fn a_bounded_world_has_no_tilemaps() {
    let page = bounded(
        r##"
pixels tiles(palette: ["g": "#4caf50"], size: [8, 8], data: """
gggggggg
gggggggg
gggggggg
gggggggg
gggggggg
gggggggg
gggggggg
gggggggg
""")
tilemap level(tileset: "tiles", tile: 8, legend: ["#": 0], data: "#")
import p2d
Physics { Tilemap("level") }.frame(width: 100, height: 100)
"##,
    );
    assert_eq!(page.ask("p2d.tile", &[4, 4].map(Input::Int)), Is::Int(0));
    assert_eq!(page.ask("p2d.objects", &[]), Is::List(vec![]));
    assert_eq!(page.ask("p2d.raycast", &[4, 1, 4, 9].map(Input::Int)), Is::Null);
}

#[test]
fn a_region_belongs_to_the_first_world() {
    let page = bounded(
        r#"
VStack {
    Physics { Rect().frame(width: 20, height: 20).body(.dynamic).id("a") }.frame(width: 400, height: 300)
    Physics { Rect().frame(width: 20, height: 20).body(.dynamic).id("b") }.frame(width: 400, height: 300)
}
"#,
    );
    let everywhere = [-100_000, -100_000, 100_000, 100_000].map(Input::Int);
    assert_eq!(page.ask("p2d.regionQuery", &everywhere), Is::texts(&["a"]));
}

#[test]
fn a_page_without_limits_keeps_running() {
    let mut page = stage(FALLING, Trust::User, 400., 600.);
    seconds(&mut page, 3.);
    assert!(page.usage().running);
    assert!(page.scene(|scene| scene.physics_run(false).is_none_or(|run| run.pause == RunPause::None)));
}

fn games() -> Budget {
    Budget { games: true, bodies: 320, ..budget() }
}

fn game(source: &str, limits: Budget) -> Stage {
    Stage::open(source, Trust::User, [400., 400.], Some(limits), Words)
}

const WALKER: &str = r#"
import p2d
state arrived = ""
on go() { }
on arrive(id) { arrived = id }
Physics(continuous: true, gravity: [0, 0], bounds: true) {
    Rect().frame(width: 20, height: 20).offset(x: 40, y: 190).body(.dynamic, fixedRotation: true).id("cow")
}.frame(width: 400, height: 400)
"#;

const LIFT: &str = r#"
import p2d
state arrived = ""
on arrive(id) { arrived = id }
Physics(continuous: true, gravity: [0, 0], bounds: true) {
    Rect().frame(width: 20, height: 20).offset(x: 40, y: 190).body(.kinematic).id("lift")
}.frame(width: 400, height: 400)
"#;

fn walk(page: &mut Stage, speed: i64) {
    page.act("p2d.velocity", &[Input::Text("cow"), Input::Int(speed), Input::Int(0)]);
}

#[test]
fn a_continuous_world_runs_past_the_cap_of_an_effect() {
    let mut page = game(WALKER, games());
    assert!(page.usage().continuous);
    walk(&mut page, 20);
    assert!(page.usage().running);
    seconds(&mut page, 5.);
    assert!(page.usage().running);
    assert!(!frozen(&page));
    assert!(page.usage().steps > 240);
}

#[test]
fn a_continuous_world_is_an_effect_where_no_games_are_allowed() {
    let mut page = game(WALKER, budget());
    assert!(!page.usage().continuous);
    walk(&mut page, 20);
    seconds(&mut page, 2.5);
    assert!(frozen(&page));
}

#[test]
fn a_continuous_world_caps_moving_and_static_bodies_frames_and_steps() {
    let page = game(
        r#"
state moving = range(100)
state fixed = range(300)
Physics(continuous: true, hz: 240, substeps: 8) {
    for i in moving key i { Rect().frame(width: 3, height: 3).offset(x: (i % 50) * 6, y: (i / 50) * 6).body(.dynamic) }
    for i in fixed key i { Rect().frame(width: 1, height: 1).offset(x: (i % 100) * 3, y: 200 + (i / 100) * 3).body(.static) }
}.frame(width: 400, height: 400)
"#,
        games(),
    );
    let used = page.usage();
    assert_eq!((used.moving, used.bodies - used.moving), (64, 256));
    assert!(used.refused > 0);
    close(used.fps, 60., 1e-9);
    assert!(used.hz <= 60 && used.substeps <= 4 && used.max_steps <= 4);
}

#[test]
fn a_continuous_world_pauses_after_a_minute_without_input() {
    let mut page = game(WALKER, games());
    walk(&mut page, 5);
    seconds(&mut page, 61.);
    assert_eq!(page.budget_run().pause, RunPause::Idle);
    assert!(!page.usage().running);
    walk(&mut page, 50);
    assert!(!page.usage().running, "the page can't wake an idle game by itself");
    page.click("go");
    assert!(page.usage().running, "a click, key or command resumes it");
    assert_eq!(page.budget_run().pause, RunPause::None);
}

#[test]
fn a_continuous_world_pauses_when_it_takes_too_much_time() {
    let mut page = game(WALKER, Budget { cpu: 0., ..games() });
    walk(&mut page, 5);
    seconds(&mut page, 3.5);
    assert_eq!(page.budget_run().pause, RunPause::Cpu);
    assert!(!page.usage().running);
    assert!(page.budget_run().cpu > 0.);
    page.click("go");
    assert!(page.usage().running);
}

fn steer(page: &mut Stage, id: &str, x: i64, y: Input<'_>, speed: i64) {
    page.act("p2d.steer", &[Input::Text(id), Input::Int(x), y, Input::Int(speed)]);
}

#[test]
fn a_steered_body_walks_to_the_point_and_arrives() {
    for (source, id) in [(WALKER, "cow"), (LIFT, "lift")] {
        let mut page = game(source, games());
        steer(&mut page, id, 300, Input::Int(100), 120);
        assert_eq!(page.usage().steering, 1);
        seconds(&mut page, 1.);
        assert!(page.body(id, "x") > 60.);
        let speed = page.body(id, "vx").hypot(page.body(id, "vy"));
        assert!(speed <= 121., "{speed}");
        seconds(&mut page, 4.);
        close(page.body(id, "x"), 300., 2.);
        close(page.body(id, "y"), 100., 2.);
        assert_eq!(page.usage().steering, 0);
        assert_eq!(page.state("arrived"), Is::text(id));
        assert_eq!(page.usage().left, 0);
        if id == "cow" {
            steer(&mut page, id, 100, Input::Null, 80);
            seconds(&mut page, 0.5);
            assert_eq!(page.usage().left, 1, "a body steered left faces left");
            steer(&mut page, id, 100, Input::Null, 0);
            assert_eq!(page.usage().steering, 0, "speed 0 stops steering");
        }
    }
}

#[test]
fn a_later_motion_cancels_a_glide_or_a_steer() {
    let mut page = game(LIFT, games());
    let glide = |page: &mut Stage, x, y, seconds| {
        page.act("p2d.glide", &[Input::Text("lift"), Input::Int(x), Input::Int(y), Input::Int(seconds)]);
    };
    glide(&mut page, 300, 100, 2);
    seconds(&mut page, 0.5);
    page.act("p2d.velocity", &[Input::Text("lift"), Input::Int(0), Input::Int(0)]);
    let stopped = page.place("lift");
    seconds(&mut page, 3.);
    assert_eq!(page.place("lift"), stopped);
    assert_eq!(page.usage().gliding, 0);
    assert_eq!(page.state("arrived"), Is::text(""));
    glide(&mut page, 300, 100, 2);
    steer(&mut page, "lift", 100, Input::Int(300), 200);
    assert_eq!(page.usage().gliding, 0);
    glide(&mut page, 200, 200, 1);
    assert_eq!(page.usage().steering, 0);
    seconds(&mut page, 3.);
    close(page.body("lift", "x"), 200., 2.);
    close(page.body("lift", "y"), 200., 2.);
}

#[test]
fn several_scenes_are_separate_worlds_under_one_cap() {
    let mut page = game(
        r#"
import p2d
state a = range(200)
state b = range(200)
VStack {
    Physics(gravity: [0, 600]) {
        for i in a key i { Rect().frame(width: 2, height: 2).offset(x: (i % 100) * 3, y: (i / 100) * 3).body(.dynamic).id("a\(i)") }
    }.frame(width: 400, height: 200).id("effects")
    Physics(continuous: true, gravity: [0, 0]) {
        Rect().frame(width: 10, height: 10).offset(x: 100, y: 100).body(.dynamic).id("hero")
        for i in b key i { Rect().frame(width: 2, height: 2).offset(x: (i % 100) * 3, y: 20 + (i / 100) * 3).body(.static).id("b\(i)") }
    }.frame(width: 400, height: 200).id("farm")
}
"#,
        budget(),
    );
    let used = page.usage();
    assert_eq!((used.worlds, used.bodies, used.games), (2, 300, 0));
    assert!(page.pose("hero").is_some());
    let hero = |x: i64, y: i64| [Input::Text("hero"), Input::Int(x), Input::Int(y)];
    page.act("p2d.velocity", &hero(0, 0));
    page.act("p2d.place", &hero(200, 150));
    close(page.body("hero", "x"), 200., 0.5);
    let burst = [100, 100, 20, 400].map(Input::Int);
    page.act("p2d.burst", &[&burst[..], &[Input::List(&[]), Input::Text("farm")]].concat());
    let (count, pieces) = page.confetti("farm").unwrap();
    assert_eq!((count, pieces.len()), (20, 20), "a burst naming a scene goes there");
    let (count, pieces) = page.confetti("effects").unwrap();
    assert_eq!((count, pieces.len()), (20, 0));
    page.act("p2d.burst", &[100, 100, 300].map(Input::Int));
    assert_eq!(page.usage().particles, 300, "particles share one cap too");
    close(page.body("hero", "x"), 200., 0.5);
}

#[test]
fn a_removed_scene_drops_its_world() {
    let mut page = game(
        r#"
import p2d
state two = true
VStack {
    Physics { Rect().frame(width: 10, height: 10).body(.dynamic).id("x") }.frame(width: 100, height: 100)
    if two { Physics { Rect().frame(width: 10, height: 10).body(.dynamic).id("y") }.frame(width: 100, height: 100) }
}
"#,
        games(),
    );
    assert_eq!(page.usage().worlds, 2);
    page.set("two", Input::Bool(false));
    assert_eq!((page.usage().worlds, page.usage().bodies), (1, 1));
}

#[test]
fn a_bounded_game_shows_only_its_own_art_and_no_crowd() {
    let mut atlas = game(
        r#"
spritesheet hero(image: "hero.png", frame: 16, columns: 4, clips: ["idle": ["frames": [0]]])
Physics(continuous: true) { Sprite("hero").frame(width: 16, height: 16) }.frame(width: 100, height: 100)
"#,
        games(),
    );
    atlas.update();
    assert_eq!(atlas.usage().sprites, 0, "a picture comes from outside the page");
    let mut crowd = game(
        r##"
pixels cowArt(palette: ["w": "#ffffff", "k": "#222222"], size: [8, 4], data: """
wkkw wwww
wwww wkkw
kwwk kwwk
.ww. .ww.
""")
spritesheet cow(image: "cowArt", frame: 4, clips: ["idle": ["frames": [0]], "walk": ["frames": [0, 1], "fps": 8]])
state herd = range(100)
Physics(continuous: true, gravity: [0, 0]) {
    for i in herd key i { Sprite("cow").frame(width: 4, height: 4).offset(x: (i % 20) * 5, y: (i / 20) * 5) }
}.frame(width: 400, height: 400)
"##,
        games(),
    );
    crowd.update();
    assert_eq!(crowd.usage().sprites, 64);
}

struct Random(u64);

impl Random {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15).wrapping_add(0x2545_f491_4f6c_dd1d))
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn up_to(&mut self, last: usize) -> usize {
        (self.next() % (last as u64 + 1)) as usize
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.up_to(99) < percent
    }

    fn double(&mut self) -> f64 {
        const DOUBLES: [f64; 20] = [
            0., -0., 1., -1., 0.5, 1e-300, 1e6, -1e6, 1e9, 1e12, 1e18, 9.3e18, -9.3e18, 1e300, -1e300,
            f64::MAX, f64::MIN, f64::INFINITY, f64::NEG_INFINITY, f64::NAN,
        ];
        if self.chance(60) {
            return (self.next() % 1_000_001) as f64 / 1000. - 500.;
        }
        DOUBLES[self.up_to(DOUBLES.len() - 1)]
    }

    fn value(&mut self, names: &[&str]) -> Is {
        match self.up_to(9) {
            0..=4 => Is::Double(self.double()),
            5 => Is::Int(self.next() as i64),
            6 => Is::text(if self.chance(20) { "missing" } else { names[self.up_to(names.len() - 1)] }),
            7 => Is::List((0..self.up_to(4)).map(|_| Is::Double(self.double())).collect()),
            8 => Is::Bool(self.chance(50)),
            _ => Is::Null,
        }
    }

    fn arguments(&mut self, names: &[&str]) -> Vec<Is> {
        (0..self.up_to(6))
            .map(|i| {
                if i == 0 && self.chance(70) {
                    Is::text(names[self.up_to(names.len() - 1)])
                } else if self.chance(70) {
                    Is::Double(self.double())
                } else {
                    self.value(names)
                }
            })
            .collect()
    }
}

#[test]
fn updates_and_commands_with_extreme_values_never_stop_a_page() {
    let source = r#"
import p2d
state x = 100.0
state y = 50.0
state w = 40.0
state h = 30.0
state spin = 0.0
state items = [0, 1, 2]
state shown = true
Physics(gravity: [0, 900]) {
    Rect().frame(width: 400, height: 20).offset(x: 0, y: 560).body(.static).id("floor")
    if shown {
        for item, i in items key i {
            Rect().frame(width: w, height: h).offset(x: x + item * 10, y: y).body(.dynamic, spin: spin).id("box\(i)")
        }
    }
    Circle().frame(width: 30, height: 30).offset(x: 200, y: 100).body(.dynamic).id("ball")
}.frame(width: 400, height: 600)
"#;
    let names = ["floor", "ball", "box0", "box1", "box2", "box7"];
    let commands = [
        "body", "boxCast", "burst", "camera", "cameraShake", "confetti", "controller", "force", "glide", "gravity", "input", "jump",
        "keys", "motor", "objects", "path", "place", "play", "pointQuery", "positions", "push", "raycast", "regionQuery", "reset",
        "setTile", "shake", "shapeCast", "spin", "tile", "time", "torque", "toss", "velocity", "wake", "angle",
    ]
    .map(|name| format!("p2d.{name}"));
    let mut random = Random::new(2026);
    let mut cases = 0;
    for round in 0..40 {
        let trust = [Trust::Untrusted, Trust::User, Trust::App][round % 3];
        let mut page = stage(source, trust, 400., 600.);
        for _ in 0..150 {
            cases += 1;
            match random.up_to(5) {
                0 => {
                    let key = ["x", "y", "w", "h", "spin"][random.up_to(4)];
                    page.set(key, Input::Double(random.double()));
                }
                1 => {
                    let most = if random.chance(90) { 6 } else { 300 };
                    let items: Vec<_> = (0..random.up_to(most)).map(|_| Input::Double(random.double())).collect();
                    page.set("items", Input::List(&items));
                    page.set("shown", Input::Bool(random.chance(80)));
                }
                kind @ 2..=4 => {
                    let name = &commands[random.up_to(commands.len() - 1)];
                    let arguments = random.arguments(&names);
                    page.attempt(name, &arguments, kind != 4);
                }
                _ => {
                    let time = if random.chance(90) { 1. / 60. } else { random.double() };
                    page.tick(time);
                }
            }
        }
    }
    assert!(cases >= 6000);
}
