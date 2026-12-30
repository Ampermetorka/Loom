use super::*;

struct Random(u64);

impl Random {
    const EDGES: [f64; 20] = [
        0.,
        -0.,
        1e-300,
        1e-7,
        1e6,
        -1e6,
        1e9,
        1e12,
        1e18,
        9.3e18,
        -9.3e18,
        1e38,
        3.5e38,
        1e300,
        -1e300,
        f64::MAX,
        f64::MIN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
    ];

    fn new(seed: u64) -> Self {
        Self(
            seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)
                .wrapping_add(0x2545_F491_4F6C_DD1D),
        )
    }

    fn word(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, count: usize) -> usize {
        (self.word() % count as u64) as usize
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    fn number(&mut self) -> f64 {
        if self.chance(60) {
            self.below(200_001) as f64 / 1000. - 100.
        } else {
            Self::EDGES[self.below(20)]
        }
    }
}

const NAMES: [&str; 7] = ["floor", "land", "ball", "crate", "vox", "pillar", "card"];
const CALLS: [(&str, usize); 18] = [
    ("g3d.angularImpulse", 2),
    ("g3d.clips", 1),
    ("g3d.height", 2),
    ("g3d.hit", 2),
    ("g3d.impulse", 4),
    ("g3d.jointPosition", 2),
    ("g3d.joints", 1),
    ("g3d.pick", 2),
    ("g3d.play", 2),
    ("g3d.pointQuery", 3),
    ("g3d.sculpt", 5),
    ("g3d.setSpeed", 2),
    ("g3d.setTime", 2),
    ("g3d.spin", 4),
    ("g3d.stop", 1),
    ("g3d.torque", 2),
    ("g3d.wake", 0),
    ("g3d.regionQuery", 6),
];

fn playground() -> Vec<u8> {
    compile(&playground_source([40, 30], ", shadows: false", ""))
}

fn playground_source([width, height]: [usize; 2], shadows: &str, extra: &str) -> String {
    let calls = CALLS.map(|(name, count)| format!("{name}({})", vec!["nil"; count].join(", ")));
    let (queries, orders): (Vec<_>, Vec<_>) = calls.into_iter().partition(|call| {
        ["clips", "height", "hit", "joint", "pick", "Query"]
            .iter()
            .any(|part| call.contains(part))
    });
    format!(
        r##"
import g3d
state px = 0.0
state py = 3.0
state size = 1.0
state wide = 20.0
state level = 0.0
state count = 2
state shown = true
state found = []
on more() {{
    found = [{extra}{}]
    {}
}}
voxels crate(palette: ["w": "#c8874a", "d": "#8a5a2e"], size: [2, 2, 2], data: """
wd
dw
dw
wd
""")
Scene3D(camera: .perspective(fov: 50, position: [0, 6, 10]){shadows}) {{
    Light(.ambient, intensity: 0.5)
    Mesh(.plane).size([wide, 1, wide]).body3d(.static).id("floor")
    Terrain(size: [32, 32], height: .flat(level)).position([40, 0, 0]).body3d().id("land")
    if shown {{
        Mesh(.sphere).size(size).position([px, py, 0]).body3d(.dynamic, restitution: 0.2).id("ball")
        Mesh(.box).size([size, size * 2, size]).position([px + 2, py, 1]).body3d(.dynamic, shape: .hull).joint3d(to: "ball", kind: .hinge, motor: 90).id("crate")
        Voxels("crate").position([py, px, 0]).body3d(.dynamic).id("vox")
    }}
    Mesh(.cylinder).size([1, size, 1]).position([0, 1, px]).body3d(.kinematic, shape: .capsule).id("pillar")
    Panel3D(.texture, width: size) {{ Text("hi").padding(8).frame(width: 120) }}.position([0, 2, 0]).id("card")
}}.frame(width: {width}, height: {height})
"##,
        queries.join(", "),
        orders.join("\n    ")
    )
}

fn bodies_are_finite(game: &Game<'_>) {
    for name in NAMES {
        let body = game.body(name);
        if body != Nil {
            for part in ["position", "velocity", "spin"] {
                let point = body.field(part).point();
                assert!(
                    point.iter().all(|x| x.is_finite()),
                    "{name} {part} {point:?}"
                );
            }
        }
    }
}

#[test]
fn a_scene_stands_whatever_values_its_page_gives_it() {
    let bytes = playground();
    let mut random = Random::new(3);
    let mut extra = Random::new(19);
    for round in 0..30 {
        let mut game = Game::open(
            &bytes,
            [Trust::Untrusted, Trust::User, Trust::App][round % 3],
        );
        for _ in 0..120 {
            match random.below(4) {
                0 => {
                    let name = ["px", "py", "size", "wide", "level"][random.below(5)];
                    game.set(name, Input::Double(random.number()));
                }
                1 => {
                    let count = if extra.chance(80) {
                        extra.below(7) as i64
                    } else {
                        extra.below(406) as i64 - 5
                    };
                    game.set("count", Input::Int(count));
                    game.set("shown", Input::Bool(random.chance(80)));
                }
                2 => game.tick(if random.chance(90) {
                    1. / 120.
                } else {
                    random.number().abs().min(1e6)
                }),
                _ => {
                    game.ask(
                        "g3d.position",
                        &[Input::Text(NAMES[extra.below(NAMES.len())])],
                    );
                    game.ask(
                        "g3d.pick",
                        &[
                            Input::Double(random.number()),
                            Input::Double(random.number()),
                        ],
                    );
                }
            }
        }
        bodies_are_finite(&game);
    }
}

#[test]
fn a_scene_stands_whatever_its_calls_are_given() {
    let bytes = playground();
    let mut random = Random::new(11);
    let calls: Vec<_> = [&QUERIES[..], &ACTIONS, &CALLS].concat();
    let calls: Vec<_> = calls
        .iter()
        .map(|call| call.0)
        .filter(|name| name.starts_with("g3d."))
        .collect();
    for round in 0..20 {
        let mut game = Game::open(
            &bytes,
            [Trust::Untrusted, Trust::User, Trust::App][round % 3],
        );
        for _ in 0..300 {
            let numbers: Vec<_> = (0..4).map(|_| Input::Double(random.number())).collect();
            let arguments: Vec<_> = (0..random.below(8))
                .map(|i| match random.below(10) {
                    _ if i == 0 && random.chance(70) => Input::Text(NAMES[random.below(7)]),
                    0 => Input::Int(random.below(21) as i64 - 10),
                    1 => Input::Text(if random.chance(80) {
                        NAMES[random.below(7)]
                    } else {
                        "missing"
                    }),
                    2 => Input::List(&numbers[..random.below(5)]),
                    3 => [Input::Null, Input::Bool(true), Input::Int(i64::MAX)][random.below(3)],
                    _ => Input::Double(random.number()),
                })
                .collect();
            let name = calls[random.below(calls.len())];
            match random.below(5) {
                0 | 1 => game.tell(name, &arguments),
                2 | 3 => {
                    game.ask(name, &arguments);
                }
                _ => game.tick(1. / 120.),
            }
        }
        bodies_are_finite(&game);
    }
}

#[test]
fn damaged_values_in_every_modifier_leave_the_nodes_of_a_scene() {
    let bytes = compile(
        r##"
state a = 0
Scene3D(camera: .perspective(fov: a)) {
    Mesh(.box).position(a).rotation(a).scale(a).size(a).material(a).color(a).move(a, wrap: a).tag(a).id("x")
    Light(.point, color: a, intensity: a, range: a)
    Voxels(palette: ["x": "#fff"], size: [1, 1, 1], data: "x").scale(a).id("voxels")
    Terrain(size: a, height: a, cell: a, step: a, style: a, colors: a, steep: a).id("land")
}.frame(height: 100)
"##,
    );
    let mut game = Game::open(&bytes, Trust::App);
    let list = [Input::Int(1), Input::Text("x"), Input::Null];
    let record = [("case", Input::Text("pbr")), ("roughness", Input::Int(-9))];
    for value in [
        Input::Null,
        Input::Int(-3),
        Input::Double(f64::NAN),
        Input::Double(f64::INFINITY),
        Input::Double(1e300),
        Input::Text("#zzz"),
        Input::List(&[]),
        Input::List(&list),
        Input::Record(&record),
    ] {
        game.set("a", value);
        game.tick(1. / 60.);
        for id in ["x", "voxels", "land"] {
            let place = game.ask("g3d.position", &[Input::Text(id)]).point();
            assert!(
                place.iter().all(|x| x.is_finite()),
                "{value:?} {id} {place:?}"
            );
        }
    }
}

#[test]
fn extreme_elapsed_times_and_pick_rays_leave_a_usable_scene_at_every_trust() {
    use loom_scene_3d::{DocumentScene, NoPhysics, Rest, Trust as SceneTrust};
    let bytes = playground();
    let mut random = Random::new(31);
    for (trust, scene_trust) in [
        (Trust::Untrusted, SceneTrust::Untrusted),
        (Trust::User, SceneTrust::User),
        (Trust::App, SceneTrust::App),
    ] {
        let mut game = Game::open(&bytes, trust);
        let mut scene = DocumentScene::new(scene_trust);
        let root = DocumentScene::containers(game.session(), 0, None, 1)[0];
        let mut hits = 0;
        for i in 0..1200 {
            if i % 10 == 0 {
                game.set("px", Input::Double(random.number()));
            }
            let dt = if i % 3 == 0 {
                random.number()
            } else {
                1. / 120.
            };
            let frame = scene
                .frame_session(
                    game.session(),
                    1,
                    root,
                    dt,
                    [400., 300.],
                    &mut NoPhysics,
                    &mut Rest,
                )
                .unwrap();
            let origin = [(); 3].map(|_| random.number() as f32);
            let dir = [random.number() as f32, -1., random.number() as f32];
            if let Some((id, point)) = frame.snapshot.pick(origin, dir, |_| true) {
                assert!(frame.snapshot.get(id).is_some());
                assert!(point.iter().all(|v| v.is_finite()));
            }
            hits += usize::from(
                frame
                    .snapshot
                    .pick([0., 8., 0.], [0., -1., 0.], |_| true)
                    .is_some(),
            );
        }
        assert_eq!(hits, 1200);
    }
}

const SCENE_CALLS: [&str; 48] = [
    "g3d.angularImpulse",
    "g3d.applyImpulse",
    "g3d.body",
    "g3d.cameraShake",
    "g3d.clips",
    "g3d.contacts",
    "g3d.drive",
    "g3d.fixedTime",
    "g3d.force",
    "g3d.gravity",
    "g3d.grounded",
    "g3d.height",
    "g3d.hit",
    "g3d.impulse",
    "g3d.jointPosition",
    "g3d.joints",
    "g3d.jump",
    "g3d.keys",
    "g3d.motor",
    "g3d.navigate",
    "g3d.navNearest",
    "g3d.navPath",
    "g3d.orient",
    "g3d.overlap",
    "g3d.pick",
    "g3d.place",
    "g3d.play",
    "g3d.pointQuery",
    "g3d.position",
    "g3d.push",
    "g3d.raycast",
    "g3d.reset",
    "g3d.sculpt",
    "g3d.setCamera",
    "g3d.setSpeed",
    "g3d.setSpin",
    "g3d.setTime",
    "g3d.setVelocity",
    "g3d.shapeCast",
    "g3d.spin",
    "g3d.stop",
    "g3d.tickBudget",
    "g3d.time",
    "g3d.torque",
    "g3d.vehicle",
    "g3d.velocity",
    "g3d.wake",
    "g3d.walk",
];

#[test]
fn commands_and_queries_with_extreme_arguments() {
    let source = playground_source([400, 300], "", "g3d.keys(), ");
    let bytes = compile(&source);
    let mut random = Random::new(11);
    let mut cases = 0;
    let mut seen = [false; 48];
    for round in 0..20 {
        let trust = [Trust::Untrusted, Trust::User, Trust::App][round % 3];
        let mut game = Game::open(&bytes, trust);
        for _ in 0..300 {
            let index = random.below(SCENE_CALLS.len());
            seen[index] = true;
            let name = SCENE_CALLS[index];
            let mut lists = [const { Vec::new() }; 7];
            let mut args = Vec::new();
            for (i, list) in lists.iter_mut().take(random.below(8)).enumerate() {
                let value = if i == 0 && random.chance(70) {
                    Input::Text(NAMES[random.below(7)])
                } else if random.chance(70) {
                    Input::Double(random.number())
                } else {
                    match random.below(10) {
                        0..=4 => Input::Double(random.number()),
                        5 if random.chance(50) => Input::Int(random.below(21) as i64 - 10),
                        5 => Input::Int(random.word() as i64),
                        6 if random.chance(80) => Input::Text(NAMES[random.below(7)]),
                        6 => Input::Text("missing"),
                        7 => {
                            list.extend(
                                (0..random.below(5)).map(|_| Input::Double(random.number())),
                            );
                            Input::List(list)
                        }
                        8 => Input::Bool(random.chance(50)),
                        _ => Input::Null,
                    }
                };
                args.push(value);
            }
            match random.below(5) {
                0 | 1 => game.tell(name, &args),
                2 | 3 => {
                    game.ask(name, &args);
                }
                _ => game.tick(1. / 120.),
            }
            cases += 1;
        }
    }
    assert_eq!(cases, 6000);
    assert!(seen.into_iter().all(|called| called));
}
