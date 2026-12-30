#![forbid(unsafe_code)]
use loom_ascii_3d::{Config, Frame, Glyphs, oklab};
use loom_compiler::{Options, libraries::Libraries};
use loom_raster_3d::{Renderer, Scene};
use loom_runtime::{
    access::AccessHost,
    binary::DecodeProfile,
    document::decode,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::SlotId,
    page::{Page, Surface},
    session::{Event, Input, Session},
};
use loom_scene_3d::{AsciiStyle, DocumentScene, ModelAsset, NoPhysics, Rest, Trust, V, look_at, ortho};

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

struct Stage {
    page: Page<'static>,
    root: usize,
    scene: DocumentScene,
}

impl Stage {
    fn new(source: &str) -> Self {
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
        let mut scene = DocumentScene::new(Trust::App);
        scene.driver.raster_size = Some([64, 64]);
        Self { page: Page::open(session, Surface::default(), &mut Host).unwrap(), root, scene }
    }

    fn nodes(nodes: &str) -> Self {
        let camera = ".perspective(position: [0, 8, 12], target: [0, 0, 0])";
        Self::new(&format!("Scene3D(camera: {camera}) {{\n{nodes}\n}}.ascii(true).frame(height: 300)"))
    }

    fn drawn<T>(&mut self, read: impl FnOnce(&Scene, Option<&AsciiStyle>) -> T) -> T {
        let view = self.page.snapshot().unwrap();
        let frame = self.scene.frame(&view, self.root, 0., [64.; 2], &mut NoPhysics, &mut Rest).unwrap();
        read(frame.picture, frame.ascii.map(|ascii| ascii.style))
    }

    fn seen(&mut self, eye: V, [width, height]: [f32; 2]) -> Scene {
        let mut scene = self.drawn(|scene, _| scene.clone());
        scene.view.eye = eye;
        let lens = ortho(width / 2., height / 2., 1., 17.);
        scene.view.view_proj = look_at(eye, [0.; 3], [0., 1., 0.])
            .map(|column| std::array::from_fn(|row| (0..4).map(|i| lens[i][row] * column[i]).sum()));
        scene
    }
}

#[test]
fn flags_defaults_and_limits_of_the_letters() {
    let page = |argument: &str, modifier: &str| {
        Stage::new(&format!(
            r##"
            state exposure = 1.0
            state cell = [1, 100]
            state ramp = "{}"
            state water = "123456789"
            state edges = "XYZ"
            Scene3D(camera: .ortho(size: 4){argument}) {{ Mesh(.box) }}{modifier}.frame(height: 300)
            "##,
            "é".repeat(30)
        ))
    };
    for (argument, modifier) in
        [("", ""), (", ascii: false", ""), ("", ".ascii(false)"), ("", ".ascii(false, cell: cell)")]
    {
        assert!(page(argument, modifier).drawn(|_, style| style.is_none()), "{argument}{modifier}");
    }
    for (argument, modifier) in [(", ascii: true", ""), ("", ".ascii(true)")] {
        page(argument, modifier).drawn(|_, style| {
            let style = style.unwrap();
            assert_eq!(format!("{:?}", style.config), format!("{:?}", Config::default()));
            assert_eq!(style.glyphs, [" .:-=+*#%@", "|/-\\", " .-~=≈", " .,;!|"]);
            assert!(style.palette.is_empty() && !style.bold);
        });
    }
    let mut stage = page(
        "",
        r##".ascii(cell: cell, stars: 1.0, exposure: exposure, ramp: ramp, water: water, edgeGlyphs: edges,
            fog: [20, 10], outline: ["#12345678", 1.5])"##,
    );
    let exposure = Event::Set(SlotId(0), Input::Double(f64::NAN));
    stage.page.step(&[exposure], &[], Surface::default(), &mut Host).unwrap();
    stage.drawn(|_, style| {
        let AsciiStyle { config, glyphs: [ramp, edges, water, _], .. } = style.unwrap();
        assert_eq!(config.cell, [4., 48.]);
        assert_eq!(*ramp, "é".repeat(24));
        assert_eq!(water, "12345678");
        assert_eq!(edges, "|/-\\");
        assert_eq!(config.stars, 0.25);
        assert!(config.animates_without_nodes());
        assert_eq!(config.exposure, 1.);
        assert_eq!(config.outline, 1.);
        assert_eq!(config.outline_color, Some(0x7856_3412));
        let frame = Frame { config: config.clone(), ..Frame::default() };
        assert_eq!(frame.uniforms(Glyphs::default(), [1, 1])[12][1..3], [20., 20.01]);
    });
}

#[test]
fn a_mesh_voxels_and_a_double_sided_model_share_the_node_sets() {
    let floats = |values: &[f32]| values.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
    let mut words = vec![0x334d_4754, 1, 1, 0, 1];
    words.extend(floats(&[1., 1., 1., 1., 0., 1.]));
    words.extend([u32::MAX, 4, 1, 3, 1, 1, 0]);
    words.extend(floats(&[-0.5, -0.5, 0., 0., 0.5, 0., 0.5, -0.5, 0.]));
    words.extend(floats(&[0., 0., 1.].repeat(3)));
    words.extend([0, 1, 2]);
    let bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    let model = loom_model_payload::decode(&bytes, Trust::App.payload_limits()).unwrap();
    let settings = r##"exposure: 0.75, fill: 0.5, edges: false, detail: 4, tint: "#FF0000", tintMix: 0.25"##;
    let mut stage = Stage::nodes(&format!(
        r##"
        Model("asciiSign").position([1.25, 0, 0]).ascii(.water, fill: 0.25)
        Mesh(.box).position([-1.25, 0, 0]).material(.glyphs("#ffffff")).ascii(.hero, {settings})
        Voxels(palette: ["r": "#ff0000"], size: [1, 1, 1], data: "r", scale: 1).position([0, -0.5, 0]).ascii(.glow, {settings})
        "##
    ));
    stage.scene.model_asset("asciiSign", Some(ModelAsset::prepare(&model, Trust::App).unwrap())).unwrap();
    let scene = stage.seen([0., 0., 8.], [4., 4.]);
    let mut renderer = Renderer::default();
    let image = renderer.draw(&scene, 64, 64).unwrap();
    let [cube, voxel, model] = [12, 32, 52].map(|x| image.info[32 * 64 + x]);
    assert_eq!([cube[1], voxel[1], model[1]], [6, 3, 1]);
    assert_eq!(model[3], 189);
    assert_eq!([image.sets.len(), image.tints.len()], [8, 8]);
    assert_eq!(cube[2], voxel[2]);
    let [shared, own] = [cube[2], model[2]].map(usize::from);
    let [l, a, b] = oklab([1., 0., 0.], false);
    assert_eq!((image.sets[shared], image.tints[shared]), ([0.75, 0.5, 1., 4.], [l, a, b, 0.25]));
    assert_eq!((image.sets[own], image.tints[own]), ([1., 0.25, 0., 1.], [0.; 4]));
}

#[test]
fn the_ground_keeps_its_style_with_smooth_slopes_and_with_blocks() {
    for style in ["smooth", "blocks"] {
        let mut stage = Stage::nodes(&format!(
            "Terrain(size: [32, 32], height: .flat(1), style: .{style}).ascii(.grass, exposure: 0.5, edges: false)"
        ));
        let scene = stage.seen([0., 8., 0.], [4., 4.]);
        let mut renderer = Renderer::default();
        let image = renderer.draw(&scene, 32, 32).unwrap();
        let i = 16 * 32 + 16;
        assert!(image.depth[i] < 1.);
        let [_, look, set, normal] = image.info[i];
        assert_eq!([look, set], [2, 1], "{style}");
        assert!(normal.abs_diff(230) <= 1, "{normal}");
        assert_eq!(image.sets[1], [0.5, 0., 1., 1.]);
    }
}

#[test]
fn seven_sets_reach_every_band_and_the_letters_buffers_are_released() {
    let fills = [1, 2, 3, 4, 5, 6, 7, 8, 2];
    let boxes: Vec<_> = (0..9)
        .map(|i| format!("Mesh(.box).position([0, {}, 0]).ascii(.water, fill: 0.{})", 4 - i, fills[i as usize]))
        .collect();
    let mut scene = Stage::nodes(&boxes.join("\n")).seen([0., 0., 8.], [1., 9.]);
    let (width, height) = (257, 279);
    let mut renderer = Renderer::default();
    let image = renderer.draw(&scene, width, height).unwrap();
    let sets: Vec<_> = (0..9).map(|i| image.info[(i * 31 + 15) * width + width / 2][2]).collect();
    assert_eq!(sets, [1, 2, 3, 4, 5, 6, 7, 0, 2]);
    assert_eq!(image.info.last().unwrap()[2], 2);
    assert_eq!(image.depth.last(), Some(&0.40625));
    assert!(renderer.bytes() >= width * height * 12);
    let empty = Scene { view: scene.view.clone(), ..Scene::default() };
    let image = renderer.draw(&empty, width, height).unwrap();
    assert!(image.depth.iter().all(|&depth| depth == 1.));
    assert!(image.info.iter().all(|&info| info == [255, 0, 0, 128]));
    assert_eq!(image.sets, [[1., 0., 0., 1.]; 8]);
    assert_eq!(image.tints, [[0.; 4]; 8]);
    scene.view.ascii = false;
    let image = renderer.draw(&scene, width, height).unwrap();
    assert!(image.info.is_empty() && image.depth.is_empty() && image.sets.is_empty() && image.tints.is_empty());
    let mut plain = Renderer::default();
    plain.draw(&scene, width, height).unwrap();
    assert!(renderer.bytes() < plain.bytes() + width * height);
    scene.view.ascii = true;
    renderer.draw(&scene, width, height).unwrap();
    renderer.release();
    assert_eq!(renderer.bytes(), 0);
}

#[test]
fn the_options_for_reading_keep_their_limits_and_the_forms_of_an_outline() {
    let plain = Config::default();
    assert_eq!(
        [
            plain.quiet,
            plain.outline,
            plain.focus,
            plain.ground_dim,
            plain.aerial
        ],
        [0., 0., 0.5, 0., 0.]
    );
    assert_eq!((plain.outline_color, plain.aerial_range), (None, None));
    let read = |options: &str, outline: Option<Input<'_>>| {
        let mut stage = Stage::new(&format!(
            "state line = null\nScene3D(camera: .ortho(size: 4)) {{ Mesh(.box) }}.ascii({options}).frame(height: 300)"
        ));
        if let Some(outline) = outline {
            stage
                .page
                .step(
                    &[Event::Set(SlotId(0), outline)],
                    &[],
                    Surface::default(),
                    &mut Host,
                )
                .unwrap();
        }
        stage.drawn(|_, style| {
            let config = &style.unwrap().config;
            let frame = Frame {
                config: config.clone(),
                ..Frame::default()
            };
            let [_, near, far, _] = frame.uniforms(Glyphs::default(), [1, 1])[12];
            (
                [
                    config.quiet,
                    config.outline,
                    config.focus,
                    config.ground_dim,
                    config.aerial,
                ],
                config.outline_color,
                [near, far],
            )
        })
    };
    let wild = "quiet: 5, outline: 3, focus: -1, groundDim: 2, aerial: 0 - 1, aerialRange: [50, 10], fog: [5, 40]";
    assert_eq!(read(wild, None), ([1., 1., 0., 1., 0.], None, [50., 50.01]));
    assert_eq!(read("fog: [5, 40]", None).2, [5., 40.]);
    assert_eq!(read("true", None).2, [12., 60.]);
    let color = Input::Text("#ff0000");
    let green = Input::Text("#00ff00");
    let numbers = [Input::Double(1.), Input::Double(2.), Input::Double(3.)];
    let pair = |strength| [green, Input::Double(strength)];
    for (outline, strength, drawn) in [
        (color, 1., Some(0xff00_00ff)),
        (Input::List(&pair(0.4)), 0.4, Some(0xff00_ff00)),
        (Input::List(&pair(9.)), 1., Some(0xff00_ff00)),
        (Input::List(&pair(f64::NEG_INFINITY)), 1., Some(0xff00_ff00)),
        (Input::Bool(true), 1., None),
        (Input::Bool(false), 0., None),
        (Input::Double(-2.), 0., None),
        (Input::List(&numbers), 0., None),
    ] {
        let ([_, found, ..], found_color, _) = read("outline: line", Some(outline));
        assert_eq!((found, found_color), (strength, drawn), "{outline:?}");
    }
}

#[test]
fn every_style_of_a_node_reaches_its_instance_and_water_and_grass_move() {
    let styles = ["water", "grass", "glow", "plain", "hero", "standard"];
    let nodes = styles
        .map(|style| format!("Mesh(.box).ascii(.{style})"))
        .join("\n")
        + "\nMesh(.box)\nMesh(.box).ascii(.hero, tint: \"#f2efe6\")";
    Stage::nodes(&nodes).drawn(|scene, _| {
        let surfaces = scene.instances.iter().map(|instance| &instance.surface);
        let drawn: Vec<_> = surfaces
            .map(|surface| [surface.ascii_style, surface.ascii_set])
            .collect();
        assert_eq!(
            drawn,
            [
                [1, 0],
                [2, 0],
                [3, 0],
                [4, 0],
                [5, 0],
                [0, 0],
                [0, 0],
                [5, 1]
            ]
        );
    });
    for style in styles {
        let mut stage = Stage::nodes(&format!("Mesh(.box).ascii(.{style})"));
        let view = stage.page.snapshot().unwrap();
        let frame = stage
            .scene
            .frame(&view, stage.root, 0., [64.; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        assert_eq!(frame.lively, ["water", "grass"].contains(&style), "{style}");
    }
}
