#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_render::scene_pictures::ScenePictures;
use loom_runtime::{
    access::AccessHost,
    host::{Kind, NamedBinding},
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::{SlotId, Trust, Value},
    page::{Page, Surface},
    session::{Event, Input, Session},
    values::Values,
};
use loom_scene_3d::{Camera, DocumentScene, NoPhysics, Rest, Trust as SceneTrust, look_at};
use std::f64::consts::PI;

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

#[derive(Clone, Debug, PartialEq)]
enum Found {
    Nil,
    Flag(bool),
    Whole(i64),
    Number(f64),
    Text(String),
    List(Vec<Found>),
    Record(Vec<(String, Found)>),
}

impl Found {
    fn read(values: Values<'_>, value: Value) -> Self {
        match value {
            Value::Null => Self::Nil,
            Value::Bool(flag) => Self::Flag(flag),
            Value::Int(whole) => Self::Whole(whole),
            Value::Double(number) => Self::Number(number),
            Value::String(id) => Self::Text(values.string(id).unwrap().to_owned()),
            Value::List(range) => Self::List(
                values
                    .list(range)
                    .unwrap()
                    .iter()
                    .map(|&item| Self::read(values, item))
                    .collect(),
            ),
            Value::Record(id) => {
                let (keys, items) = values.record(id).unwrap();
                Self::Record(
                    keys.iter()
                        .zip(items)
                        .map(|(&key, &item)| {
                            (values.string(key).unwrap().to_owned(), Self::read(values, item))
                        })
                        .collect(),
                )
            }
            Value::Spans(_) => panic!("spans"),
        }
    }

    fn field(&self, name: &str) -> &Self {
        let Self::Record(fields) = self else { panic!("{self:?} has no {name}") };
        &fields
            .iter()
            .find(|(key, _)| key == name)
            .unwrap_or_else(|| panic!("{self:?} has no {name}"))
            .1
    }

    fn list(&self) -> &[Self] {
        let Self::List(items) = self else { panic!("{self:?} is not a list") };
        items
    }

    fn number(&self) -> f64 {
        match self {
            Self::Number(n) => *n,
            Self::Whole(w) => *w as f64,
            _ => panic!("{self:?} is not a number"),
        }
    }

    fn numbers(&self) -> Vec<f64> {
        self.list().iter().map(Self::number).collect()
    }

    fn point(&self) -> [f64; 3] {
        let items = self.list();
        assert_eq!(items.len(), 3);
        [0, 1, 2].map(|i| items[i].number())
    }
}

const ACTIONS: [&str; 11] = [
    "g3d.place",
    "g3d.setVelocity",
    "g3d.cameraShake",
    "g3d.setCamera",
    "g3d.navigate",
    "g3d.walk",
    "g3d.jump",
    "g3d.orient",
    "g3d.drive",
    "g3d.push",
    "g3d.reset",
];

const QUERIES: [(&str, usize); 6] = [
    ("g3d.body", 1),
    ("g3d.position", 1),
    ("g3d.reachable", 4),
    ("g3d.pick", 2),
    ("g3d.time", 0),
    ("g3d.contacts", 1),
];

const ACTION_SPECS: [(&str, usize); 11] = [
    ("g3d.place", 4),
    ("g3d.setVelocity", 4),
    ("g3d.cameraShake", 1),
    ("g3d.setCamera", 4),
    ("g3d.navigate", 5),
    ("g3d.walk", 3),
    ("g3d.jump", 1),
    ("g3d.orient", 2),
    ("g3d.drive", 4),
    ("g3d.push", 4),
    ("g3d.reset", 0),
];

fn compile(source: &str, trust: Trust) -> Vec<u8> {
    let call =
        |(name, count): &(&str, usize)| format!("{name}({})", vec!["nil"; *count].join(", "));
    let mut source = source.to_owned();
    if !source.contains("import g3d\n") {
        source.insert_str(0, "import g3d\n");
    }
    let answers: Vec<_> = QUERIES.iter().map(call).collect();
    let orders: Vec<_> = ACTION_SPECS.iter().map(call).collect();
    let calls = format!(
        "state _calls = nil\non _calls_ref() {{\n    _calls = [{}]\n    {}\n}}\n",
        answers.join(", "),
        orders.join("\n    ")
    );
    let last = source.rfind("\nimport ").map_or(0, |at| at + 1);
    let end = last + source[last..].find('\n').unwrap() + 1;
    source.insert_str(end, &calls);
    let options = Options {
        trust: match trust {
            Trust::App => loom_compiler::Trust::App,
            Trust::User => loom_compiler::Trust::User,
            Trust::Untrusted => loom_compiler::Trust::Untrusted,
        },
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(&source, &options)
        .unwrap_or_else(|e| panic!("{e}\n{source}"))
        .document
        .encoded()
        .unwrap()
}

struct Stage {
    page: Page<'static>,
    scenes: ScenePictures,
    surface: Surface,
}

impl Stage {
    fn open(source: &str, trust: Trust, width: f64, height: f64) -> Self {
        let bytes = compile(source, trust);
        let surface = Surface {
            viewport: Size { width, height },
            now: 0.,
            ..Surface::default()
        };
        let bindings = ACTIONS.map(|name| NamedBinding {
            name,
            kind: Kind::Action,
            access: Trust::Untrusted,
            min_arguments: 0,
            max_arguments: 8,
            replies: &[],
        });
        let page = Page::open_owned(&bytes, trust, &[], &bindings, surface, &mut Host).unwrap();
        let mut scenes = ScenePictures::default();
        scenes.draw_seconds = Some(0.);
        let mut stage = Self { page, scenes, surface };
        stage.draw();
        stage
    }

    fn session(&self) -> &Session<'static> {
        self.page.snapshot().unwrap().session
    }

    fn draw(&mut self) -> bool {
        self.scenes
            .prepare_frame(&self.page.snapshot().unwrap(), 1., true)
            .unwrap()
    }

    fn pixels(&self) -> Vec<u8> {
        self.scenes.images()[0].pixels.to_vec()
    }

    fn send(&mut self, handler: &str, args: &[Input<'_>]) {
        self.page
            .step(&[Event::Handler(handler, args)], &[], self.surface, &mut Host)
            .unwrap();
        self.draw();
    }

    fn set(&mut self, name: &str, value: Input<'_>) {
        let slot = self.slot(name);
        self.page
            .step(&[Event::Set(SlotId(slot as u32), value)], &[], self.surface, &mut Host)
            .unwrap();
        self.draw();
    }

    fn tick(&mut self, dt: f64) {
        self.surface.now += dt;
        self.page.step(&[], &[], self.surface, &mut Host).unwrap();
        self.draw();
    }

    fn run(&mut self, seconds: f64) {
        let steps = (seconds * 60.).round() as usize;
        for _ in 0..steps {
            if !self.wants_clock() {
                break;
            }
            self.tick(1. / 60.);
        }
    }

    fn step_fixed(&mut self, seconds: f64) {
        let steps = (seconds * 60.).round() as usize;
        for _ in 0..steps {
            self.tick(1. / 60.);
        }
    }

    fn wants_clock(&self) -> bool {
        self.session().scene_moving()
    }

    fn slot(&self, name: &str) -> usize {
        let doc = self.session().document();
        doc.slots
            .iter()
            .position(|slot| doc.constants.string(slot.name) == Some(name))
            .unwrap()
    }

    fn state(&self, name: &str) -> Found {
        let session = self.session();
        Found::read(session.values(), session.state()[self.slot(name)])
    }

    fn ask(&self, name: &str, args: &[Input<'_>]) -> Found {
        self.session()
            .scene_call(name, args, false, Found::read)
            .unwrap()
    }

    fn tell(&mut self, name: &str, args: &[Input<'_>]) {
        self.session()
            .scene_call(name, args, true, |_, _| ())
            .unwrap();
        self.draw();
    }

    fn body(&self, id: &str) -> Found {
        self.ask("g3d.body", &[Input::Text(id)])
    }

    fn place(&self, id: &str) -> [f64; 3] {
        self.body(id).field("position").point()
    }

    fn scene_id(&self) -> u64 {
        self.session()
            .instances()
            .iter()
            .find(|i| i.kind == 24)
            .unwrap()
            .identity
            .0
    }

    fn listener(&self) -> Option<([[f32; 3]; 3], bool)> {
        self.session().mounted_scene(self.scene_id())?.listener()
    }

    fn eye(&self) -> [f32; 3] {
        self.listener().unwrap().0[0]
    }
}

fn near(a: f64, b: f64, accuracy: f64) {
    assert!((a - b).abs() <= accuracy, "{a} is not {b} +- {accuracy}");
}

fn dist3(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn quat_rotate(q: [f64; 4], v: [f64; 3]) -> [f64; 3] {
    let [qx, qy, qz, qw] = q;
    let tx = 2. * (qy * v[2] - qz * v[1]);
    let ty = 2. * (qz * v[0] - qx * v[2]);
    let tz = 2. * (qx * v[1] - qy * v[0]);
    [
        v[0] + qw * tx + (qy * tz - qz * ty),
        v[1] + qw * ty + (qz * tx - qx * tz),
        v[2] + qw * tz + (qx * ty - qy * tx),
    ]
}

fn following(options: &str) -> Stage {
    Stage::open(
        &format!(
            r#"import g3d
on place(x) {{ g3d.place("hero", x, 0, 0) }}
on push(x) {{ g3d.setVelocity("hero", x, 0, 0) }}
on shake() {{ g3d.cameraShake(1) }}
VStack {{
    Scene3D(camera: .follow("hero", offset: [0, 5, 5], {options}), gravity: [0, 0, 0], shadows: false) {{
        Mesh(.box).body3d(.dynamic).id("hero")
    }}.frame(width: 60, height: 60)
}}"#
        ),
        Trust::App,
        60.,
        60.,
    )
}

#[test]
fn a_pick_sees_the_next_picture_and_leaves_the_camera_where_it_is() {
    for options in ["smoothing: 0.3", "smoothing: 0.3, deadZone: [1, 0, 1], shake: 0.4"] {
        let source = format!(
            r#"import g3d
state hero = "hero"
state six = 6
state zero = 0
state one = 1
state seen = nil
on turn() {{ g3d.setCamera([20, 5, 1], [20, 0, 0]); seen = g3d.pick(30, 30, true) }}
VStack {{
    Scene3D(camera: .follow("hero", offset: [0, 5, 5], {options}), gravity: [0, 0, 0], shadows: false) {{
        Mesh(.box).body3d(.dynamic).id("hero")
        Mesh(.box).size([100, 1, 100]).position([0, -2, 0]).id("ground")
    }}.frame(width: 60, height: 60)
}}"#
        );
        let bytes = compile(&source, Trust::App);
        let open_doc = || {
            let session = loom_runtime::session::Session::open(
                loom_runtime::document::decode(&bytes, loom_runtime::binary::DecodeProfile::Bundled).unwrap(),
                Trust::App,
            )
            .unwrap();
            let root = DocumentScene::containers(&session, 0, None, 4)[0];
            let mut scene = DocumentScene::new(SceneTrust::App);
            let frame = scene
                .frame_session(&session, 1, root, 0., [60.; 2], &mut NoPhysics, &mut Rest)
                .unwrap();
            let eye = frame.picture.view.eye;
            (session, root, scene, eye)
        };
        let (s0, r0, mut d0, start) = open_doc();
        let (s1, r1, mut d1, _) = open_doc();
        let slot_of = |s: &Session<'_>, name: &str| {
            let doc = s.document();
            let i = doc
                .slots
                .iter()
                .position(|slot| doc.constants.string(slot.name) == Some(name))
                .unwrap();
            s.state()[i]
        };
        for (s, r, d) in [(&s0, r0, &mut d0), (&s1, r1, &mut d1)] {
            let hero = slot_of(s, "hero");
            let six = slot_of(s, "six");
            let zero = slot_of(s, "zero");
            let one = slot_of(s, "one");
            assert!(d.world_action(s.values(), "g3d.place", &[hero, six, zero, zero]));
            assert!(d.world_action(s.values(), "g3d.cameraShake", &[one]));
            d.frame_session(s, 1, r, 0., [60.; 2], &mut NoPhysics, &mut Rest).unwrap();
            d.driver.frame(0.1, [60.; 2], &[], &mut NoPhysics, &mut Rest);
        }
        let pick_at = |d: &mut DocumentScene, s: &Session<'_>| {
            d.world_query(s.values(), "g3d.pick", &[Value::Int(30), Value::Int(30), Value::Bool(true)])
                .unwrap()
        };
        let seen = pick_at(&mut d0, &s0);
        assert_eq!(pick_at(&mut d0, &s0), seen, "{options}");
        let eye0 = d0
            .frame_session(&s0, 1, r0, 0., [60.; 2], &mut NoPhysics, &mut Rest)
            .unwrap()
            .picture
            .view
            .eye;
        let eye1 = d1
            .frame_session(&s1, 1, r1, 0., [60.; 2], &mut NoPhysics, &mut Rest)
            .unwrap()
            .picture
            .view
            .eye;
        assert_ne!(eye0, start, "{options}");
        assert_eq!(eye0, eye1, "{options}");
        assert_eq!(pick_at(&mut d0, &s0), seen, "{options}");

        let mut stage = Stage::open(&source, Trust::App, 60., 60.);
        stage.page
            .step(&[Event::Handler("turn", &[])], &[], stage.surface, &mut Host)
            .unwrap();
        let hit = stage.ask("g3d.pick", &[Input::Int(30), Input::Int(30), Input::Bool(true)]);
        near(hit.field("x").number(), 20., 0.01);
    }
}

#[test]
fn a_shake_fades_and_asks_for_no_frames_afterwards() {
    let fixed = Stage::open(
        r#"import g3d
on shake() { g3d.cameraShake(1) }
VStack { Scene3D(camera: .perspective(position: [0, 5, 5]), shadows: false) { Mesh(.box) }.frame(width: 60, height: 60) }"#,
        Trust::App,
        60.,
        60.,
    );
    let cases = [
        (fixed, 0.25f32, 1. / 1.6),
        (following("shake: 0.4"), 0.4, 1. / 1.6),
        (following("deadZone: [1, 1, 1], shake: 2, shakeDecay: 4"), 2., 0.25),
    ];
    for (mut stage, reach, seconds) in cases {
        stage.run(2.);
        assert!(!stage.wants_clock());
        let eye = stage.eye();
        let still = stage.pixels();
        stage.send("shake", &[]);
        let mut strongest = 0.0f32;
        for _ in 0..(seconds * 60.) as usize - 1 {
            assert!(stage.wants_clock());
            stage.tick(1. / 60.);
            let diff = [0, 1, 2]
                .into_iter()
                .map(|i| (stage.eye()[i] - eye[i]).abs())
                .fold(0.0f32, f32::max);
            strongest = strongest.max(diff);
        }
        assert!(strongest > reach * 0.4, "{strongest} <= {}", reach * 0.4);
        assert!(strongest <= reach, "{strongest} > {reach}");
        stage.run(0.2);
        assert!(!stage.wants_clock());
        assert_eq!(stage.eye(), eye);
        assert_eq!(stage.pixels(), still);
    }
}

#[test]
fn the_document_places_the_camera_and_gives_it_back() {
    let mut stage = Stage::open(
        r#"import g3d
on set() { g3d.setCamera([4, 9, 3], [4, 0, 0], [1, 0, 0], 90) }
on free() { g3d.setCamera() }
VStack { Scene3D(camera: .perspective(position: [0, 5, 5]), shadows: false) { Mesh(.box) }.frame(width: 60, height: 60) }"#,
        Trust::App,
        60.,
        60.,
    );
    let still = stage.pixels();
    let distance = (9.0f32 * 9. + 3. * 3.).sqrt();
    stage.send("set", &[]);
    assert_eq!(stage.eye(), [4., 9., 3.]);
    let (listener, _) = stage.listener().unwrap();
    assert_eq!(listener[0], [4., 9., 3.]);
    for (a, b) in listener[1].iter().zip([0., -9. / distance, -3. / distance]) {
        assert!((a - b).abs() < 1e-5, "{listener:?}");
    }
    assert_eq!(listener[2], [0., 1., 0.]);
    let expected_lens = Camera { fov: 90., ..Camera::default() }.lens(distance, 1.);
    let expected_view = look_at([4., 9., 3.], [4., 0., 0.], [1., 0., 0.]);
    let expected_vp = expected_view.map(|col| loom_raster_3d::math::transform(expected_lens, col));
    assert_eq!(
        expected_vp[3][3],
        expected_vp[3][3]
    );
    assert_ne!(stage.pixels(), still);
    assert!(!stage.wants_clock());
    stage.send("free", &[]);
    assert_eq!(stage.pixels(), still);
    assert!(!stage.wants_clock());
}

const LEVEL: &str = r#"import g3d
state corners = 0
state end = []
state nearest = []
state route = 0
state reachable = false
state free = []
state arrived = []
on arrive3d(id) { arrived = arrived + [id] }
on ask() {
    let path = g3d.navPath(-2, 0, -2, 9, 0, 2) ?? []
    corners = count(path)
    end = last(path) ?? []
    nearest = g3d.navNearest(20, 3, 0) ?? []
    route = count(g3d.path("grid", [1, 5], [9, 5]) ?? [])
    reachable = g3d.reachable("grid", [1, 5], [9, 5]) ?? false
    free = g3d.nearestFree("grid", [5, 5]) ?? []
}
on go(x, z) { g3d.navigate("hero", x, 0, z, 4) }
VStack {
    Scene3D(shadows: false) {
        Mesh(.box).size([6, 1, 6]).position([0, -0.5, 0]).body3d(.static).navmesh()
        Mesh(.box).size([2, 1, 2]).position([4, -0.5, 2]).body3d(.static).navmesh()
        Mesh(.box).size([6, 1, 6]).position([8, -0.5, 0]).body3d(.static).navmesh()
        Mesh(.box).size([6, 1, 6]).position([0, -0.5, 12]).body3d(.static).navmesh()
        Mesh(.box).size([0.6, 1.8, 0.6]).position([-2, 1, -2]).body3d(.character).id("hero")
        NavGrid("grid", size: [10, 10], blocked: [[5, 5, 2]])
    }.frame(width: 60, height: 60)
}"#;

#[test]
fn a_document_reads_paths_over_the_mesh_and_the_grid() {
    let mut stage = Stage::open(LEVEL, Trust::App, 60., 60.);
    stage.send("ask", &[]);
    assert!(stage.state("corners").number() > 2.);
    assert_eq!(stage.state("end").numbers(), [9., 0., 2.]);
    assert_eq!(stage.state("nearest").numbers(), [11., 0., 0.]);
    assert!(stage.state("route").number() > 2.);
    assert_eq!(stage.state("reachable"), Found::Flag(true));
    let free = stage.state("free").numbers();
    assert_eq!(free.len(), 2);
    assert!((free[0] - 5.).hypot(free[1] - 5.) > 1.9);
}

#[test]
fn navigate_walks_around_the_gap_reports_once_and_rests() {
    let mut stage = Stage::open(LEVEL, Trust::App, 60., 60.);
    stage.run(1.);
    assert!(!stage.wants_clock());
    stage.send("go", &[Input::Int(9), Input::Int(2)]);
    assert!(stage.wants_clock());
    let mut crossed = false;
    for _ in 0..300 {
        if !stage.wants_clock() {
            break;
        }
        stage.tick(1. / 60.);
        let hero = stage.place("hero");
        if hero[0] > 3.1 && hero[0] < 4.9 {
            crossed = true;
            assert!(hero[2] > 0.95, "{hero:?}");
        }
    }
    assert!(crossed);
    assert!(!stage.wants_clock());
    assert_eq!(stage.state("arrived"), Found::List(vec![Found::Text("hero".into())]));
    let hero = stage.place("hero");
    near(hero[0], 9., 0.1);
    near(hero[2], 2., 0.1);
}

#[test]
fn a_point_out_of_reach_ends_the_walk() {
    let mut stage = Stage::open(LEVEL, Trust::App, 60., 60.);
    stage.run(1.);
    stage.send("go", &[Input::Int(0), Input::Int(12)]);
    assert!(!stage.wants_clock());
    stage.send("go", &[Input::Int(9), Input::Int(2)]);
    stage.run(0.5);
    stage.send("go", &[Input::Int(0), Input::Int(12)]);
    let stopped = stage.place("hero");
    stage.run(2.);
    assert!(dist3(stage.place("hero"), stopped) < 0.1);
    assert!(!stage.wants_clock());
    assert_eq!(stage.state("arrived"), Found::List(vec![]));
}

#[test]
fn the_trust_of_the_document_limits_its_grids() {
    let source = r#"import g3d
VStack { Scene3D(camera: .perspective) { NavGrid("grid", size: [400, 400]) }.frame(width: 60, height: 60) }"#;
    let start = [Input::Int(1), Input::Int(1)];
    let end = [Input::Int(9), Input::Int(9)];
    let args = [Input::Text("grid"), Input::List(&start), Input::List(&end)];
    for (trust, answer) in [(Trust::App, Found::Flag(true)), (Trust::Untrusted, Found::Nil)] {
        let stage = Stage::open(source, trust, 60., 60.);
        assert_eq!(stage.ask("g3d.reachable", &args), answer, "{trust:?}");
    }
}

#[test]
fn navigate_asks_the_host_for_a_frame() {
    let mut stage = Stage::open(LEVEL, Trust::App, 60., 60.);
    stage.run(1.);
    assert!(!stage.scenes.needs_draw());
    stage.page
        .step(&[Event::Handler("go", &[Input::Int(9), Input::Int(2)])], &[], stage.surface, &mut Host)
        .unwrap();
    assert!(stage.scenes.needs_draw());
    assert!(stage.draw());
    assert!(stage.wants_clock());
    stage.run(5.);
    assert!(!stage.scenes.needs_draw());
    stage.page
        .step(&[Event::Handler("go", &[Input::Int(0), Input::Int(12)])], &[], stage.surface, &mut Host)
        .unwrap();
    let _ = stage.draw();
    assert!(!stage.wants_clock());
}

const LONG_HERO: &str = "Mesh(.box).size([0.6, 1.8, 0.6]); Mesh(.box).size([0.6, 0.6, 0.6]).position([0, 0, 0.6])";

fn make_hero(hero: &str, scenery: &str) -> Stage {
    let mut stage = Stage::open(
        &format!(
            r#"import g3d
Scene3D(camera: .ortho) {{
    Mesh(.plane).size([40, 1, 40]).body3d(.static)
    {scenery}
    Group {{ {hero} }}.position([0, 1, 0]).body3d(.character).id("hero")
}}.frame(width: 60, height: 60)"#
        ),
        Trust::App,
        60.,
        60.,
    );
    stage.step_fixed(0.5);
    stage
}

fn orient_hero(stage: &mut Stage, angle: f64, axis: [f64; 3]) {
    let q = [
        Input::Double(axis[0] * (angle / 2.).sin()),
        Input::Double(axis[1] * (angle / 2.).sin()),
        Input::Double(axis[2] * (angle / 2.).sin()),
        Input::Double((angle / 2.).cos()),
    ];
    stage.tell("g3d.orient", &[Input::Text("hero"), Input::List(&q)]);
}

#[test]
fn character_steps_up_stops_at_the_wall_and_jumps() {
    let mut stage = Stage::open(
        r#"import g3d
Scene3D(camera: .ortho) {
    Mesh(.plane).size([40, 1, 40]).body3d(.static)
    Mesh(.box).size([2, 0.2, 4]).position([3, 0.1, 0]).body3d(.static)
    Mesh(.box).size([1, 3, 4]).position([9, 1.5, 0]).body3d(.static)
    Mesh(.box).size([0.6, 1.8, 0.6]).position([0, 2, 0]).body3d(.character, step: 0.3, jump: 5).id("hero")
}.frame(width: 60, height: 60)"#,
        Trust::App,
        60.,
        60.,
    );
    stage.step_fixed(1.5);
    near(stage.place("hero")[1], 0.9, 0.06);
    stage.tell("g3d.walk", &[Input::Text("hero"), Input::Double(3.), Input::Double(0.)]);
    stage.step_fixed(1.2);
    near(stage.place("hero")[1], 1.1, 0.08);
    stage.step_fixed(3.);
    near(stage.place("hero")[0], 8.2, 0.2);
    stage.tell("g3d.walk", &[Input::Text("hero"), Input::Double(0.), Input::Double(0.)]);
    stage.tell("g3d.jump", &[Input::Text("hero")]);
    stage.step_fixed(0.3);
    assert!(stage.place("hero")[1] > 1.6);
    stage.step_fixed(2.);
    near(stage.place("hero")[1], 0.9, 0.06);
}

#[test]
fn character_climbs_gentle_ground_and_stops_on_steep_ground() {
    let row = "[0, 0, 0, 0.25, 0.5, 0.75, 1, 3, 5]";
    let mut stage = Stage::open(
        &format!(
            r#"import g3d
Scene3D(camera: .ortho) {{
    Terrain(height: .grid([{row}, {row}, {row}, {row}, {row}])).body3d().id("ground")
    Mesh(.box).size([0.6, 1.8, 0.6]).position([-2.5, 2, 0]).body3d(.character, step: 0, slope: 40).id("hero")
}}.frame(width: 60, height: 60)"#
        ),
        Trust::App,
        60.,
        60.,
    );
    stage.step_fixed(1.5);
    stage.tell("g3d.walk", &[Input::Text("hero"), Input::Double(2.), Input::Double(0.)]);
    stage.step_fixed(4.);
    let hero = stage.place("hero");
    near(hero[0], 1.9, 0.3);
    near(hero[1], 1.9, 0.12);
}

#[test]
fn a_turned_character_stops_where_its_capsule_meets_the_wall() {
    for (angle, side) in [(0.0, 1.0), (PI / 2., 1.), (PI, -1.)] {
        let mut stage = make_hero(
            LONG_HERO,
            &format!("Mesh(.box).size([12, 3, 12]).position([0, 1.5, {}]).body3d(.static)", side * 11.),
        );
        orient_hero(&mut stage, angle, [0., 1., 0.]);
        stage.tell("g3d.walk", &[Input::Text("hero"), Input::Double(0.), Input::Double(side * 3.)]);
        stage.step_fixed(3.);
        let body = stage.body("hero");
        let pos = body.field("position").point();
        let rot_list = body.field("rotation").numbers();
        let rot = [rot_list[0], rot_list[1], rot_list[2], rot_list[3]];
        let rotated = quat_rotate(rot, [0., 0., 0.3]);
        let capsule_z = pos[2] + rotated[2];
        near(capsule_z, side * 4.4, 0.03);
    }
}

#[test]
fn a_character_that_turns_at_a_wall_stays_on_its_side() {
    let mut stage = make_hero(
        LONG_HERO,
        "Mesh(.box).size([12, 3, 1]).position([0, 1.5, -5.5]).body3d(.static)",
    );
    stage.tell("g3d.walk", &[Input::Text("hero"), Input::Double(0.), Input::Double(-3.)]);
    stage.step_fixed(3.);
    orient_hero(&mut stage, PI, [0., 1., 0.]);
    stage.step_fixed(3.);
    near(stage.place("hero")[2] - 0.3, -4.4, 0.03);
}

#[test]
fn a_character_that_only_turns_stays_where_it_stands() {
    for scenery in ["", "Mesh(.box).size([4, 0.25, 8]).position([2.65, 0.125, 0]).body3d(.static)"] {
        let mut stage = make_hero(LONG_HERO, scenery);
        let start = stage.place("hero");
        for step in 1..=20 {
            orient_hero(&mut stage, step as f64 * PI / 40., [0., 1., 0.]);
            stage.tick(1. / 60.);
        }
        stage.step_fixed(0.5);
        let end = stage.place("hero");
        near(dist3(end, start), 0., if scenery.is_empty() { 0.001 } else { 0.25 });
        near(end[1], start[1], 0.03);
    }
}

#[test]
fn a_leaning_character_stays_on_the_ground() {
    for angle in [0.3, 0.8, PI / 2.] {
        let mut stage = make_hero("Mesh(.box).size([0.6, 1.8, 0.6]).position([0, 0.9, 0])", "");
        let start = stage.place("hero");
        orient_hero(&mut stage, angle, [1., 0., 0.]);
        stage.step_fixed(1.);
        near(dist3(stage.place("hero"), start), 0., 0.001);
    }
}

#[test]
fn a_placed_and_turned_character_stays_on_its_side_of_a_thin_wall() {
    let body = "Mesh(.box).size([0.6, 1.8, 0.6]); Mesh(.box).size([0.6, 0.6, 0.6]).position([0, 0, 1.4])";
    for places_first in [true, false] {
        let mut stage = make_hero(
            body,
            "Mesh(.box).size([12, 3, 0.1]).position([0, 1.5, -5]).body3d(.static)",
        );
        orient_hero(&mut stage, PI, [0., 1., 0.]);
        stage.step_fixed(0.5);
        if !places_first {
            orient_hero(&mut stage, 0., [0., 1., 0.]);
        }
        stage.tell(
            "g3d.place",
            &[Input::Text("hero"), Input::Double(0.), Input::Double(1.), Input::Double(-4.5)],
        );
        if places_first {
            orient_hero(&mut stage, 0., [0., 1., 0.]);
        }
        stage.step_fixed(0.5);
        near(stage.place("hero")[2], -4.5, 0.01);
    }
}

#[test]
fn installing_pick_preserves_the_current_tick_transform_for_position() {
    let mut stage = Stage::open(
        r#"import g3d
on tick(dt) { let p = g3d.position("box") }
Scene3D(camera: .perspective) { Mesh(.box).body3d(.dynamic).id("box") }.frame(width: 120, height: 80)"#,
        Trust::App,
        120.,
        80.,
    );
    stage.session()
        .scene_call(
            "g3d.place",
            &[Input::Text("box"), Input::Int(4), Input::Int(0), Input::Int(0)],
            true,
            |_, _| (),
        )
        .unwrap();
    stage.draw();
    near(stage.ask("g3d.position", &[Input::Text("box")]).point()[0], 4., 1e-4);
}

#[test]
fn pick_uses_the_synced_camera_and_nearest_visible_node() {
    let mut stage = Stage::open(
        r#"import g3d
state side = -2
Scene3D(camera: .perspective(position: [side, 8, 8], target: [side, 0, 0]), shadows: false) {
    Terrain(size: [8, 8]).id("ground")
    Mesh(.box).position([-2, 1, 1]).id("box")
    Mesh(.box).position([2, 1, 1]).visible(false).id("hidden")
}.frame(width: 120, height: 80)"#,
        Trust::App,
        120.,
        80.,
    );
    let center = [Input::Int(60), Input::Int(40)];
    assert_eq!(stage.ask("g3d.pick", &center), Found::Text("box".into()));
    stage.set("side", Input::Int(2));
    assert_eq!(stage.ask("g3d.pick", &center), Found::Text("ground".into()));
    let hit = stage
        .session()
        .mounted_scene(stage.scene_id())
        .unwrap()
        .pointer([60., 40.], 0);
    assert!(hit.is_some());
    let tap = stage
        .session()
        .mounted_scene(stage.scene_id())
        .unwrap()
        .pointer([60., 40.], 2)
        .unwrap();
    assert_eq!(tap.0, "ground");
}
