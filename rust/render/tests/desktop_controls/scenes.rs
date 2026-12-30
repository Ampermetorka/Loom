use crate::{
    desktop_input::{Host, Screen, at},
    pointer::surface,
};
use loom_raster_3d::math::transform;
use loom_render::scene_pictures::ScenePictures;
use loom_runtime::session::{Event, Input};
use loom_scene_3d::Camera;

struct Scene {
    screen: Screen,
    pictures: ScenePictures,
}

impl Scene {
    fn open(source: &str) -> Self {
        let mut scene = Self {
            screen: Screen::open(source, surface(400., 300.)),
            pictures: ScenePictures::default(),
        };
        scene.show();
        scene
    }

    fn show(&mut self) {
        self.screen.frame();
        let shown = self.screen.page.snapshot().unwrap();
        self.pictures.prepare_frame(&shown, 1., true).unwrap();
    }

    fn tell(&mut self, phase: u32, [x, y]: [f64; 2]) {
        let page = &mut self.screen.page;
        for (event, id, place) in page.scene_input(phase, at(x, y)).unwrap() {
            if event.is_empty() {
                continue;
            }
            let [x, y, z, _] = place.map(Input::Double);
            let event = Event::Handler(event, &[Input::Text(&id), x, y, z]);
            page.step(&[event], &[], self.screen.surface, &mut Host)
                .unwrap();
        }
        self.show();
    }

    fn hover(&mut self, place: [f64; 2]) {
        self.tell(3, place);
    }

    fn down(&mut self, [x, y]: [f64; 2]) {
        self.tell(0, [x, y]);
        self.screen.down(x, y);
        self.show();
    }

    fn drag(&mut self, [x, y]: [f64; 2]) {
        self.tell(1, [x, y]);
        self.screen.drag_to(x, y);
        self.show();
    }

    fn up(&mut self, [x, y]: [f64; 2]) {
        self.tell(2, [x, y]);
        self.screen.up(x, y);
        self.show();
    }

    fn click(&mut self, place: [f64; 2]) {
        self.down(place);
        self.up(place);
    }

    fn set(&mut self, name: &str, value: Input<'_>) {
        self.screen.set(name, value);
        self.show();
    }

    fn state(&self, name: &str) -> String {
        let session = self.screen.page.session();
        session.values().text(self.screen.value(name)).unwrap()
    }

    fn states<const N: usize>(&self, names: [&str; N]) -> [String; N] {
        names.map(|name| self.state(name))
    }
}

fn seen_from_above(x: f32, z: f32) -> [f64; 2] {
    let camera = Camera {
        position: [0., 10., 0.01],
        target: [0.; 3],
        ortho_size: Some(8.),
        ..Camera::default()
    };
    let clip = transform(camera.project([400., 300.]).matrix, [x, 0.5, z, 1.]);
    let [x, y] = [clip[0] / clip[3], clip[1] / clip[3]].map(f64::from);
    [(x + 1.) / 2. * 400., (1. - y) / 2. * 300.]
}

#[test]
fn a_control_above_a_scene_takes_the_click_and_a_label_lets_it_through() {
    let mut scene = Scene::open(
        r#"
state taps = 0
state presses = 0
state hudTaps = 0
on tap3d(id, x, y, z) { taps += 1 }
ZStack(alignment: .topLeading) {
    Scene3D(camera: .perspective(fov: 40, position: [0, 6, 8], target: [0, 0, 0]), shadows: false) {
        Mesh(.plane).size([20, 1, 20])
    }.frame(width: 400, height: 300)
    Button("Hit") { presses += 1 }.frame(width: 80, height: 40).offset(x: 20, y: 20)
    Text("HUD").frame(width: 80, height: 30).onTap { hudTaps += 1 }.offset(x: 300, y: 250)
    Text("label").frame(width: 80, height: 30).offset(x: 200, y: 20)
}.frame(width: 400, height: 300)
"#,
    );
    for (place, counts) in [
        ([60., 40.], ["1", "0", "0"]),
        ([340., 265.], ["1", "1", "0"]),
        ([240., 35.], ["1", "1", "1"]),
        ([200., 160.], ["1", "1", "2"]),
    ] {
        scene.click(place);
        assert_eq!(
            scene.states(["presses", "hudTaps", "taps"]),
            counts,
            "{place:?}"
        );
    }
}

#[test]
fn a_scene_is_tapped_on_the_release_and_never_by_a_drag() {
    let mut scene = Scene::open(
        r#"
state taps = 0
state drags = 0
state ends = 0
on tap3d(id, x, y, z) { taps += 1 }
Scene3D(camera: .perspective(fov: 40, position: [0, 6, 8], target: [0, 0, 0]), shadows: false) {
    Mesh(.plane).size([20, 1, 20]).id("ground")
}.onDrag { drags += 1
    if ended { ends += 1 } }.frame(width: 400, height: 300)
"#,
    );
    let place = [200., 180.];
    scene.down(place);
    assert_eq!(scene.state("taps"), "0");
    scene.drag([202., 181.]);
    scene.up([202., 181.]);
    assert_eq!(scene.states(["taps", "drags"]), ["1", "0"]);
    scene.down(place);
    scene.drag([230., 180.]);
    scene.drag([260., 190.]);
    scene.up([260., 190.]);
    assert_eq!(scene.states(["taps", "ends"]), ["1", "1"]);
    let drags: i64 = scene.state("drags").parse().unwrap();
    assert!(drags >= 2, "{drags}");
    scene.down(place);
    scene.drag([220., 180.]);
    scene.drag(place);
    scene.up(place);
    assert_eq!(scene.state("taps"), "1");
    scene.click(place);
    assert_eq!(scene.state("taps"), "2");
}

#[test]
fn the_hover_catches_up_after_a_drag_and_waits_while_the_page_pauses_it() {
    let mut scene = Scene::open(
        r#"
state seen = ""
state camX = 0.0
state paused = false
on hover3d(id, x, y, z) { seen = seen + "[" + id + "]" }
Scene3D(camera: .ortho(size: 8, position: [camX, 10, 0.01], target: [camX, 0, 0]), shadows: false) {
    Mesh(.plane).size([60, 1, 60]).hoverable(false)
    Mesh(.box).size([2, 1, 2]).position([-2, 0.5, 0]).id("a")
    Mesh(.box).size([2, 1, 2]).position([2, 0.5, 0]).id("b")
}.hoverPaused(paused).onDrag { camX = 0 - dx / 50 }.frame(width: 400, height: 300)
"#,
    );
    let [x, y] = seen_from_above(-2., 0.);
    scene.hover([x, y]);
    assert_eq!(scene.state("seen"), "[a]");
    scene.down([x, y]);
    for step in 1..=8 {
        scene.drag([x - f64::from(step) * 25., y]);
    }
    assert_ne!(scene.state("camX"), "0");
    assert_eq!(scene.state("seen"), "[a]");
    scene.up([x - 200., y]);
    assert_eq!(scene.state("seen"), "[a][b]");
    scene.set("paused", Input::Bool(true));
    scene.set("camX", Input::Double(0.));
    for _ in 0..5 {
        scene.hover([x, y]);
    }
    assert_eq!(scene.state("seen"), "[a][b]");
    scene.set("paused", Input::Bool(false));
    scene.screen.frame_at(1.);
    assert_eq!(scene.state("seen"), "[a][b][a]");
}

#[test]
fn the_hover_is_told_only_when_the_node_changes() {
    let mut scene = Scene::open(
        r#"
state seen = ""
on hover3d(id, x, y, z) { seen = seen + "[" + id + "]" }
ZStack(alignment: .topLeading) {
    Scene3D(camera: .ortho(size: 8, position: [0, 10, 0.01], target: [0, 0, 0]), shadows: false) {
        Mesh(.plane).size([20, 1, 20]).hoverable(false)
        Mesh(.box).size([2, 1, 2]).position([-2, 0.5, 0]).id("a")
        Mesh(.box).size([2, 1, 2]).position([2, 0.5, 0]).id("b")
        Group { Mesh(.box).size([1, 1, 1]).position([0, 0.5, 3]).id("ghost") }.hoverable(false)
    }.frame(width: 400, height: 300)
    Button("Menu") { }.frame(width: 120, height: 60).offset(x: 10, y: 230)
}.frame(width: 400, height: 300)
"#,
    );
    let (a, b) = (seen_from_above(-2., 0.), seen_from_above(2., 0.));
    let [x, y] = a;
    for (place, seen) in [
        (a, "[a]"),
        ([x + 3., y + 2.], "[a]"),
        ([x - 2., y + 1.], "[a]"),
        (b, "[a][b]"),
        (seen_from_above(-6., -3.), "[a][b][]"),
        (seen_from_above(0., 3.), "[a][b][]"),
        (a, "[a][b][][a]"),
        ([70., 260.], "[a][b][][a][]"),
        (a, "[a][b][][a][][a]"),
        ([-1e9; 2], "[a][b][][a][][a][]"),
    ] {
        scene.hover(place);
        assert_eq!(scene.state("seen"), seen, "{place:?}");
    }
}

#[test]
fn the_scene_under_the_pointer_handles_the_tap_and_leaves_before_the_next_enter() {
    let mut scene = Scene::open(
        r#"
state seen = ""
state taps = ""
on hover3d(id, x, y, z) { seen = seen + "[" + id + "]" }
on tap3d(id, x, y, z) { taps = taps + id }
HStack(spacing: 0) {
    Scene3D(camera: .ortho(size: 4, position: [0, 0, 10])) {
        Mesh(.box).size(2).id("left")
    }.frame(width: 200, height: 300)
    Scene3D(camera: .ortho(size: 4, position: [0, 0, 10])) {
        Mesh(.box).size(2).id("right")
    }.frame(width: 200, height: 300)
}
"#,
    );
    let left = [100., 150.];
    let right = [300., 150.];
    scene.hover(right);
    scene.down(right);
    scene.hover(left);
    assert_eq!(scene.state("seen"), "[right]");
    scene.up(right);
    assert_eq!(scene.state("taps"), "right");
    scene.hover(left);
    scene.click(left);
    assert_eq!(
        scene.states(["seen", "taps"]),
        ["[right][][left]", "rightleft"]
    );
}

#[test]
fn a_draggable_body_owns_the_drag_even_without_a_tap_handler() {
    let mut scene = Scene::open(
        r#"
state drags = 0
Scene3D(camera: .ortho(size: 4, position: [0, 0, 10]), gravity: [0, 0, 0]) {
    Mesh(.box).size(1).body3d(.dynamic, drag: true).id("cube")
}.onDrag { drags += 1 }.frame(width: 400, height: 300)
"#,
    );
    scene.down([200., 150.]);
    assert!(scene.screen.page.holds_scene());
    scene.drag([230., 150.]);
    scene.up([240., 150.]);
    assert!(!scene.screen.page.holds_scene());
    assert_eq!(scene.state("drags"), "0");
    scene.down([20., 20.]);
    assert!(!scene.screen.page.holds_scene());
    scene.drag([70., 30.]);
    scene.up([80., 30.]);
    assert_ne!(scene.state("drags"), "0");
}

#[test]
fn fields_pickers_and_physics_above_a_scene_keep_the_press() {
    for element in [
        r#"TextField("Name", text: $name)"#,
        r##"ColorPicker(color: "#2481cc")"##,
        "Physics { Circle().frame(width: 20, height: 20).body(.dynamic) }",
    ] {
        let mut scene = Scene::open(&format!(
            r#"
state name = ""
state taps = 0
on tap3d(id, x, y, z) {{ taps += 1 }}
ZStack {{
    Scene3D(camera: .ortho(size: 4, position: [0, 0, 10])) {{
        Mesh(.box).size(4).id("cube")
    }}.frame(width: 400, height: 300)
    {element}.frame(width: 160, height: 80)
}}
"#
        ));
        scene.down([200., 150.]);
        assert!(!scene.screen.page.holds_scene(), "{element}");
        scene.up([200., 150.]);
        assert_eq!(scene.state("taps"), "0", "{element}");
        scene.click([200., 90.]);
        assert_eq!(scene.state("taps"), "1", "{element}");
    }
}

#[test]
fn only_interactive_content_in_a_hittable_panel_keeps_the_press() {
    for (action, modifier, expected) in [
        ("", "", ["behind", "0", "behind"]),
        (".onTap { clicks += 1 }", "", ["", "1", ""]),
        (
            ".onTap { clicks += 1 }",
            ".hoverable(false)",
            ["behind", "0", "behind"],
        ),
    ] {
        let mut scene = Scene::open(&format!(
            r#"
state taps = ""
state seen = ""
state clicks = 0
on tap3d(id, x, y, z) {{ taps = taps + id }}
on hover3d(id, x, y, z) {{ seen = seen + id }}
Scene3D(camera: .ortho(size: 4, position: [0, 0, 10])) {{
    Mesh(.box).size(3).position([0, 0, -2]).id("behind")
    Panel3D(.texture, width: 2) {{
        Rect().frame(width: 60, height: 60){action}
    }}.frame(width: 100, height: 100){modifier}.id("panel")
}}.frame(width: 400, height: 300)
"#
        ));
        scene.hover([200., 150.]);
        scene.click([200., 150.]);
        assert_eq!(
            scene.states(["taps", "clicks", "seen"]),
            expected,
            "{action} {modifier}"
        );
    }
}

fn panel_scene(source: &str) -> Scene {
    let mut scene = Scene {
        screen: Screen::open(source, surface(400., 300.)),
        pictures: ScenePictures::default(),
    };
    scene.screen.frame();
    scene
}

#[test]
fn a_press_after_a_tick_reaches_the_back_panel_only_through_clear_pixels() {
    for (open, close) in [("", ""), ("Group {", "}")] {
        let mut scene = panel_scene(&format!(
            r#"
state clicks = 0
Scene3D(camera: .ortho(size: 4, position: [0, 0, 10])) {{
    {open}
    Panel3D(.texture, width: 2) {{
        Rect()
    }}.frame(width: 100, height: 100).position([0, 0, 1]).id("cover")
    {close}
    Panel3D(.texture, width: 2) {{
        Button("Back") {{ clicks += 1 }}.frame(width: 100, height: 100)
    }}.frame(width: 100, height: 100)
}}.frame(width: 400, height: 300)
"#
        ));
        let cover = scene.screen.page.named_instance("cover").unwrap() as usize;
        let shown = scene.screen.page.snapshot().unwrap();
        let mut pixels = vec![255; 100 * 100 * 4];
        for row in pixels.chunks_exact_mut(400) {
            row[..200].fill(0);
        }
        let mask = loom_raster_3d::Texture::new(100, 100, pixels).unwrap();
        let button = loom_raster_3d::Texture::new(100, 100, vec![255; 40000]).unwrap();
        scene
            .pictures
            .prepare_panels(&shown, 1., true, |id, _| {
                Ok(Some(if id == cover {
                    mask.clone()
                } else {
                    button.clone()
                }))
            })
            .unwrap();
        scene.screen.frame_at(0.1);
        scene.screen.click(240., 150.);
        assert_eq!(scene.state("clicks"), "0", "{open}");
        scene.screen.click(160., 150.);
        assert_eq!(scene.state("clicks"), "1", "{open}");
    }
}

#[test]
fn the_button_takes_the_press_only_where_it_is_in_front() {
    let mut results = Vec::new();
    for (cover, button) in [("0, 0, 0", "0.8, 0, 0.01"), ("0.8, 0, 0.01", "0, 0, 0")] {
        let mut scene = panel_scene(&format!(
            r#"
state clicks = 0
Scene3D(camera: .ortho(size: 4, position: [0, 0, 10])) {{
    Panel3D(.texture, width: 2) {{
        Rect()
    }}.frame(width: 100, height: 100).position([{cover}]).id("cover").material(.unlit)
    Panel3D(.texture, width: 2) {{
        Button("Press") {{ clicks += 1 }}.frame(width: 100, height: 100)
    }}.frame(width: 100, height: 100).position([{button}]).material(.unlit)
}}.frame(width: 400, height: 300)
"#
        ));
        let cover = scene.screen.page.named_instance("cover").unwrap() as usize;
        let shown = scene.screen.page.snapshot().unwrap();
        scene
            .pictures
            .prepare_panels(&shown, 1., true, |id, _| {
                let rgba = if id == cover {
                    [255; 4]
                } else {
                    [0, 255, 0, 255]
                };
                Ok(Some(
                    loom_raster_3d::Texture::new(100, 100, rgba.repeat(10000)).unwrap(),
                ))
            })
            .unwrap();
        let image = &scene.pictures.images()[0];
        let pixel = 4 * (150 * image.width + 240);
        let color = image.pixels[pixel..pixel + 4].to_vec();
        scene.screen.frame_at(0.1);
        scene.screen.click(240., 150.);
        results.push((color, scene.state("clicks")));
    }
    assert_eq!(
        results,
        [
            (vec![0, 255, 0, 255], "1".into()),
            (vec![255; 4], "0".into())
        ]
    );
}

#[test]
fn the_first_scene_in_the_current_tree_owns_the_panel() {
    let view = |name| {
        format!(
            r#"
Scene3D(camera: .ortho(size: 4, position: [0, 0, 10]), background: .clear) {{
    Panel3D(.texture, width: 2) {{ Rect() }}.frame(width: 100, height: 100).id("{name}")
}}.frame(width: 400, height: 150)
"#
        )
    };
    let mut scene = panel_scene(&format!(
        "state show = false\nVStack(spacing: 0) {{ if show {{ {} }} {} }}",
        view("top"),
        view("bottom")
    ));
    for show in [false, true, false] {
        scene.screen.set("show", Input::Bool(show));
        scene.screen.frame();
        let owner = if show { "top" } else { "bottom" };
        let expected = scene.screen.page.named_instance(owner).unwrap() as usize;
        let shown = scene.screen.page.snapshot().unwrap();
        let mut calls = Vec::new();
        scene
            .pictures
            .prepare_panels(&shown, 1., true, |id, _| {
                calls.push(id);
                Ok(Some(
                    loom_raster_3d::Texture::new(100, 100, vec![255; 40000]).unwrap(),
                ))
            })
            .unwrap();
        let alpha: Vec<_> = scene
            .pictures
            .images()
            .iter()
            .map(|i| i.pixels[4 * (i.height / 2 * i.width + i.width / 2) + 3])
            .collect();
        assert_eq!(calls, [expected]);
        assert_eq!(alpha, if show { vec![255, 0] } else { vec![255] });
    }
}

#[test]
fn hover_follows_a_moving_camera_without_another_pointer_event() {
    let mut scene = Scene::open(
        r#"
state seen = ""
state shift = 0
on hover3d(id, x, y, z) { seen = seen + "[" + id + "]" }
Scene3D(camera: .ortho(size: 4, position: [shift, 0, 10], target: [shift, 0, 0])) {
    Mesh(.box).size(1).id("a")
    Mesh(.box).size(1).position([2, 0, 0]).id("b")
}.frame(width: 400, height: 300)
"#,
    );
    scene.hover([200., 150.]);
    assert_eq!(scene.state("seen"), "[a]");
    scene.set("shift", Input::Int(2));
    scene.screen.frame_at(0.1);
    scene.screen.frame_at(0.2);
    assert_eq!(scene.state("seen"), "[a][b]");
}

#[test]
fn an_empty_corner_of_the_top_scene_does_not_pick_the_scene_behind_it() {
    let mut scene = Scene::open(
        r#"
state taps = ""
state seen = ""
on tap3d(id, x, y, z) { taps = taps + "[" + id + "]" }
on hover3d(id, x, y, z) { seen = seen + "[" + id + "]" }
ZStack(alignment: .topLeading) {
    Scene3D(camera: .ortho(size: 4, position: [0, 0, 10])) {
        Mesh(.box).size([7, 5, 1]).id("barn")
    }.frame(width: 400, height: 300)
    Scene3D(camera: .ortho(size: 2, position: [0, 0, 5])) {
        Mesh(.box).size(1).id("tool")
    }.frame(width: 120, height: 120).offset(x: 260, y: 160)
}.frame(width: 400, height: 300)
"#,
    );
    scene.click([320., 220.]);
    assert_eq!(scene.state("taps"), "[tool]");
    scene.click([200., 150.]);
    scene.click([266., 166.]);
    assert_eq!(scene.state("taps"), "[tool][barn]");
    scene.hover([320., 220.]);
    scene.hover([200., 150.]);
    scene.hover([320., 220.]);
    assert_eq!(scene.state("seen"), "[tool][][barn][][tool]");
}

#[test]
fn pointer_changes_carry_the_panel_transform_once() {
    use loom_runtime::controls::{
        actions::Tap,
        batch::{Change, Input as Touch, TimedInput},
        wheel::Phase,
    };
    let mut scene = panel_scene(
        r#"
Scene3D(camera: .ortho(size: 4, position: [0, 0, 10])) {
    Panel3D(.texture, width: 2) {
        Button("Press") { }.frame(width: 60, height: 60)
    }.frame(width: 100, height: 100).position([0.4, 0, 0]).id("card")
}.frame(width: 400, height: 300)
"#,
    );
    let screen = &mut scene.screen;
    let card = screen.page.named_instance("card").unwrap() as usize;
    let shown = screen.page.snapshot().unwrap();
    let expected = shown.session.instances()[card].identity.0;
    scene
        .pictures
        .prepare_panels(&shown, 1., true, |_, _| {
            Ok(Some(
                loom_raster_3d::Texture::new(100, 100, vec![255; 40000]).unwrap(),
            ))
        })
        .unwrap();
    let point = at(230., 150.);
    for event in [
        Touch::Hover {
            point,
            leave_local: None,
            content_changed: false,
        },
        Touch::ClickPress { point, clicks: 1 },
        Touch::MovePress {
            point,
            threshold: 3.,
        },
        Touch::Release {
            point,
            window_local: None,
            cancelled: false,
        },
        Touch::Wheel {
            point,
            dx: 0.,
            dy: 1.,
            phase: Phase::None,
            momentum: Phase::None,
            precise: true,
            modifiers: 0,
            inverted: false,
        },
        Touch::Hover {
            point: at(1., 1.),
            leave_local: None,
            content_changed: false,
        },
    ] {
        let (_, changes) = screen
            .page
            .step_inputs(
                &[],
                &[TimedInput { time: 0., event }],
                screen.surface,
                &mut Host,
                |_, _, _| Tap::default(),
            )
            .unwrap();
        let mut places = changes.iter().filter_map(|change| match change {
            Change::PanelPlacement {
                identity,
                transform,
            } => Some((*identity, *transform)),
            _ => None,
        });
        if !matches!(event, Touch::Hover { point: p, .. } if p != point) {
            let (id, matrix) = places
                .next()
                .unwrap_or_else(|| panic!("{event:?} {changes:?}"));
            assert_eq!(id, expected);
            for (value, want) in matrix.into_iter().zip([1.5, 0., 0., 1.5, 180., 100.]) {
                assert!((value - want).abs() < 1e-4, "{event:?} {matrix:?}");
            }
        }
        assert!(places.next().is_none(), "{event:?}");
    }
}

#[test]
fn the_first_wheel_hit_finds_the_front_panel() {
    let source = r#"
Scene3D(camera: .ortho(size: 4, position: [0, 0, 10])) {
    Panel3D(.texture, width: 2) {
        ScrollView { Rect().frame(width: 100, height: 400) }.frame(width: 100, height: 100).id("front")
    }.frame(width: 100, height: 100).position([0, 0, 1])
    Panel3D(.texture, width: 2) {
        ScrollView { Rect().frame(width: 100, height: 400) }.frame(width: 100, height: 100).id("back")
    }.frame(width: 100, height: 100).position([0, 0, 0])
}.frame(width: 100, height: 100)
"#;
    let results = [(100., 100.), (400., 300.)].map(|(width, height)| {
        let mut screen = Screen::open(source, surface(width, height));
        screen.frame();
        let mut pictures = ScenePictures::default();
        pictures
            .prepare_frame(&screen.page.snapshot().unwrap(), 1., true)
            .unwrap();
        let center = at(width / 2., height / 2.);
        let hit = screen
            .page
            .wheel_hit(Some(center), false, true, None)
            .unwrap();
        (hit, screen.page.named_instance("front").unwrap())
    });
    assert_eq!(results.map(|(hit, _)| hit), results.map(|(_, id)| Some(id)));
}

fn framed_panels(source: &str) -> Scene {
    let mut scene = Scene {
        screen: Screen::open(source, surface(200., 200.)),
        pictures: ScenePictures::default(),
    };
    scene.show();
    scene
}

#[test]
fn the_first_frame_and_tab_position_a_panel_before_any_hit() {
    let mut scene = framed_panels(
        r#"
state x = 0.6
Scene3D(camera: .ortho(size: 4, position: [0, 0, 10])) {
    Panel3D(.texture, width: 2) {
        Button("Focus") { }.frame(width: 40, height: 40).id("focus")
    }.frame(width: 100, height: 100).position([x, 0, 0])
}.frame(width: 200, height: 200)
"#,
    );
    let page = &mut scene.screen.page;
    let first = page.panel_placements(&mut vec![]).unwrap();
    let &[(id, matrix)] = first.as_slice() else {
        panic!("{first:?}");
    };
    assert!((matrix[4] + 50. - 130.).abs() < 1e-5);
    assert!((matrix[5] + 50. - 100.).abs() < 1e-5);
    assert_eq!(
        page.tab_stop(None, true).unwrap(),
        page.named_instance("focus")
    );
    scene.show();
    assert!(
        scene
            .screen
            .page
            .panel_placements(&mut vec![])
            .unwrap()
            .is_empty()
    );
    scene.set("x", Input::Double(-0.6));
    let moved = scene.screen.page.panel_placements(&mut vec![]).unwrap();
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0].0, id);
    assert!((moved[0].1[4] + 50. - 70.).abs() < 1e-5);
}

#[test]
fn moving_another_panel_preserves_the_hover_and_wheel_projections() {
    use loom_runtime::controls::{
        actions::Tap,
        batch::{Change, Input as Touch, TimedInput},
    };
    let mut scene = framed_panels(
        r#"
state x = -2.0
Scene3D(camera: .perspective(fov: 50, position: [2, 2, 5], target: [0, 0, 0])) {
    Panel3D(.texture, width: 2) {
        Button("Focus") { }.frame(width: 40, height: 40).id("focus")
    }.frame(width: 100, height: 100).rotation([0, 30, 0]).id("card")
    Panel3D(.texture, width: 0.5) {
        Rect()
    }.frame(width: 50, height: 50).position([x, 0, 0])
}.frame(width: 200, height: 200)
"#,
    );
    let page = &mut scene.screen.page;
    let first = page.panel_placements(&mut vec![]).unwrap();
    assert_eq!(first.len(), 2);
    let card = page.named_instance("card").unwrap() as usize;
    let id = page.session().instances()[card].identity.0;
    let focus = page.named_instance("focus").unwrap();
    let point = at(112., 112.);
    let local = page
        .hits_at(point)
        .unwrap()
        .into_iter()
        .find(|hit| hit.instance == focus)
        .unwrap()
        .point;
    let event = Touch::Hover {
        point,
        leave_local: None,
        content_changed: false,
    };
    let (_, changes) = page
        .step_inputs(
            &[],
            &[TimedInput { time: 0., event }],
            scene.screen.surface,
            &mut Host,
            |_, _, _| Tap::default(),
        )
        .unwrap();
    let hover = changes
        .iter()
        .find_map(|change| match change {
            Change::PanelPlacement {
                identity,
                transform,
            } if *identity == id => Some(*transform),
            _ => None,
        })
        .unwrap();
    let [a, b, c, d, tx, ty] = hover;
    let (x, y) = (local.x - 20., local.y - 20.);
    assert!((50. + a * x + c * y + tx - point.x).abs() < 1e-4);
    assert!((50. + b * x + d * y + ty - point.y).abs() < 1e-4);
    scene.show();
    assert!(
        scene
            .screen
            .page
            .panel_placements(&mut vec![])
            .unwrap()
            .is_empty()
    );
    scene.set("x", Input::Double(-1.6));
    let changed = scene.screen.page.panel_placements(&mut vec![]).unwrap();
    assert_eq!(changed.len(), 1, "{changed:?}");
    assert_ne!(changed[0].0, id);
    let mut wheel = vec![(id, hover)];
    scene.set("x", Input::Double(-2.));
    let updates = scene.screen.page.panel_placements(&mut wheel).unwrap();
    assert!(wheel.is_empty());
    assert_eq!(
        updates,
        [(id, hover), *first.iter().find(|p| p.0 != id).unwrap()]
    );
    scene.set("x", Input::Double(-1.6));
    let other = changed[0].0;
    let mut wheel = vec![(other, hover)];
    let updates = scene.screen.page.panel_placements(&mut wheel).unwrap();
    assert_eq!(updates, [(other, hover)]);
    assert!(
        scene
            .screen
            .page
            .panel_placements(&mut wheel)
            .unwrap()
            .is_empty()
    );
}
