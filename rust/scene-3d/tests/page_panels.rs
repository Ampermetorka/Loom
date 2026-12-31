#![forbid(unsafe_code)]
#[path = "page_panels/input_rates.rs"]
mod input_rates;

use loom_compiler::{Options, libraries::Libraries};
use loom_raster_3d::math::transform;
use loom_runtime::{
    access::AccessHost,
    controls::Point,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
        style::key::PANEL3D,
    },
    model::{self, SlotId, Value},
    page::{Page, Surface},
    session::{Event, Input},
};
use loom_scene_3d::{DocumentScene, Frame, Matrix, NoPhysics, PanelView, Placed, Rest, Trust};

struct Host;
impl AccessHost for Host {}
impl TextHost for Host {
    fn text(&mut self, item: TextItem<'_>, _: f64) -> TextAnswer {
        let width = item.text.chars().count() as f64 * 8.;
        TextAnswer {
            size: Size { width, height: 16. },
            reusable: true,
        }
    }
    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

struct Shown {
    page: Page<'static>,
    scene: DocumentScene,
    size: [f32; 2],
}

impl Shown {
    fn open(source: &str, trust: Trust, [width, height]: [f64; 2]) -> Self {
        let options = Options {
            trust: loom_compiler::Trust::App,
            prelude: None,
            libraries: &Libraries::standard(),
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        let bytes = loom_compiler::compile(source, &options)
            .unwrap()
            .document
            .encoded()
            .unwrap();
        let surface = Surface {
            viewport: Size { width, height },
            ..Surface::default()
        };
        let page_trust = match trust {
            Trust::Untrusted => model::Trust::Untrusted,
            Trust::User => model::Trust::User,
            Trust::App => model::Trust::App,
        };
        Self {
            page: Page::open_owned(&bytes, page_trust, &[], &[], surface, &mut Host).unwrap(),
            scene: DocumentScene::new(trust),
            size: [width as f32, height as f32],
        }
    }

    fn set(&mut self, name: &str, value: Input<'_>) {
        let session = self.page.session();
        let slot = session
            .document()
            .slots
            .iter()
            .position(|slot| session.values().string(slot.name) == Ok(name))
            .unwrap();
        let surface = Surface {
            viewport: Size {
                width: self.size[0].into(),
                height: self.size[1].into(),
            },
            ..Surface::default()
        };
        self.page
            .step(
                &[Event::Set(SlotId(slot as u32), value)],
                &[],
                surface,
                &mut Host,
            )
            .unwrap();
    }

    fn see<T>(&mut self, look: impl FnOnce(&Sight<'_>) -> T) -> T {
        let view = self.page.snapshot().unwrap();
        let root = DocumentScene::containers(view.session, 0, None, 1)[0];
        let frame = self
            .scene
            .frame(&view, root, 0., self.size, &mut NoPhysics, &mut Rest)
            .unwrap();
        look(&Sight {
            page: &self.page,
            frame,
            size: self.size,
        })
    }
}

struct Sight<'a> {
    page: &'a Page<'static>,
    frame: Frame<'a>,
    size: [f32; 2],
}

impl Sight<'_> {
    fn named(&self, name: &str) -> &Placed {
        let at = self.page.named_instance(name).unwrap() as usize;
        let key = self.page.session().instances()[at].identity.0;
        let id = self.frame.snapshot.authored(key).unwrap();
        self.frame.snapshot.get(id).unwrap()
    }

    fn panel(&self, text: &str) -> &PanelView {
        let session = self.page.session();
        let items = session.instances();
        let has = |at: usize, accepts: &dyn Fn(u16, Value) -> bool| {
            let properties = items[at].properties.slice(session.properties()).unwrap();
            properties.iter().any(|p| accepts(p.key, p.value))
        };
        let shows = |key, value| key == 0 && session.values().text(value).unwrap() == text;
        let mut at = (0..items.len()).find(|&at| has(at, &shows)).unwrap();
        while !has(at, &|key, value| key == PANEL3D && value != Value::Null) {
            at = items[at].parent.unwrap() as usize;
        }
        self.frame
            .panels
            .iter()
            .find(|panel| panel.element == at)
            .unwrap()
    }

    fn world(&self, panel: &PanelView) -> Matrix {
        self.frame.snapshot.get(panel.id).unwrap().world
    }

    fn screen(&self, [x, y, z]: [f32; 3]) -> [f32; 2] {
        let [x, y, _, w] = transform(self.frame.projection.matrix, [x, y, z, 1.]);
        [
            (x / w + 1.) / 2. * self.size[0],
            (1. - y / w) / 2. * self.size[1],
        ]
    }

    fn pick(&self, origin: [f32; 3]) -> Option<String> {
        let snapshot = &self.frame.snapshot;
        let (id, _) = snapshot.pick(origin, [0., -1., 0.], |_| true)?;
        let key = snapshot.key(id).unwrap();
        let session = self.page.session();
        let at = session
            .instances()
            .iter()
            .position(|item| item.identity.0 == key)
            .unwrap();
        Some(
            ["always", "ball", "deep"]
                .into_iter()
                .find(|name| self.page.named_instance(name) == Some(at as u32))
                .unwrap()
                .to_owned(),
        )
    }
}

fn shown_at(panel: &PanelView, [x, y]: [f64; 2]) -> [f32; 2] {
    let [left, top, width, height] = panel.frame;
    let local = [(x - width / 2.) as f32, (y - height / 2.) as f32, 0., 1.];
    let [x, y, _, w] = transform(panel.placement.matrix, local);
    [
        (left + width / 2.) as f32 + x / w,
        (top + height / 2.) as f32 + y / w,
    ]
}

fn near(found: f32, expected: f32, accuracy: f32) {
    assert!(
        (found - expected).abs() <= accuracy,
        "{found} is not {expected} ± {accuracy}"
    );
}

const WALKING: &str = r#"
state x = 0.0
state bubble = false
Scene3D(camera: .perspective(fov: 40, position: [0, 6, 12], target: [0, 0, 0]), shadows: false) {
    Light(.ambient, intensity: 0.6)
    Mesh(.plane).size([20, 1, 20])
    Mesh(.box).size(0.4).position([x, 1.7, 0]).id("marker")
    Panel3D(.layers, width: 2, depth: .front) {
        VStack(spacing: 1) {
            if bubble { Text("wan!").padding(4) }
            Text("REDO").padding(4)
        }
    }.position([x, 1.7, 0])
    Panel3D(.texture, width: 2) { Text("TEX").padding(4) }.position([x, 3, 1])
    Group {
        Panel3D(.layers, width: 2) { Text("NESTED").padding(4) }.position([x, 0, 0])
    }.position([0, 2, -1])
}.frame(width: 400, height: 300)
"#;

#[test]
fn a_panel_follows_its_position_every_update() {
    let mut page = Shown::open(WALKING, Trust::App, [400., 300.]);
    page.see(|_| ());
    for step in 1..=6 {
        let x = f64::from(step) * 0.75;
        page.set("x", Input::Double(x));
        if step == 3 {
            page.set("bubble", Input::Bool(true));
        }
        page.see(|sight| {
            for place in ["REDO", "TEX", "NESTED"].map(|text| sight.world(sight.panel(text))) {
                near(place[3][0], x as f32, 1e-4);
            }
            near(sight.world(sight.panel("NESTED"))[3][1], 2., 1e-4);
            near(sight.named("marker").world[3][0], x as f32, 1e-4);
        });
    }
}

#[test]
fn a_panel_is_projected_at_its_node() {
    let mut page = Shown::open(WALKING, Trust::App, [400., 300.]);
    page.see(|_| ());
    page.set("x", Input::Double(2.5));
    page.see(|sight| {
        let panel = sight.panel("REDO");
        let [_, _, width, height] = panel.frame;
        let centre = shown_at(panel, [width / 2., height / 2.]);
        let expected = sight.screen([2.5, 1.7, 0.]);
        near(centre[0], expected[0], 0.5);
        near(centre[1], expected[1], 0.5);
    });
}

#[test]
fn an_invisible_group_hides_everything_in_it() {
    let source = r#"
state shown = false
state fade = 0.0
Scene3D(camera: .perspective(fov: 40, position: [0, 6, 12], target: [0, 0, 0]), shadows: false) {
    Light(.ambient, intensity: 0.6)
    Mesh(.box).position([-3, 0.5, 0]).id("always")
    Group {
        Mesh(.sphere).position([0, 0.5, 0]).id("ball")
        Group {
            Mesh(.box).position([2, 0.5, 0]).id("deep")
            Light(.point, intensity: 2).position([2, 2, 0]).id("lamp")
        }
        Panel3D(.layers, width: 2) { Text("HIDDEN").padding(4) }.position([0, 2, 0])
        Panel3D(.texture, width: 2) { Text("HIDDENTEX").padding(4) }.position([0, 3, 0])
    }.visible(shown).id("group")
}.frame(width: 400, height: 300)
"#;
    let mut page = Shown::open(source, Trust::App, [400., 300.]);
    for shown in [false, true, false] {
        page.set("shown", Input::Bool(shown));
        page.see(|sight| {
            assert!(sight.named("always").bounds.is_some());
            for name in ["ball", "deep"] {
                assert_eq!(sight.named(name).bounds.is_some(), shown, "{name}");
            }
            assert_eq!(sight.named("lamp").shown, shown);
            assert_eq!(sight.frame.light.points.len(), usize::from(shown));
            let ball = sight.pick([0., 5., 0.]);
            assert_eq!(ball.as_deref(), shown.then_some("ball"));
            let deep = sight.pick([2., 5., 0.]);
            assert_eq!(deep.as_deref(), shown.then_some("deep"));
            for text in ["HIDDEN", "HIDDENTEX"] {
                let panel = sight.panel(text);
                let placed = sight.frame.snapshot.get(panel.id).unwrap();
                assert_eq!(placed.shown, shown, "{text}");
                assert_eq!(panel.placement.visible, shown, "{text}");
                assert_eq!(panel.placement.hittable(), shown, "{text}");
            }
        });
    }
}

const FARM: &str = r##"
import p2d
state mode = "terminal"
state signs = ["a"]
state paused = false
VStack {
    if mode == "farm" {
        Scene3D(camera: .perspective(fov: 40, position: [0, 4, 9], target: [0, 0, 0]), background: "#00000000", shadows: false, paused: paused) {
            Light(.ambient, intensity: 0.6)
            Mesh(.plane).size([12, 1, 12]).color("#4a7a3a")
            for s in signs key s {
                Group {
                    Panel3D(.layers, width: 2, depth: .front) {
                        Text("plot " + s).font(size: 14).monospaced().frame(width: 120, height: 30)
                    }.frame(width: 120, height: 30)
                }.position([signs[0] == s ? -2 : 2, 1, 0]).rotation([0, 20, 0]).id("sign-" + s)
            }
        }.frame(width: 600, height: 300)
    }
    Physics(gravity: [0, 600]) { Rectangle().frame(width: 10, height: 10).body(.dynamic).id("piece") }.frame(width: 600, height: 100)
}
"##;

#[test]
fn panels_of_a_plugin_page_are_placed_even_while_the_clock_of_the_scene_stands() {
    let mut page = Shown::open(FARM, Trust::User, [600., 400.]);
    page.size = [600., 300.];
    page.set("mode", Input::Text("farm"));
    page.see(|sight| {
        assert_eq!(sight.frame.panels.len(), 1);
        assert_ne!(sight.panel("plot a").placement.matrix[0][3], 0.);
    });
    page.set("paused", Input::Bool(true));
    page.set("signs", Input::List(&[Input::Text("a"), Input::Text("b")]));
    page.see(|sight| {
        assert_eq!(sight.frame.panels.len(), 2);
        assert_ne!(sight.panel("plot b").placement.matrix[0][3], 0.);
    });
    assert!(page.scene.driver.paused);
}

const SETTINGS: &str = r##"
state on = false
state taps = 0
state near = false
Scene3D(camera: .perspective(fov: 45, position: [0, 2, 8], target: [0, 1, 0]), background: "#1d2433") {
    Light(.ambient, intensity: 0.5)
    Mesh(.plane).size([20, 1, 20]).color("#3a4660")
    Mesh(.box).size([1, 1, 1]).position([2.5, 0.5, -1]).id("cube")
    if near { Mesh(.box).size([4, 4, 0.2]).position([-0.5, 1, 3]).id("wall") }
    Panel3D(width: 3) {
        VStack(spacing: 10) {
            Toggle(isOn: $on).id("switch")
            Button("Tap") { taps += 1 }.id("button")
        }.padding(16).frame(width: 240).background("#ffffff").cornerRadius(14)
    }.position([-0.5, 1.2, 0]).rotation([0, 25, 0]).id("card")
}.frame(width: 400, height: 400)
"##;

#[test]
fn a_panel_is_laid_out_like_a_view_and_its_corner_lands_where_the_camera_projects_it() {
    let mut page = Shown::open(SETTINGS, Trust::App, [400., 400.]);
    page.see(|sight| {
        let [card] = sight.frame.panels else { panic!() };
        let [_, _, width, height] = card.frame;
        near(width as f32, 240., 0.5);
        assert!(height > 60., "{height}");
        assert_ne!(card.placement.matrix[0][3], 0.);
        let world = sight.world(card);
        let centre = shown_at(card, [width / 2., height / 2.]);
        let expected = sight.screen([world[3][0], world[3][1], world[3][2]]);
        near(centre[0], expected[0], 0.5);
        near(centre[1], expected[1], 0.5);
        let unit = 3. / width as f32;
        let half = [width as f32 / 2. * unit, height as f32 / 2. * unit];
        let [x, y, z, _] = transform(world, [half[0], half[1], 0., 1.]);
        let corner = shown_at(card, [width, 0.]);
        let expected = sight.screen([x, y, z]);
        near(corner[0], expected[0], 0.5);
        near(corner[1], expected[1], 0.5);
    });
}

#[test]
fn a_tap_reaches_a_button_through_the_projection_of_its_panel() {
    let mut page = Shown::open(SETTINGS, Trust::App, [400., 400.]);
    let button = page.page.named_instance("button").unwrap();
    let frame = page.page.control_frame(button).unwrap();
    let place = |page: &mut Shown| {
        page.see(|sight| {
            let [card] = sight.frame.panels else { panic!() };
            let [left, top, ..] = card.frame;
            let local = [
                frame.x - left + frame.width / 2.,
                frame.y - top + frame.height / 2.,
            ];
            let [x, y] = shown_at(card, local).map(f64::from);
            let corner = card.hit([395., 395.]);
            assert!(corner.is_none(), "{corner:?}");
            let m = card.placement.matrix.map(|row| row.map(f64::from));
            let pose = [0, 1, 3].map(|i| [m[i][0], m[i][1], m[i][3]]);
            (
                [x, y],
                (card.element as u32, pose.concat().try_into().unwrap()),
                card.placement.behind,
                card.hit([x, y]).map(|(found, _)| {
                    let [dx, dy] = [found[0] - local[0], found[1] - local[1]];
                    dx.hypot(dy)
                }),
            )
        })
    };
    let ([x, y], pose, behind, off) = place(&mut page);
    assert!(!behind);
    assert!(off.unwrap() < 0.01, "{off:?}");
    let hits = page
        .page
        .transformed_hits_at(Point { x, y }, &[pose])
        .unwrap();
    let hits: Vec<_> = hits.iter().map(|hit| hit.instance).collect();
    let switch = page.page.named_instance("switch").unwrap();
    assert!(
        hits.contains(&button) && !hits.contains(&switch),
        "{hits:?}"
    );
    let outside = page
        .page
        .transformed_hits_at(Point { x: 395., y: 395. }, &[pose])
        .unwrap();
    assert!(
        outside
            .iter()
            .all(|hit| ![button, switch].contains(&hit.instance))
    );
    page.set("near", Input::Bool(true));
    let (_, _, behind, off) = place(&mut page);
    assert!(behind);
    assert_eq!(off, None);
}

fn hall(inner_size: f32, double_sided: bool, faces_in: bool) -> loom_scene_3d::ModelAsset<'static> {
    use loom_model_payload::{Material, Mesh, Model, Words};
    let words = |values: Vec<u32>| {
        let bytes: Vec<_> = values.into_iter().map(u32::to_le_bytes).collect();
        Words::from_little_endian_words(bytes.leak())
    };
    let floats = |values: Vec<f32>| words(values.into_iter().map(f32::to_bits).collect());
    let w = inner_size / 2.;
    let ends = [-w, w]
        .map(|z| [[-w, -w, z], [w, -w, z], [w, w, z], [-w, w, z]])
        .concat()
        .concat();
    let mut indices = vec![0, 1, 2, 0, 2, 3, 4, 6, 5, 4, 7, 6];
    if !faces_in {
        indices.reverse();
    }
    let material = Material {
        surface: Default::default(),
        normal: None,
        finish: None,
        name: "wall",
        color: [1., 0., 0., 1.],
        metalness: 0.,
        roughness: 1.,
        texture: -1,
        lighting: 4,
        double_sided,
    };
    let mesh = Mesh {
        colors: &[],
        targets: Vec::new(),
        morph_weights: words(Vec::new()),
        name: "wall",
        joint_indices: &[],
        joint_weights: words(Vec::new()),
        cards: words(Vec::new()),
        positions: floats(ends),
        normals: floats([0., 0., 1.].repeat(8)),
        texcoords: floats(vec![0.5; 16]),
        material: 0,
        indices: words(indices),
    };
    let model = Model::rigged(
        vec![material],
        Vec::new(),
        vec![mesh],
        Vec::new(),
        Vec::new(),
    );
    loom_scene_3d::ModelAsset::prepare(Box::leak(Box::new(model)), loom_scene_3d::Trust::App)
        .unwrap()
}

fn inside(nodes: &str) -> Shown {
    let source = format!(
        "Scene3D(camera: .perspective(fov: 45, position: [0, 0, 4], target: [0, 0, 0]), shadows: false, linear: true) {{\nLight(.ambient, intensity: 1)\n{nodes}\n}}.frame(width: 400, height: 400)"
    );
    let mut shown = Shown::open(&source, Trust::App, [400., 400.]);
    for (name, size, double_sided, faces_in) in [
        ("hall", 10., false, true),
        ("shell", 10., false, false),
        ("glasshouse", 10., true, false),
        ("palace", 30., false, true),
    ] {
        shown
            .scene
            .model_asset(name, Some(hall(size, double_sided, faces_in)))
            .unwrap();
    }
    shown
}

#[test]
fn a_tap_from_inside_a_node_names_what_the_picture_shows() {
    let hall = r#"Model("hall").id("hall")"#;
    let shell = r#"Model("shell").id("shell")"#;
    let glasshouse = r#"Model("glasshouse").id("glasshouse")"#;
    let palace = r#"Model("palace").id("palace")"#;
    let crate_box = r#"Mesh(.box).size([20, 20, 20]).id("crate")"#;
    let lamp = r##"Mesh(.box).color("#00ff00").id("lamp")"##;
    let tree = r##"Mesh(.box).size([2, 2, 2]).color("#00ff00").position([0, 0, -8]).id("tree")"##;
    let edge = r#"Mesh(.box).size([2, 2, 2]).position([0, 0, 3]).id("edge")"#;
    let mirrored = r#"Model("hall").scale([-1, 1, 1]).id("mirrored")"#;
    let middle = |shown: &mut Shown| {
        shown.see(|sight| {
            let mut renderer = loom_raster_3d::Renderer::default();
            let image = renderer.draw(sight.frame.picture, 100, 100).unwrap();
            <[u8; 4]>::try_from(&image.pixels[(50 * 100 + 50) * 4..][..4]).unwrap()
        })
    };
    let empty = middle(&mut inside(""));
    let mut wrong = Vec::new();
    for (nodes, expected) in [
        (vec![hall], "hall"),
        (vec![hall, lamp], "lamp"),
        (vec![hall, tree], "hall"),
        (vec![mirrored, tree], "mirrored"),
        (vec![glasshouse, tree], "glasshouse"),
        (vec![glasshouse, lamp], "lamp"),
        (vec![shell, tree], "tree"),
        (vec![shell, lamp], "lamp"),
        (vec![shell], ""),
        (vec![crate_box, tree], "tree"),
        (vec![crate_box, lamp], "lamp"),
        (vec![crate_box], ""),
        (vec![edge, lamp], "lamp"),
        (vec![edge], ""),
        (vec![palace, hall], "hall"),
        (vec![palace, shell], "palace"),
        (vec![crate_box, hall], "hall"),
        (vec![palace, hall, lamp], "lamp"),
    ] {
        for nodes in [nodes.clone(), nodes.into_iter().rev().collect()] {
            let mut shown = inside(&nodes.join("\n"));
            let pixel = middle(&mut shown);
            let is_drawn = pixel != empty;
            for hover in [false, true] {
                let named = shown
                    .scene
                    .pointer_hit([200., 200.], hover)
                    .map_or(String::new(), |hit| hit.0);
                if named != expected || is_drawn == expected.is_empty() {
                    wrong.push(format!(
                        "{nodes:?}, hover {hover}: {named:?}, not {expected:?}, pixel {pixel:?}"
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    let mut shown = inside(hall);
    shown.see(|_| ());
    let (_, [_, _, z]) = shown.scene.pointer_hit([200., 200.], false).unwrap();
    assert!((z + 5.).abs() < 0.002, "{z}");
}

#[test]
fn a_panel_seen_from_inside_a_node_is_behind_only_what_the_picture_shows() {
    let hall = r#"Model("hall")"#;
    let shell = r#"Model("shell")"#;
    let glasshouse = r#"Model("glasshouse")"#;
    let palace = r#"Model("palace")"#;
    let crate_box = "Mesh(.box).size([20, 20, 20])";
    let edge = "Mesh(.box).size([2, 2, 2]).position([0, 0, 3])";
    let board = "Mesh(.box).size([4, 4, 0.2]).position([0, 0, 2])";
    let mut wrong = Vec::new();
    for (nodes, z, expected) in [
        ("".to_owned(), 0, false),
        (hall.to_owned(), 0, false),
        (hall.to_owned(), -8, true),
        (glasshouse.to_owned(), 0, false),
        (glasshouse.to_owned(), -8, true),
        (shell.to_owned(), 0, false),
        (shell.to_owned(), -8, false),
        (crate_box.to_owned(), 0, false),
        (crate_box.to_owned(), -15, false),
        (edge.to_owned(), 0, false),
        (format!("{palace}\n{hall}"), 0, false),
        (format!("{palace}\n{hall}"), -8, true),
        (format!("{palace}\n{shell}"), -8, false),
        (format!("{hall}\n{board}"), 0, true),
        (format!("{crate_box}\n{board}"), 0, true),
    ] {
        let mut shown = inside(&format!(
            "{nodes}\nPanel3D(width: 3) {{ Button(\"Tap\") {{ }}.frame(width: 200, height: 100) }}.position([0, 0, {z}])"
        ));
        shown.see(|sight| {
            let [card] = sight.frame.panels else { panic!() };
            let takes_tap = card.hit([200., 200.]).is_some();
            if card.placement.behind != expected || takes_tap == expected {
                wrong.push(format!(
                    "{nodes}, panel at {z}: behind {}, takes the tap {takes_tap}",
                    card.placement.behind
                ));
            }
        });
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_panel_of_layers_is_a_picture_without_light_and_shadows() {
    for (mode, is_solid) in [("", false), (".layers, ", false), (".texture, ", true)] {
        let source = format!(
            r##"Scene3D(camera: .ortho(size: 4)) {{ Panel3D({mode}width: 2) {{ Rect().fill("#ff0000") }}.frame(width: 100, height: 100) }}.frame(width: 200, height: 200)"##
        );
        let mut shown = Shown::open(&source, Trust::App, [200., 200.]);
        let id = shown.see(|sight| {
            let [panel] = sight.frame.panels else { panic!("{} panels", sight.frame.panels.len()) };
            assert!(panel.pixels.is_some() && panel.placement.visible, "{mode}");
            panel.id
        });
        let picture = loom_raster_3d::Texture::new(100, 100, vec![255; 40_000]).unwrap();
        shown.scene.driver.panel_pictures(&[(id, Some(&picture))]);
        let look = shown.see(|sight| {
            let [card] = &sight.frame.picture.detail.panels[..] else { panic!("{mode}") };
            [card.lit, card.casts, card.receives]
        });
        assert_eq!(look, [is_solid; 3], "{mode}");
    }
}
