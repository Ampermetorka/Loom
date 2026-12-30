#![forbid(unsafe_code)]
use loom_compiler::{Options, libraries::Libraries};
use loom_raster_3d::{Renderer, Scene, Texture, math::transform};
use loom_runtime::{
    access::AccessHost,
    binary::DecodeProfile,
    document::decode,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{PageLayout, TextHost, TextItem},
    },
    model::SlotId,
    page::{Page, Snapshot, Surface},
    session::{Event, Input, Session},
};
use loom_scene_3d::{DocumentScene, NoPhysics, Panel, PanelProjection, Pose, Rest, Trust, look_at, perspective};

const SIDE: usize = 100;
const RED: [u8; 4] = [255, 0, 0, 255];
const BLACK: [u8; 4] = [0, 0, 0, 255];
const FRONT: &str = "position: [0, 0, 10], target: [0, 0, 0]";
const BEHIND: &str = "position: [0, 0, -10], target: [0, 0, 0]";
const ABOVE: &str = "position: [0, 8, 0], target: [0, 0, 0]";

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

fn surface() -> Surface {
    Surface { viewport: Size { width: 100., height: 100. }, ..Default::default() }
}

struct Stage {
    page: Page<'static>,
    root: usize,
    scene: DocumentScene,
    renderer: Renderer,
    picture: Scene,
    pixels: Vec<[u8; 4]>,
    is_lively: bool,
}

impl Stage {
    fn open(source: &str, trust: Trust) -> Self {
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
        let document = decode(bytes, DecodeProfile::Bundled).unwrap();
        let session = Session::open(document, loom_runtime::model::Trust::App).unwrap();
        let root = DocumentScene::containers(&session, 0, None, 4)[0];
        Self {
            page: Page::open(session, surface(), &mut Host).unwrap(),
            root,
            scene: DocumentScene::new(trust),
            renderer: Renderer::default(),
            picture: Scene::default(),
            pixels: Vec::new(),
            is_lively: false,
        }
    }

    fn seen(nodes: &str, arguments: &str, camera: &str) -> Self {
        Self::open(&scene(nodes, arguments, camera), Trust::App)
    }

    fn new(nodes: &str) -> Self {
        Self::seen(nodes, "", FRONT)
    }

    fn masked(mut self, mask: loom_scene_3d::GlyphMask) -> Self {
        self.scene.driver.glyph_mask = Some(mask);
        self
    }

    fn drawn(mut self, width: usize, texels: &[[u8; 4]]) -> Self {
        let spark = Texture::sprite(1, 1, vec![0, 128, 0, 128]).unwrap();
        self.scene.driver.texture("spark", Some(&spark));
        let view = self.page.snapshot().unwrap();
        let size = [SIDE as f32; 2];
        let picture = Texture::new(width, texels.len() / width, texels.as_flattened().to_vec()).unwrap();
        let first = self.scene.frame(&view, self.root, 0., size, &mut NoPhysics, &mut Rest).unwrap();
        let panels: Vec<_> = first.panels.iter().map(|panel| (panel.id, Some(&picture))).collect();
        self.scene.driver.panel_pictures(&panels);
        let frame = self.scene.frame(&view, self.root, 0., size, &mut NoPhysics, &mut Rest).unwrap();
        self.picture = frame.picture.clone();
        self.pixels = self.renderer.draw(frame.picture, SIDE, SIDE).unwrap().pixels.as_chunks().0.to_vec();
        self.is_lively = frame.lively || self.renderer.animates_clouds();
        self
    }

    fn at(&self, x: usize, y: usize) -> [u8; 4] {
        self.pixels[y * SIDE + x]
    }

    fn centers(&self) -> (Vec<[u8; 4]>, Vec<f32>) {
        let mut picture = self.picture.clone();
        picture.view.ascii = true;
        let mut renderer = Renderer::default();
        let image = renderer.draw(&picture, SIDE, SIDE).unwrap();
        (image.pixels.as_chunks().0.to_vec(), image.depth.to_vec())
    }
}

fn scene(nodes: &str, arguments: &str, camera: &str) -> String {
    format!(
        r##"Scene3D(camera: .ortho(size: 4, {camera}), background: "#000000"{arguments}) {{
            {nodes}
        }}.frame(width: 100, height: 100)"##
    )
}

fn panel(look: &str, arguments: &str) -> String {
    format!("Panel3D(.texture, {arguments}) {{ Rect() }}.frame(width: 100, height: 100){look}\n")
}

fn spark(position: &str) -> String {
    let look = "rate: 2, life: 3, velocity: 0, size: 0.4, warmUp: 0.6";
    format!("Emitter3D(image: \"spark\", {look}).position({position})\n")
}

#[test]
fn sparks_are_drawn_after_the_panels_and_hide_behind_them() {
    let sparks = spark("[-0.5, 0, 1]") + &spark("[0.5, 0, -1]") + &spark("[1.5, 0, -1]");
    let stage = Stage::new(&(sparks + &panel(".material(.unlit)", "width: 2"))).drawn(1, &[RED]);
    assert_eq!([37, 62, 87].map(|x| stage.at(x, 50)), [[127, 128, 0, 255], RED, [0, 128, 0, 255]]);
}

#[test]
fn placed_instances_are_drawn_behind_and_in_front_of_a_panel() {
    let source = r##"
    shader paint """
    LOOM_INSTANCE(paint) { return half4(half3(instance.args.rgb), 1.0h); }
    """
    shader paintPlace """
    LOOM_PLACE(paintPlace) {
        return float4x4(float4(u.size * u.args[0].xy, u.size.y * u.args[0].z, 0.0), u.args[1], float4(0.0), float4(1.0, 0.0, 0.0, 0.0));
    }
    """
    Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0]), background: "clear") {
        Panel3D(.texture, width: 2) { Rect() }.frame(width: 100, height: 100).material(.unlit)
        Sprites3D("paint", [0.5, 0.5, 0.8, 0], [0, 0, 1, 1], instances: 1, place: "paintPlace", depth: .back)
        Sprites3D("paint", [0.5, 0.5, 0.1, 0], [0, 1, 0, 1], instances: 1, place: "paintPlace", depth: .front)
    }.frame(width: 100, height: 100)
    "##;
    let stage = Stage::open(source, Trust::App).drawn(2, &[RED, [128, 0, 0, 128]]);
    assert_eq!(
        [15, 30, 70, 50].map(|x| stage.at(x, 50)),
        [[0, 0, 255, 255], RED, [128, 0, 127, 255], [0, 255, 0, 255]]
    );
}

#[test]
fn grass_shows_through_a_thin_panel() {
    let grass = r##"GlyphGrass(area: [1, 1], density: 1, height: 1, patches: 0, sway: 0, colors: ["#00ff00"])
        .position([0.5, -0.5, 0.5])"##;
    let thin = panel(".position([0, 0, 2]).material(.unlit)", "width: 2");
    let stage = Stage::new(&format!("Light(.ambient, intensity: 1)\n{thin}{grass}"))
        .masked(|_, [width, height], _| Some(vec![255; width * height]))
        .drawn(1, &[[128, 0, 0, 128]]);
    assert_eq!(stage.at(28, 50), [128, 0, 0, 255]);
    let [red, green, ..] = stage.at(50, 50);
    assert_eq!(red, 128);
    assert!(green > 60, "{green}");
}

#[test]
fn a_panel_shows_through_the_gaps_of_a_glyph_mesh_and_mixes_with_its_strokes() {
    let drawn = |z: i32, texel: [u8; 4]| {
        let letters = r##"Mesh(.box).size([2, 2, 0.1]).position([0, 0, 1])
            .material(.glyphs("#ff0000", alphabet: "B", scale: 8, cutout: 0.5, grain: 0, ink: 1))"##;
        let panel = panel(&format!(".position([0, 0, {z}]).material(.unlit)"), "width: 2");
        let stage = Stage::new(&format!("Light(.ambient, intensity: 1.25)\n{letters}\n{panel}"))
            .masked(|_, [width, height], _| {
                Some((0..width * height).map(|at| if at % width < width / 2 { 255 } else { 0 }).collect())
            })
            .drawn(1, &[texel]);
        [54, 66].map(|x| stage.at(x, 55))
    };
    assert_eq!(drawn(0, [0, 0, 255, 255]), [RED, [0, 0, 255, 255]]);
    assert_eq!(drawn(2, [0, 0, 128, 128]), [[127, 0, 128, 255], [0, 0, 128, 255]]);
}

#[test]
fn a_panel_without_a_depth_is_drawn_without_its_light() {
    let light = "Light(.directional, intensity: 1, direction: [0, 0, -1])\n";
    let stage = Stage::new(&(light.to_owned() + &panel(".scale([1, 1, 0])", "width: 2"))).drawn(1, &[RED]);
    assert_eq!(stage.at(50, 50), BLACK);
}

#[test]
fn an_edge_over_an_edge_keeps_both_colors() {
    let front = r##"Mesh(.box).size([1.02, 4, 0.2]).position([-1.5, 0, 2]).material(.unlit("#00ff00"))"##;
    let stage = Stage::new(&format!("{front}\n{}", panel(".material(.unlit)", "width: 2"))).drawn(1, &[RED]);
    let [red, green, blue, _] = stage.at(25, 50);
    assert_eq!(blue, 0);
    assert!(red > 0 && green > 0, "{red} {green}");
    assert!((u16::from(red) + u16::from(green)).abs_diff(255) <= 2, "{red} {green}");
}

#[test]
fn the_back_of_a_panel_takes_the_light_that_falls_on_it() {
    let drawn = |z: i32, camera: &str| {
        let light = format!(
            "Light(.ambient, intensity: 0.2)
            Light(.directional, intensity: 0.6, direction: [0, 0, {z}])\n"
        );
        Stage::seen(&(light + &panel("", "width: 2")), "", camera).drawn(1, &[RED])
    };
    let bright = drawn(-1, FRONT).at(50, 50);
    assert!(bright[0] > drawn(1, FRONT).at(50, 50)[0] + 60);
    for (z, camera) in [(-1, FRONT), (1, BEHIND)] {
        let stage = drawn(z, camera);
        let (ascii, _) = stage.centers();
        for (x, y) in (25..75).flat_map(|y| (25..75).map(move |x| (x, y))) {
            assert_eq!(stage.at(x, y), bright, "{camera} {x} {y}");
            assert_eq!(ascii[y * SIDE + x], bright, "{camera} {x} {y}");
        }
    }
}

#[test]
fn a_picture_too_faint_to_see_is_not_drawn() {
    for (alpha, red) in [(1, 0), (2, 2)] {
        let stage = Stage::new(&panel(".material(.unlit)", "width: 2")).drawn(1, &[[alpha, 0, 0, alpha]]);
        let (ascii, _) = stage.centers();
        assert_eq!([stage.at(50, 50)[0], stage.at(74, 50)[0], ascii[50 * SIDE + 50][0]], [red; 3]);
    }
}

#[test]
fn a_clear_panel_hides_nothing_behind_it() {
    let spark = spark("[0.5, 0, -1]");
    let bare = Stage::new(&spark).drawn(1, &[RED]);
    assert_eq!(bare.at(62, 50), [0, 128, 0, 255]);
    for shift in 0..4 {
        let position = format!(".position([{}, 0, 1]).material(.unlit)", f64::from(shift) * 0.04);
        let stage = Stage::new(&(spark.clone() + &panel(&position, "width: 2"))).drawn(1, &[[0; 4]]);
        assert_eq!(stage.picture.detail.panels.len(), 1);
        assert!(stage.pixels == bare.pixels, "{shift}");
    }
}

#[test]
fn the_ascii_picture_has_the_colors_of_the_plain_one_inside_every_triangle() {
    let texel = |i: u8| {
        let alpha = if i.is_multiple_of(7) { 245 } else { 255 };
        if i.is_multiple_of(5) { [0; 4] } else { [i * 5, 120 - i * 2, i * 3, alpha] }
    };
    let texels: Vec<_> = (0..49).map(texel).collect();
    for look in ["", ", bevel: 0.2"] {
        let nodes = "Light(.ambient, intensity: 0.4)\n\
            Light(.directional, intensity: 0.6, direction: [0.3, -0.2, -1])\n"
            .to_owned()
            + &panel(".position([-0.6, 0.2, 0]).rotation([20, 35, 10])", &format!("width: 2{look}"))
            + &panel(".position([0.7, -0.4, 1]).rotation([10, 200, 0])", &format!("width: 1.6{look}"));
        let stage = Stage::new(&nodes).drawn(7, &texels);
        let (ascii, depth) = stage.centers();
        let (mut drawn, mut same) = ([0; 4], [0; 4]);
        for at in (0..SIDE * SIDE).filter(|&at| depth[at] < 1.) {
            drawn[at % 4] += 1;
            same[at % 4] += usize::from(ascii[at] == stage.pixels[at]);
        }
        assert!(drawn.iter().all(|&count| count > 500), "{look} {drawn:?}");
        assert!((0..4).all(|x| same[x] * 10 > drawn[x] * 8), "{look} {same:?} {drawn:?}");
    }
}

#[test]
fn light_fog_shade_and_material_reach_a_panel() {
    for (look, arguments, scene, red) in [
        ("", "width: 2", "", 102),
        (".material(.unlit)", "width: 2", "", 255),
        ("", "width: 2, shade: 0", "", 255),
        ("", "width: 2, shade: 0.5", "", 179),
        (".material(.unlit)", "width: 2", ", fog: [5, 15]", 127),
    ] {
        let nodes = "Light(.ambient, intensity: 0.5)\n".to_owned() + &panel(look, arguments);
        assert_eq!(Stage::seen(&nodes, scene, FRONT).drawn(1, &[RED]).at(50, 50)[0], red, "{look} {arguments} {scene}");
    }
}

#[test]
fn a_panel_casts_and_receives_shadows() {
    let shade = |nodes: &str, ink: u8| {
        let light = "Light(.ambient, intensity: 0.2)\nLight(.directional, intensity: 0.8, direction: [1, -1, 0])";
        let stage = Stage::seen(&format!("{light}\n{nodes}"), "", ABOVE)
            .masked(if ink == 0 {
                |_, [width, height], _| Some(vec![0; width * height])
            } else {
                |_, [width, height], _| Some(vec![255; width * height])
            })
            .drawn(1, &[[255; 4]]);
        i32::from(stage.at(25, 50)[0]) - i32::from(stage.at(75, 50)[0])
    };
    let plane = "Mesh(.plane).size([4, 1, 4]).castShadow(false)\n";
    let above = |look: &str| panel(&format!(".rotation([-90, 0, 0]).position([0, 1, 0]){look}"), "width: 1");
    assert!(shade(&(plane.to_owned() + &above("")), 255) > 60);
    assert_eq!(shade(&(plane.to_owned() + &above(".castShadow(false)")), 255), 0);
    let ground = |look: &str| panel(&format!(".rotation([-90, 0, 0]){look}"), "width: 4");
    let block = "Mesh(.box).size([0.8, 1, 0.8]).position([0, 1, 0])";
    assert!(shade(&(ground("") + block), 255) > 60);
    assert_eq!(shade(&(ground(".receiveShadow(false)") + block), 255), 0);
    let letters = ground("") + block + r##".material(.glyphs("#ffffff", alphabet: "B", cutout: 0.5))"##;
    assert!(shade(&letters, 255) > 60);
    assert!(shade(&letters, 0) <= 60);
}

#[test]
fn moving_clouds_shade_a_lit_panel_and_keep_it_drawing() {
    let shades = |look: &str| {
        let light = "Light(.ambient, intensity: 0.2)\nLight(.directional, intensity: 0.8, direction: [0, -1, 0])\n";
        let nodes = light.to_owned() + &panel(&format!(".rotation([-90, 0, 0]){look}"), "width: 4");
        let clouds = r#", cloudShadows: ["scale": 3, "darkness": 1]"#;
        let stage = Stage::seen(&nodes, clouds, ABOVE).drawn(1, &[RED]);
        let mut shades: Vec<_> = (0..SIDE).map(|x| stage.at(x, 50)[0]).collect();
        shades.sort();
        shades.dedup();
        (shades, stage.is_lively)
    };
    let (lit, is_lively) = shades("");
    assert!(lit.len() > 5 && is_lively, "{lit:?}");
    assert_eq!(shades(".material(.unlit)"), (vec![255], false));
}

#[test]
fn six_bevelled_panels_close_a_cube() {
    let faces: String = [
        ("[0, 0, 1]", "[0, 0, 0]"),
        ("[1, 0, 0]", "[0, 90, 0]"),
        ("[0, 0, -1]", "[0, 180, 0]"),
        ("[-1, 0, 0]", "[0, -90, 0]"),
        ("[0, 1, 0]", "[-90, 0, 0]"),
        ("[0, -1, 0]", "[90, 0, 0]"),
    ]
    .iter()
    .map(|(place, turn)| panel(&format!(".position({place}).rotation({turn})"), "width: 2, bevel: 0.3"))
    .collect();
    let stage = Stage::new(&format!(
        "Light(.ambient, intensity: 0.4)
        Light(.directional, intensity: 0.6, direction: [0, 0, -1])
        Group {{ {faces} }}.rotation([25, 35, 0])"
    ))
    .drawn(1, &[RED]);
    let mut spans = 0;
    for y in 0..SIDE {
        let covered: Vec<_> = (0..SIDE).filter(|&x| stage.at(x, y)[0] > 0).collect();
        let (Some(first), Some(last)) = (covered.first(), covered.last()) else { continue };
        spans += 1;
        assert_eq!(covered.len(), last - first + 1, "row {y}");
    }
    assert!(spans > 60, "{spans}");
}

#[test]
fn a_bevel_rounds_the_corners_and_bends_the_light() {
    let light = "Light(.ambient, intensity: 0.2)\nLight(.directional, intensity: 0.8, direction: [0, 0, -1])\n";
    let stage = Stage::new(&(light.to_owned() + &panel("", "width: 2, bevel: 0.5"))).drawn(1, &[RED]);
    assert_eq!(stage.at(26, 26)[0], 0);
    assert!(stage.at(50, 26)[0] > 0);
    assert!(stage.at(50, 27)[0] < stage.at(50, 31)[0]);
    assert!(stage.at(50, 27)[0] < stage.at(50, 50)[0]);
}

#[test]
fn pixels_between_bars_are_those_of_the_whole_panel() {
    let texel = |i: u8| [i * 5, 120 - i * 2, i * 3, if i.is_multiple_of(5) { 0 } else { 255 }];
    let texels: Vec<_> = (0..49).map(texel).collect();
    for look in ["", ".rotation([20, 35, 10])"] {
        let light = "Light(.ambient, intensity: 0.4)\n\
            Light(.directional, intensity: 0.6, direction: [0.3, -0.2, -1])\n";
        let shown = panel(look, "width: 3, bevel: 0.2");
        let whole = Stage::new(&format!("{light}{shown}")).drawn(7, &texels);
        for shift in 0..4 {
            let bars: String = (0..14)
                .map(|bar| {
                    let x = (bar * 7 + shift as i32 - 50) as f64 * 0.04 + 0.02;
                    format!("Mesh(.box).size([0.04, 4, 0.1]).position([{x}, 0, 4]).material(.unlit(\"#00ff00\"))\n")
                })
                .collect();
            let stage = Stage::new(&format!("{light}{bars}{shown}")).drawn(7, &texels);
            for (x, y) in (0..SIDE).flat_map(|y| (0..SIDE).map(move |x| (x, y))) {
                let expected = if x % 7 == shift && x < 98 { [0, 255, 0, 255] } else { whole.at(x, y) };
                assert_eq!(stage.at(x, y), expected, "{look} {shift} {x} {y}");
            }
        }
    }
}

#[test]
fn a_point_goes_through_the_perspective_and_back() {
    let world = Pose { position: [0.4, 0.2, -1.], rotation: [20., 40., 10.], scale: [1.; 3] }.matrix();
    let (lens, view) = (perspective(0.9, 2., 0.1, 50.), look_at([0., 1., 5.], [0.; 3], [0., 1., 0.]));
    let frame = [10., 20., 200., 100.];
    let panel = Panel {
        size: [400., 200.],
        width: 3.,
        frame,
        view: view.map(|column| transform(lens, column)),
        world,
        centre: [0.; 3],
        eye: [0., 1., 5.],
        shown: true,
        depth: 0,
        mode: 0,
    };
    let projection = PanelProjection::new(panel.place(|_, _| false).matrix, frame);
    let near = |a: f64, b: f64, gap: f64| assert!((a - b).abs() <= gap, "{a} is not {b}");
    for [x, y] in [[0., 0.], [200., 0.], [37., 81.], [200., 100.]] {
        let (placed, _) = projection.project([x, y]).unwrap();
        let back = projection.unproject(placed).unwrap();
        let tangent = projection.tangent([x, y]).unwrap();
        near(back[0], x, 1e-6);
        near(back[1], y, 1e-6);
        near(tangent[0] * x + tangent[2] * y + tangent[4], placed[0], 1e-6);
        let (next, _) = projection.project([x + 0.001, y]).unwrap();
        near(tangent[0], (next[0] - placed[0]) / 0.001, 1e-3);
    }
}

#[test]
fn a_panel_at_rest_wants_no_clock_and_leaves_with_its_picture() {
    let shown = scene(&format!("if shown {{ {} }}", panel(".position([x, 0, 0])", "width: 2")), "", FRONT);
    let mut stage = Stage::open(&format!("state shown = true\nstate x = 0.0\n{shown}"), Trust::Untrusted);
    let picture = vec![RED; 1024 * 1024];
    for shown in [true, false, true] {
        stage.page.step(&[Event::Set(SlotId(0), Input::Bool(shown))], &[], surface(), &mut Host).unwrap();
        stage = stage.drawn(1024, &picture);
        assert!(!stage.is_lively);
        assert_eq!(stage.at(50, 50) != BLACK, shown);
    }
}

fn pictures(sizes: &[[usize; 2]], trust: Trust, scale: f64) -> Vec<(Option<[usize; 2]>, f64)> {
    let panels: String = sizes
        .iter()
        .map(|[width, height]| format!("Panel3D(.texture) {{ Rect() }}.frame(width: {width}, height: {height})\n"))
        .collect();
    let mut stage = Stage::open(&scene(&panels, "", FRONT), trust);
    let page = stage.page.snapshot().unwrap();
    let mut layout = PageLayout::default();
    layout.layout(page.session, &mut Host, page.viewport).unwrap();
    layout.layout.scale = scale;
    let view = Snapshot { layout: &layout, ..page };
    let frame = stage.scene.frame(&view, stage.root, 0., [100.; 2], &mut NoPhysics, &mut Rest).unwrap();
    assert_eq!(frame.panels.len(), sizes.len());
    frame.panels.iter().map(|panel| (panel.pixels, panel.scale)).collect()
}

#[test]
fn a_picture_keeps_to_the_memory_of_its_trust() {
    for (trust, megabytes) in [(Trust::Untrusted, 8), (Trust::User, 32), (Trust::App, 64_usize)] {
        let shown = pictures(&[[2000, 2000], [1000, 1000]], trust, 2.);
        let bytes: usize = shown.iter().map(|(pixels, _)| pixels.unwrap().iter().product::<usize>() * 8).sum();
        assert!(bytes.abs_diff(megabytes << 20) <= 6000 * 8, "{bytes}");
    }
    let small = [[100, 100]];
    assert_eq!(pictures(&small, Trust::Untrusted, 2.), [(Some([200, 200]), 2.)]);
    assert_eq!([f64::NAN, 0., 100.].map(|scale| pictures(&small, Trust::App, scale)[0].1), [1., 0.25, 8.]);
    assert_eq!(pictures(&[[20_000, 1]], Trust::App, 1.)[0].0, None);
}

#[test]
fn panels_past_the_memory_limit_keep_no_picture() {
    let mut sizes = [[2000, 2000]; 11];
    sizes[10] = [100, 100];
    let shown = pictures(&sizes, Trust::Untrusted, 2.);
    assert_eq!(shown[0], (Some([500, 500]), 0.25));
    let kept: Vec<_> = shown.iter().map(|(pixels, _)| pixels.is_some()).collect();
    assert_eq!(kept, [[true; 4].as_slice(), &[false; 6], &[true]].concat());
}
