#![forbid(unsafe_code)]
use loom_compiler::{Options, libraries::Libraries};
use loom_raster_3d::{Renderer, Texture};
use loom_runtime::{binary::DecodeProfile, document::decode, session::Session};
use loom_scene_3d::{DocumentScene, NoPhysics, Rest, Trust};

const SIDE: usize = 80;
const FACING: &str = ".size(3).rotation([90, 0, 0])";

type V = [f64; 3];

struct Stage {
    session: Session<'static>,
    scene: DocumentScene,
    root: usize,
    renderer: Renderer,
    pixels: Vec<u8>,
    is_lively: bool,
}

impl Stage {
    fn new(source: &str, trust: Trust) -> Self {
        let libraries = Libraries::standard();
        let options = Options {
            trust: loom_compiler::Trust::App,
            prelude: None,
            libraries: &libraries,
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        let bytes = loom_compiler::compile(source, &options).unwrap().document.encoded().unwrap().leak();
        let session = match trust {
            Trust::App => {
                Session::open(decode(bytes, DecodeProfile::Bundled).unwrap(), loom_runtime::model::Trust::App).unwrap()
            }
            _ => Session::open_restricted(bytes, loom_runtime::model::Trust::Untrusted, &[], &[]).unwrap(),
        };
        let root = DocumentScene::containers(&session, 0, None, 4)[0];
        let scene = DocumentScene::new(trust);
        Self { session, scene, root, renderer: Renderer::default(), pixels: Vec::new(), is_lively: false }
    }

    fn picture(mut self, name: &str, picture: &Texture) -> Self {
        self.scene.driver.texture(name, Some(picture));
        self
    }

    fn drawn(mut self) -> Self {
        self.draw(0.);
        self
    }

    fn draw(&mut self, elapsed: f64) {
        let frame = self
            .scene
            .frame_session(&self.session, 1, self.root, elapsed, [40.; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        self.is_lively = frame.lively;
        self.pixels = self.renderer.draw(frame.picture, SIDE, SIDE).unwrap().pixels.to_vec();
    }

    fn at(&self, x: usize, y: usize) -> [u8; 4] {
        let i = (y * SIDE + x) * 4;
        self.pixels[i..i + 4].try_into().unwrap()
    }

    fn center(&self) -> [u8; 4] {
        self.at(SIDE / 2, SIDE / 2)
    }
}

fn picture(side: usize, color: impl Fn(usize) -> [u8; 4]) -> Texture {
    Texture::sprite(side, side, (0..side * side).flat_map(|at| color(at % side)).collect()).unwrap()
}

fn half() -> Texture {
    picture(32, |x| if x < 16 { [255, 0, 0, 255] } else { [0, 0, 255, 255] })
}

fn source(nodes: &str, arguments: &str) -> String {
    let camera = "camera: .perspective(fov: 45, position: [0, 0, 5], target: [0, 0, 0])";
    format!("Scene3D({camera}, shadows: false, linear: true{arguments}) {{ {nodes} }}.frame(width: 40, height: 40)")
}

fn with(nodes: &str, arguments: &str) -> Stage {
    Stage::new(&source(nodes, arguments), Trust::App).picture("half", &half()).drawn()
}

fn shot(nodes: &str) -> Stage {
    with(nodes, "")
}

fn near(a: [u8; 4], b: [u8; 4], gap: u8) {
    assert!(a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= gap), "{a:?} is not {b:?}");
}

fn linear(c: f64) -> f64 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

#[test]
fn ambient_light_and_unlit_colors_are_exact_in_linear_light() {
    let box_ = shot(r##"Light(.ambient, intensity: 1) Mesh(.box).size(1).material(.unlit("#336699"))"##);
    assert_eq!(box_.center(), [0x33, 0x66, 0x99, 255]);
    let white =
        shot(r##"Light(.ambient, intensity: 0.5) Mesh(.box).size(1).material(.gloss("#ffffff", roughness: 1))"##);
    near(white.center(), [188, 188, 188, 255], 1);
    assert_eq!(shot("Mesh(.box).size(1)").at(2, 2), [0; 4]);
    assert_eq!(with("Mesh(.box).size(1)", r##", background: "#336699""##).at(2, 2), [0x33, 0x66, 0x99, 255]);
}

#[test]
fn a_point_light_falls_with_the_square_of_the_distance() {
    let level = |distance: usize| {
        let stage = shot(&format!(
            r##"Light(.point, intensity: 4, range: 1000).position([0, 0, {distance}])
            Mesh(.plane){FACING}.material(.gloss("#ffffff", roughness: 1))"##
        ));
        linear(stage.center()[0] as f64 / 255.)
    };
    assert!((level(4) / level(8) - 4.).abs() <= 0.3);
    let far = shot(&format!(
        r##"Light(.point, intensity: 2000, range: 1000).position([0, 0, 40])
        Mesh(.plane){FACING}.material(.gloss("#808080", roughness: 1))"##
    ));
    assert!(far.center()[0] > 120);
}

#[test]
fn pictures_lie_over_a_surface_and_glow() {
    let surface = |map: &str| {
        shot(&format!(
            r##"Light(.ambient, intensity: 1)
            Mesh(.plane){FACING}.material(.gloss("#ffffff", roughness: 1, texture: ["asset": "half", "wrap": "repeat"{map}]))"##
        ))
    };
    let still = surface("");
    near(still.at(30, 40), [255, 0, 0, 255], 1);
    near(still.at(50, 40), [0, 0, 255, 255], 1);
    near(surface(r#", "offset": [0.5, 0]"#).at(30, 40), [0, 0, 255, 255], 1);
    let glow = shot(&format!(
        r##"Light(.ambient, intensity: 0)
        Mesh(.plane){FACING}.material(.gloss("#000000", emissive: "half", emission: 0.5, roughness: 1))"##
    ));
    near(glow.at(30, 40), [188, 0, 0, 255], 1);
    near(glow.at(50, 40), [0, 0, 188, 255], 1);
}

fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn each(f: impl Fn(usize) -> f64) -> V {
    std::array::from_fn(f)
}

fn unit(a: V) -> V {
    a.map(|v| v / dot(a, a).sqrt())
}

#[test]
fn a_glossy_surface_follows_the_formula_of_the_metal_shader() {
    let albedo = [linear(0x8a as f64 / 255.), linear(0x6c as f64 / 255.), 1.];
    let (metal, rough, coat, coat_rough, fill) = (0.3, 0.35, 0.7, 0.2, 0.4);
    let encoded = |c: f64| {
        let c = c.min(1.);
        ((if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1. / 2.4) - 0.055 }) * 255.).round() as u8
    };
    let stage = shot(&format!(
        r##"Light(.ambient, intensity: 0.2) Light(.directional, intensity: 0.4, direction: [0.3, -0.4, -1])
        Light(.point, intensity: 3, range: 9).position([1, 1.5, 3])
        Mesh(.plane){FACING}.material(.gloss("#8a6cff", metalness: {metal}, roughness: {rough}, clearcoat: {coat},
            coatRoughness: {coat_rough}, fill: {fill}))"##
    ));
    let (n, eye) = ([0., 0., 1.], [0., 0., 5.]);
    let f0 = albedo.map(|c| 0.04 * (1. - metal) + c * metal);
    let (a, ca) = (rough * rough, coat_rough * coat_rough);
    let lobes = |at: V, towards: V, power: f64| {
        let view = unit(each(|i| eye[i] - at[i]));
        let half = unit(each(|i| towards[i] + view[i]));
        let (nl, nv, nh, lh) = (dot(n, towards), dot(n, view), dot(n, half), dot(towards, half));
        let peak = |spread: f64| {
            let s = spread * spread;
            s / (nh * nh * (s - 1.) + 1.).powi(2)
        };
        let side = |v: f64| (v * v * (1. - a * a) + a * a).sqrt();
        let visibility = 0.5 / (nl * side(nv) + nv * side(nl));
        let f = (1. - lh).powi(5);
        let layer = (0.04 + 0.96 * f) * coat;
        let under = peak(a) * visibility * (1. - layer) * (1. - layer);
        let over = layer * peak(ca) * 0.25 / (lh * lh);
        let base = f0.map(|c| ((c + (1. - c) * f) * under + over) * power * nl);
        (power * nl, base)
    };
    let reach = 5. * 22.5f64.to_radians().tan();
    let from_sun = unit([0.3, -0.4, -1.]).map(|v| -v);
    for (x, y) in [(40, 40), (24, 30), (55, 28), (50, 60), (62, 52)] {
        let at = [((x as f64 + 0.5) / 40. - 1.) * reach, (1. - (y as f64 + 0.5) / 40.) * reach, 0.];
        let to = [1. - at[0], 1.5 - at[1], 3. - at[2]];
        let squared = dot(to, to);
        let window = 1. - squared * squared / 9f64.powi(4);
        let sun = lobes(at, from_sun, 0.4);
        let point = lobes(at, unit(to), 3. * window * window / squared);
        let nv = dot(n, unit(each(|i| eye[i] - at[i])));
        let rim = fill * (1. - (1. - 1.1 * a) * (1. - nv).powi(5));
        let color: [u8; 3] = std::array::from_fn(|i| {
            let matte = albedo[i] * (1. - metal);
            let soft = 1. - 0.2772 * a + matte * 0.3631 * a;
            encoded(matte * (sun.0 + point.0) + sun.1[i] + point.1[i] + albedo[i] * 0.2 + matte * soft * rim)
        });
        near(stage.at(x, y), [color[0], color[1], color[2], 255], 1);
    }
}

#[test]
fn an_edge_is_averaged_in_linear_light() {
    let stage = Stage::new(
        r##"Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0]), background: "#000000", linear: true) {
            Mesh(.box).size([1.05, 2, 1]).material(.unlit("#ffffff"))
        }.frame(width: 40, height: 40)"##,
        Trust::App,
    )
    .drawn();
    assert_eq!(stage.at(49, 40), [255; 4]);
    assert_eq!(stage.at(50, 40), [188, 188, 188, 255]);
    assert_eq!(stage.at(51, 40), [0, 0, 0, 255]);
}

#[test]
fn a_sliding_picture_asks_for_frames_and_a_still_one_does_not() {
    let stage = |slide: &str, arguments: &str| {
        let nodes = format!(
            r##"Light(.ambient, intensity: 1)
            Mesh(.plane){FACING}.material(.gloss("#ffffff", texture: ["asset": "half", "wrap": "repeat"{slide}]))"##
        );
        with(&nodes, arguments)
    };
    let slide = r#", "slide": ["by": [0.5, 0], "span": 0.4, "every": 9]"#;
    assert!(!stage("", "").is_lively);
    let mut sliding = stage(slide, "");
    assert!(sliding.is_lively);
    near(sliding.at(30, 40), [255, 0, 0, 255], 1);
    for _ in 0..5 {
        sliding.draw(0.1);
    }
    near(sliding.at(30, 40), [0, 0, 255, 255], 1);
    let shown = sliding.pixels.clone();
    sliding.draw(0.1);
    assert!(sliding.is_lively);
    assert!(sliding.pixels == shown);
    for _ in 0..85 {
        sliding.draw(0.1);
    }
    near(sliding.at(30, 40), [255, 0, 0, 255], 1);
    assert!(!stage(slide, ", paused: true").is_lively);
}

#[test]
fn a_surface_waits_for_its_pictures() {
    let nodes = format!(
        r##"Light(.ambient, intensity: 1)
        Mesh(.plane){FACING}.material(.gloss("#ffffff", texture: "late", emissive: "half"))"##
    );
    let mut stage = shot(&nodes);
    assert_eq!(stage.center(), [0; 4]);
    assert_eq!(stage.scene.gloss_images().collect::<Vec<_>>(), ["late", "half"]);
    stage.scene.driver.texture("late", Some(&picture(4, |_| [0, 255, 0, 255])));
    stage.draw(0.);
    near(stage.at(30, 40), [255, 255, 0, 255], 1);
    stage.renderer.release();
    stage.draw(0.);
    near(stage.at(30, 40), [255, 255, 0, 255], 1);
}

#[test]
fn only_app_documents_get_pictures() {
    let nodes =
        format!(r##"Light(.ambient, intensity: 1) Mesh(.plane){FACING}.material(.gloss("#ffffff", texture: "half"))"##);
    let shown = |trust| Stage::new(&source(&nodes, ""), trust).picture("half", &half()).drawn();
    let stage = shown(Trust::Untrusted);
    assert_eq!(stage.center(), [0; 4]);
    assert_eq!(stage.scene.gloss_images().count(), 0);
    let stage = shown(Trust::App);
    near(stage.at(30, 40), [255, 0, 0, 255], 1);
    assert_eq!(stage.scene.gloss_images().collect::<Vec<_>>(), ["half"]);
}

#[test]
fn an_ordinary_scene_draws_gloss_as_pbr_and_reads_no_picture() {
    let sphere = |material: &str, picture: Option<&Texture>| {
        let camera = "camera: .perspective(fov: 45, position: [0, 0, 5], target: [0, 0, 0])";
        let nodes = format!("Mesh(.sphere).size(2).material({material})");
        let source = format!("Scene3D({camera}) {{ {nodes} }}.frame(width: 40, height: 40)");
        let mut stage = Stage::new(&source, Trust::App);
        stage.scene.driver.texture("half", picture);
        stage.drawn()
    };
    let plain = sphere(r##".pbr("#8a6cff", roughness: 0.3, metalness: 0.2)"##, None);
    assert_eq!(plain.center()[3], 255);
    for picture in [None, Some(&half())] {
        let gloss = sphere(
            r##".gloss("#8a6cff", texture: ["asset": "half", "slide": ["by": [1, 0]]], roughness: 0.3, metalness: 0.2,
                clearcoat: 1, fill: 1)"##,
            picture,
        );
        assert!(gloss.pixels == plain.pixels);
        assert_eq!(gloss.scene.gloss_images().count(), 0);
        assert!(!gloss.is_lively);
    }
}

#[test]
fn only_four_point_lights_count() {
    let level = |count: usize| {
        let lamps = "Light(.point, intensity: 0.5, range: 9).position([0, 0, 2])\n".repeat(count);
        shot(&format!(r##"{lamps}Mesh(.plane){FACING}.material(.gloss("#808080", roughness: 1))"##)).center()[0]
    };
    assert!(level(4) > level(3));
    assert_eq!(level(5), level(4));
}

#[test]
fn a_picture_much_larger_than_its_surface_is_reduced() {
    let stripes = picture(64, |x| if x % 2 == 0 { [255; 4] } else { [0, 0, 0, 255] });
    let drawn = |filter: &str| {
        let nodes = format!(
            r##"Light(.ambient, intensity: 1) Mesh(.plane){FACING}.material(.gloss("#ffffff",
                texture: ["asset": "stripes", "wrap": "repeat", "scale": 8, "filter": "{filter}"]))"##
        );
        Stage::new(&source(&nodes, ""), Trust::App).picture("stripes", &stripes).drawn()
    };
    let smooth = drawn("trilinear");
    for x in 25..55 {
        near(smooth.at(x, 40), [128, 128, 128, 255], 1);
    }
    let sharp = drawn("linear");
    assert!((26..55).any(|x| sharp.at(x, 40)[0] != sharp.at(25, 40)[0]));
}

#[test]
fn sparks_blend_over_a_glossy_surface_and_leave_the_rest_alone() {
    let surface = r##"Light(.ambient, intensity: 0.2)
        Mesh(.sphere).size(3).material(.gloss("#8a6cff", texture: "half", roughness: 0.3, fill: 0.5))"##;
    let plain = shot(surface);
    let sparks = format!(
        r#"{surface} Emitter3D(image: "spark", rate: 1, life: 9, velocity: 0, size: 0.2, warmUp: 1.5).position([0.5, 0, 2])"#
    );
    let sparkling = Stage::new(&source(&sparks, ", paused: true"), Trust::App)
        .picture("half", &half())
        .picture("spark", &picture(4, |_| [0, 255, 0, 255]))
        .drawn();
    let places = (0..SIDE * SIDE).map(|i| (i % SIDE, i / SIDE));
    let changed: Vec<_> = places.filter(|&(x, y)| sparkling.at(x, y) != plain.at(x, y)).collect();
    assert!((40..400).contains(&changed.len()), "{}", changed.len());
    assert!([(56, 40), (30, 40), (40, 20)].iter().all(|&(x, y)| plain.at(x, y)[3] == 255 && plain.at(x, y)[1] < 255));
    assert!(changed.iter().all(|(x, y)| (40..72).contains(x) && (24..56).contains(y)));
    assert_eq!(sparkling.at(56, 40), [0, 255, 0, 255]);
}

#[test]
fn lights_are_sorted_for_a_linear_scene() {
    let mut stage = Stage::new(
        r##"Scene3D(camera: .perspective, linear: true) {
            Light(.ambient, intensity: 0.5)
            Light(.directional, color: "#808080", intensity: 2, direction: [0, -1, 0])
            for i in range(6) key i { Light(.point, intensity: 200, range: 9).position([i, 0, 0]) }
        }.frame(height: 100)"##,
        Trust::App,
    );
    let frame = stage
        .scene
        .frame_session(&stage.session, 1, stage.root, 0., [100.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    let light = &frame.picture.view.light;
    assert!((light.ambient[0] - 0.5).abs() <= 1e-5, "{:?}", light.ambient);
    assert!((light.sun[0] - 2. * 0.21586).abs() <= 1e-3, "{:?}", light.sun);
    assert_eq!(light.points.len(), 4);
    let mut empty = loom_raster_3d::Light::linear_default();
    loom_scene_3d::illuminate(&mut empty, std::iter::empty(), true);
    assert!(empty.sun[0] > 0.);
}

