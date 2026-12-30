#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_raster_3d::{Renderer, Texture};
use loom_render::scene_pictures::ScenePictures;
use loom_runtime::{
    access::AccessHost,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::{SlotId, Trust},
    page::{Page, Surface},
    session::{Event, Input, Session},
};
use loom_scene_3d::{DocumentScene, NoPhysics, Rest, Trust as SceneTrust};
use std::cell::Cell;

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

fn compile_stage(
    nodes: &str,
    states: &str,
    eye: &str,
    lights: &str,
    trust: loom_compiler::Trust,
) -> Vec<u8> {
    let source = format!(
        r##"
state stopped = false
state linearLight = false
state gustLevel = 1
{states}
Scene3D(camera: .ortho(size: 4, position: {eye}, target: [0, 0, 0]), background: "#000000", paused: stopped, linear: linearLight, gust: gustLevel) {{
    {lights}
    {nodes}
}}.frame(width: 96, height: 96)
"##
    );
    let options = Options {
        trust,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(&source, &options)
        .unwrap()
        .document
        .encoded()
        .unwrap()
}

fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 3] {
    let i = (y * 96 + x) * 4;
    [pixels[i], pixels[i + 1], pixels[i + 2]]
}

fn solid_mask(_: char, [w, h]: [usize; 2], _: bool) -> Option<Vec<u8>> {
    Some(vec![255u8; w * h])
}

thread_local! {
    static COUNT: Cell<usize> = const { Cell::new(0) };
    static SAW_ARROW_BOLD: Cell<bool> = const { Cell::new(false) };
}

fn half_arrow_bold_mask(ch: char, [w, h]: [usize; 2], bold: bool) -> Option<Vec<u8>> {
    if ch == '↑' && bold {
        SAW_ARROW_BOLD.with(|f| f.set(true));
    }
    Some((0..w * h).map(|i| if i % w < w / 2 { 255 } else { 0 }).collect())
}

fn counting_solid_mask(_: char, [w, h]: [usize; 2], _: bool) -> Option<Vec<u8>> {
    COUNT.with(|c| c.set(c.get() + 1));
    Some(vec![255u8; w * h])
}

#[test]
fn ink_writes_depth_between_geometry_and_sprites_but_empty_texels_do_not() {
    SAW_ARROW_BOLD.with(|f| f.set(false));
    let bytes = compile_stage(
        r##"
        Mesh(.box).size([1, 0.3, 0.2]).position([0, 0.45, 2]).material(.unlit("#0000ff"))
        GlyphGrass(area: [1, 1], density: 1, height: 1, patches: 0, sway: 0, colors: ["#00ff00"], glyphs: "↑", weight: "bold").position([0.5, -0.5, 0.5])
        Emitter3D(image: "spark", rate: 2, life: 3, velocity: 0, size: 0.8, warmUp: 0.6).position([0, 0, -1])
        "##,
        "",
        "[0, 0, 10]",
        "Light(.ambient, intensity: 1)",
        loom_compiler::Trust::App,
    );
    let surface = Surface {
        viewport: Size { width: 96., height: 96. },
        ..Surface::default()
    };
    let mut page = Page::open_owned(&bytes, Trust::App, &[], &[], surface, &mut Host).unwrap();
    let mut scenes = ScenePictures::default();
    scenes.glyph_mask = Some(half_arrow_bold_mask);
    let red = Texture::sprite(1, 1, vec![255, 0, 0, 255]).unwrap();
    let draw = |scenes: &mut ScenePictures, page: &Page<'_>| {
        assert!(
            scenes
                .prepare_with_sprites(
                    &page.snapshot().unwrap(),
                    1.,
                    true,
                    |_, _| Ok(None),
                    |_| Some(red.clone()),
                    |_| Ok(None),
                )
                .unwrap()
        );
        scenes.images()[0].pixels.to_vec()
    };
    let first = draw(&mut scenes, &page);
    assert!(SAW_ARROW_BOLD.with(|f| f.get()));
    assert_eq!(pixel(&first, 43, 37), [0, 0, 255]);
    assert!(pixel(&first, 43, 48)[1] > 120);
    assert_eq!(pixel(&first, 53, 48), [255, 0, 0]);

    page.step(&[Event::Set(SlotId(1), Input::Bool(true))], &[], surface, &mut Host)
        .unwrap();
    let linear = draw(&mut scenes, &page);
    assert_eq!(pixel(&linear, 43, 48), [255, 0, 0]);

    page.step(&[Event::Set(SlotId(1), Input::Bool(false))], &[], surface, &mut Host)
        .unwrap();
    let restored = draw(&mut scenes, &page);
    assert!(pixel(&restored, 43, 48)[1] > 120);
}

#[test]
fn visible_sway_and_live_height_reuse_the_mask_and_pause() {
    COUNT.with(|c| c.set(0));
    let bytes = compile_stage(
        r#"
        GlyphGrass(area: [3, 3], density: 6, height: 0.7, patches: 0, sway: breeze, glyphs: "|", live: ["rate": rate, "wind": 0]).visible(shown)
        "#,
        "state breeze = 3\nstate shown = true\nstate rate = 0",
        "[0, 0, 10]",
        "Light(.ambient, intensity: 1)",
        loom_compiler::Trust::User,
    );
    let mut surface = Surface {
        viewport: Size { width: 96., height: 96. },
        ..Surface::default()
    };
    let mut page = Page::open_owned(&bytes, Trust::User, &[], &[], surface, &mut Host).unwrap();
    let mut scenes = ScenePictures::default();
    scenes.glyph_mask = Some(counting_solid_mask);

    for live in [false, true] {
        if live {
            page.step(
                &[
                    Event::Set(SlotId(3), Input::Int(0)),
                    Event::Set(SlotId(5), Input::Int(2)),
                ],
                &[],
                surface,
                &mut Host,
            )
            .unwrap();
        }
        assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap());
        assert!(page.snapshot().unwrap().session.scene_moving());
        let first = scenes.images()[0].pixels.to_vec();
        surface.now += 0.1;
        page.step(&[], &[], surface, &mut Host).unwrap();
        assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap());
        assert_ne!(first, scenes.images()[0].pixels.as_ref());
    }
    assert_eq!(COUNT.with(|c| c.get()), 1);

    page.step(&[Event::Set(SlotId(0), Input::Bool(true))], &[], surface, &mut Host)
        .unwrap();
    assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap());
    assert!(!page.snapshot().unwrap().session.scene_moving());
    let paused_pixels = scenes.images()[0].pixels.to_vec();
    surface.now += 0.1;
    page.step(&[], &[], surface, &mut Host).unwrap();
    scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap();
    assert_eq!(scenes.images()[0].pixels.as_ref(), paused_pixels.as_slice());

    page.step(
        &[
            Event::Set(SlotId(0), Input::Bool(false)),
            Event::Set(SlotId(4), Input::Bool(false)),
        ],
        &[],
        surface,
        &mut Host,
    )
    .unwrap();
    assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap());
    assert!(!page.snapshot().unwrap().session.scene_moving());
    assert_eq!(pixel(&scenes.images()[0].pixels, 48, 48), [0, 0, 0]);

    scenes = ScenePictures::default();
    assert_eq!(scenes.raster_bytes(), 0);
}

#[test]
fn closing_a_hole_reveals_a_grass_blade() {
    let bytes = compile_stage(
        r#"
        GlyphGrass(area: [1, 1], density: 1, height: 1, patches: 0, sway: 0, holes: holes).position([0.5, -0.5, 0.5])
        "#,
        "state holes = [[-0.5, -0.5, 1]]",
        "[0, 0, 10]",
        "Light(.ambient, intensity: 1)",
        loom_compiler::Trust::User,
    );
    let surface = Surface {
        viewport: Size { width: 96., height: 96. },
        ..Surface::default()
    };
    let mut page = Page::open_owned(&bytes, Trust::User, &[], &[], surface, &mut Host).unwrap();
    let mut scenes = ScenePictures::default();
    scenes.glyph_mask = Some(solid_mask);
    assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap());
    assert_eq!(pixel(&scenes.images()[0].pixels, 48, 58), [0, 0, 0]);

    page.step(&[Event::Set(SlotId(3), Input::List(&[]))], &[], surface, &mut Host)
        .unwrap();
    assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap());
    assert!(pixel(&scenes.images()[0].pixels, 48, 58)[1] > 0);
    assert!(!page.snapshot().unwrap().session.scene_moving());
}

#[test]
fn dense_grass_covers_every_quadrant_and_leaves_room_for_another_field() {
    let bytes = compile_stage(
        r##"
        GlyphGrass(area: [4, 4], density: 100, height: 1, patches: 0, sway: 0, colors: ["#00ff00"])
        GlyphGrass(area: [1, 1], density: 1, height: 1, patches: 0, sway: 0, colors: ["#ff0000"]).position([0.5, 2, 0.5])
        "##,
        "",
        "[0, 8, 0]",
        "Light(.ambient, intensity: 1)",
        loom_compiler::Trust::User,
    );
    let surface = Surface {
        viewport: Size { width: 96., height: 96. },
        ..Surface::default()
    };
    let page = Page::open_owned(&bytes, Trust::User, &[], &[], surface, &mut Host).unwrap();
    let mut scenes = ScenePictures::default();
    scenes.glyph_mask = Some(solid_mask);
    assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap());
    let first = scenes.images()[0].pixels.to_vec();
    for y in [0, 48] {
        for x in [0, 48] {
            let mut green = 0;
            for row in y..y + 48 {
                for column in x..x + 48 {
                    if pixel(&first, column, row)[1] > 40 {
                        green += 1;
                    }
                }
            }
            assert!(green > 250, "quadrant ({x}, {y}) green={green}");
        }
    }
    assert!(pixel(&first, 48, 38)[0] > 100);

    scenes = ScenePictures::default();
    scenes.glyph_mask = Some(solid_mask);
    assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap());
    assert_eq!(scenes.images()[0].pixels.as_ref(), first.as_slice());
}

#[test]
fn calm_grass_and_swaying_meshes_use_the_same_gust() {
    let bytes = compile_stage(
        r#"
        Mesh(.box).size([0.2, 1, 0.2]).position([-1, 0, 0]).sway().id("plant")
        GlyphGrass(area: [1, 1], density: 1, height: 1, patches: 0).position([0.5, -0.5, 0.5])
        "#,
        "",
        "[0, 0, 10]",
        "Light(.ambient, intensity: 1)",
        loom_compiler::Trust::User,
    );
    let mut session = Session::open_restricted(&bytes, Trust::User, &[], &[]).unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let plant_key = session.instances()[root + 2].identity.0;
    let mut scene = DocumentScene::new(SceneTrust::User);
    scene.driver.glyph_mask = Some(solid_mask);
    let mut renderer = Renderer::default();

    session.step(&[Event::Set(SlotId(2), Input::Int(0))]).unwrap();
    let frame = scene
        .frame_session(&session, 1, root, 0., [96.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    let calm = renderer.draw(frame.picture, 96, 96).unwrap().pixels.to_vec();

    let frame = scene
        .frame_session(&session, 1, root, 0.1, [96.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    let id = frame.snapshot.authored(plant_key).unwrap();
    let world = frame.snapshot.get(id).unwrap().world;
    assert_eq!(world[1][0], 0.);
    assert_eq!(world[1][2], 0.);
    assert_eq!(renderer.draw(frame.picture, 96, 96).unwrap().pixels, calm.as_slice());

    session.step(&[Event::Set(SlotId(2), Input::Int(2))]).unwrap();
    scene
        .frame_session(&session, 1, root, 0., [96.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    let mut last_pixels = Vec::new();
    let mut last_world = [[0.; 4]; 4];
    for _ in 0..4 {
        let frame = scene
            .frame_session(&session, 1, root, 0.1, [96.; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        let id = frame.snapshot.authored(plant_key).unwrap();
        last_world = frame.snapshot.get(id).unwrap().world;
        last_pixels = renderer.draw(frame.picture, 96, 96).unwrap().pixels.to_vec();
    }
    assert!(last_world[1][0] > 0.);
    assert!(scene.driver.phases.gust < 2.);
    assert_ne!(last_pixels, calm);
}

#[test]
fn moving_a_dense_strip_releases_its_old_band() {
    let bytes = compile_stage(
        r#"
        GlyphGrass(area: [8, 8], density: 100, height: 0.02, patches: 0, sway: 0).scale([0.02, 1, 0.02]).position([0, y, 0])
        "#,
        "state y = 1.0",
        "[0, 0, 10]",
        "Light(.ambient, intensity: 1)",
        loom_compiler::Trust::User,
    );
    let surface = Surface {
        viewport: Size { width: 96., height: 96. },
        ..Surface::default()
    };
    let mut page = Page::open_owned(&bytes, Trust::User, &[], &[], surface, &mut Host).unwrap();
    let mut scenes = ScenePictures::default();
    scenes.glyph_mask = Some(solid_mask);
    assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap());

    page.step(&[Event::Set(SlotId(3), Input::Double(-1.))], &[], surface, &mut Host)
        .unwrap();
    assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap());
    let moved = scenes.raster_bytes();

    page.step(&[Event::Set(SlotId(3), Input::Double(-0.9))], &[], surface, &mut Host)
        .unwrap();
    assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap());
    assert!(scenes.raster_bytes() + 4096 * 4 < moved);
}

#[test]
fn only_ink_receives_the_directional_shadow() {
    let bytes = compile_stage(
        r##"
        Mesh(.box).size([1.2, 0.5, 2]).position([-1.5, 1.5, 0]).material(.unlit("#ff0000")).receiveShadow(false)
        GlyphGrass(area: [1, 1], density: 1, height: 1, patches: 0, sway: 0, colors: ["#00ff00"]).position([0.5, 0, 0.5]).receiveShadow(receives)
        "##,
        "state receives = true",
        "[0, 8, 0]",
        "Light(.ambient, intensity: 0.1) Light(.directional, intensity: 0.9, direction: [1, -1, 0], shadow: true)",
        loom_compiler::Trust::User,
    );
    let surface = Surface {
        viewport: Size { width: 96., height: 96. },
        ..Surface::default()
    };
    let mut page = Page::open_owned(&bytes, Trust::User, &[], &[], surface, &mut Host).unwrap();
    let mut scenes = ScenePictures::default();
    scenes.glyph_mask = Some(solid_mask);
    assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap());
    let in_shade = pixel(&scenes.images()[0].pixels, 48, 38)[1];

    page.step(&[Event::Set(SlotId(3), Input::Bool(false))], &[], surface, &mut Host)
        .unwrap();
    assert!(scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap());
    let lit = pixel(&scenes.images()[0].pixels, 48, 38)[1];
    assert!(i32::from(lit) - i32::from(in_shade) > 50, "lit={lit} in_shade={in_shade}");
    assert!(!page.snapshot().unwrap().session.scene_moving());
}
