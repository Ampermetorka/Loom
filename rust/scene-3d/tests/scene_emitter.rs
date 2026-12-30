#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_raster_3d::{Renderer, Texture};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::SlotId,
    session::{Event, Input, Session},
};
use loom_scene_3d::{DocumentScene, NoPhysics, Rest, Trust, sprite};
use std::collections::{HashMap, HashSet};

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

struct Stage {
    session: Session<'static>,
    scene: DocumentScene,
    root: usize,
    renderer: Renderer,
    sprites: HashMap<String, Texture>,
    pixels: Vec<u8>,
    lively: bool,
}

impl Stage {
    fn new(nodes: &str, states: &str, paused: bool, linear: bool, trust: Trust) -> Self {
        let source = format!(
            "state still = {paused}\n{states}\nScene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0]), background: \"#0000ff\", shadows: false, linear: {linear}, paused: still) {{\n    {nodes}\n}}.frame(width: 96, height: 96)"
        );
        let libraries = Libraries::standard();
        let options = Options {
            trust: match trust {
                Trust::App => loom_compiler::Trust::App,
                Trust::User => loom_compiler::Trust::User,
                Trust::Untrusted => loom_compiler::Trust::Untrusted,
            },
            prelude: None,
            libraries: &libraries,
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        let bytes = loom_compiler::compile(&source, &options)
            .unwrap()
            .document
            .encoded()
            .unwrap()
            .leak();
        let session = match trust {
            Trust::App => Session::open(
                decode(bytes, DecodeProfile::Bundled).unwrap(),
                loom_runtime::model::Trust::App,
            )
            .unwrap(),
            Trust::User => {
                Session::open_restricted(bytes, loom_runtime::model::Trust::User, &[], &[]).unwrap()
            }
            Trust::Untrusted => {
                Session::open_restricted(bytes, loom_runtime::model::Trust::Untrusted, &[], &[])
                    .unwrap()
            }
        };
        let root = DocumentScene::containers(&session, 0, None, 4)[0];
        let mut scene = DocumentScene::new(trust);
        scene
            .frame_session(&session, 1, root, 0., [96.; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        Self {
            session,
            scene,
            root,
            renderer: Renderer::default(),
            sprites: HashMap::new(),
            pixels: Vec::new(),
            lively: false,
        }
    }

    fn slot(&self, name: &str) -> u32 {
        let doc = self.session.document();
        doc.slots
            .iter()
            .position(|s| doc.constants.string(s.name) == Some(name))
            .unwrap() as u32
    }

    fn set(&mut self, name: &str, value: Input<'_>) {
        let id = self.slot(name);
        self.session.step(&[Event::Set(SlotId(id), value)]).unwrap();
    }

    fn draw_step(&mut self, dt: f64) {
        let needed: Vec<String> = self.scene.emitter_images().map(str::to_owned).collect();
        for name in needed {
            let tex = self.sprites.get(&name);
            self.scene.driver.texture(&name, tex);
        }
        let frame = self
            .scene
            .frame_session(&self.session, 1, self.root, dt, [96.; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        self.lively = frame.lively;
        self.pixels = self.renderer.draw(frame.picture, 96, 96).unwrap().pixels.to_vec();
    }

    fn draw(&mut self) {
        self.draw_step(0.);
    }

    fn advance(&mut self, dt: f64) {
        self.draw_step(dt);
    }

    fn wants_clock(&self) -> bool {
        !self.scene.driver.paused && self.lively
    }

    fn pixel(&self, x: usize) -> [u8; 4] {
        let i = (48 * 96 + x) * 4;
        self.pixels[i..i + 4].try_into().unwrap()
    }
}

fn spark() -> Texture {
    sprite(1, 1, vec![0, 0, 255, 255]).unwrap()
}

#[test]
fn a_paused_scene_redraws_when_an_image_arrives_and_drops_the_old_image() {
    let mut stage = Stage::new(
        r#"Emitter3D(image: picture, rate: 2, life: 3, velocity: 0, size: 0.5, warmUp: 0.6).visible(shown)"#,
        "state picture = \"spark\"\nstate shown = true",
        true,
        false,
        Trust::App,
    );
    stage.draw();
    assert_eq!(stage.pixel(48), BLUE);
    assert!(!stage.wants_clock());

    let original = spark();
    stage.sprites.insert("spark".into(), original.clone());
    stage.draw();
    assert_eq!(stage.pixel(48), RED);
    assert_eq!(stage.pixel(24), BLUE);

    stage.set("picture", Input::Text("leaf"));
    stage.draw();
    assert_eq!(stage.pixel(48), BLUE);
    stage.sprites.insert("leaf".into(), sprite(1, 1, vec![0, 255, 0, 255]).unwrap());
    stage.draw();
    assert_eq!(stage.pixel(48), GREEN);
    stage.sprites.insert("leaf".into(), original);
    stage.draw();
    assert_eq!(stage.pixel(48), RED);

    stage.set("shown", Input::Bool(false));
    stage.set("still", Input::Bool(false));
    stage.draw();
    assert_eq!(stage.pixel(48), BLUE);
    assert!(!stage.wants_clock());
    stage.set("shown", Input::Bool(true));
    stage.draw();
    assert_eq!(stage.pixel(48), RED);
    assert!(stage.wants_clock());
}

#[test]
fn the_clock_pauses_resumes_and_stops_after_the_last_particle() {
    let mut stage = Stage::new(
        r#"Emitter3D(image: "spark", rate: births, life: 0.6, velocity: 2, direction: [1, 0, 0], size: 0.18, warmUp: 0.6)"#,
        "state births = 2",
        false,
        false,
        Trust::App,
    );
    stage.sprites.insert("spark".into(), spark());
    stage.draw();
    assert!(stage.wants_clock());
    assert_eq!(stage.pixel(53), RED);

    stage.set("still", Input::Bool(true));
    stage.set("births", Input::Int(0));
    stage.draw();
    assert!(!stage.wants_clock());
    stage.advance(0.1);
    assert_eq!(stage.pixel(53), RED);

    stage.set("still", Input::Bool(false));
    stage.draw();
    assert!(stage.wants_clock());
    for _ in 0..3 {
        stage.advance(0.1);
    }
    assert_eq!(stage.pixel(53), BLUE);
    assert_eq!(stage.pixel(67), RED);
    for _ in 0..3 {
        stage.advance(0.1);
    }
    assert_eq!(stage.pixel(67), BLUE);
    assert!(!stage.wants_clock());
}

#[test]
fn inactive_sprites_do_not_keep_missing_images_ticking() {
    let mut stage = Stage::new(
        r#"Emitter3D(image: "spark", rate: 0, life: 3)
        Emitter3D(image: "missing", rate: 2, life: 3, warmUp: 0.6)"#,
        "",
        false,
        false,
        Trust::App,
    );
    let image = spark();
    stage.sprites.insert("spark".into(), image.clone());
    stage.draw();
    assert!(!stage.wants_clock());
    stage.sprites.insert("missing".into(), image);
    stage.draw();
    assert!(stage.wants_clock());
}

#[test]
fn particles_behind_glyphs_show_through_the_holes_only() {
    let mut stage = Stage::new(
        r##"Light(.ambient, intensity: 1.25)
        Mesh(.box).size([2, 2, 0.1]).position([0, 0, 1]).material(.glyphs("#00ff00", alphabet: "A", ink: 1, grain: 0, cutout: 0.5, scale: 4))
        Emitter3D(image: "spark", rate: 2, life: 3, velocity: 0, size: 0.5, warmUp: 0.6)"##,
        "",
        true,
        false,
        Trust::App,
    );
    stage.sprites.insert("spark".into(), spark());
    stage.scene.driver.glyph_mask = Some(|_, [w, h], _| {
        Some((0..w * h).map(|i| if i % w < w / 2 { 255 } else { 0 }).collect())
    });
    stage.draw();
    assert_eq!(stage.pixel(46), RED);
    assert_eq!(stage.pixel(50), GREEN);
    assert!(!stage.wants_clock());
}

#[test]
fn linear_emitters_add_light_before_encoding() {
    let mut stage = Stage::new(
        r#"Emitter3D(image: "spark", rate: 2, life: 9, velocity: 0, size: 0.5, intensity: 0.25, blend: .additive, warmUp: 1.2)"#,
        "",
        true,
        true,
        Trust::App,
    );
    stage.sprites.insert("spark".into(), spark());
    stage.draw();
    let result = stage.pixel(48);
    assert!(result[0].abs_diff(188) <= 2, "{result:?}");
    assert_eq!(result[2], 255);
}

#[test]
fn linear_emitters_average_light_at_the_edge_of_a_sprite() {
    for linear in [false, true] {
        let mut stage = Stage::new(
            r#"Emitter3D(image: "spark", rate: 2, life: 3, velocity: 0, size: 0.4375, warmUp: 0.6)"#,
            "",
            true,
            linear,
            Trust::App,
        );
        stage.sprites.insert("spark".into(), spark());
        stage.draw();
        assert_eq!(stage.pixel(57), RED);
        let edge = stage.pixel(58);
        let expected = if linear { 188 } else { 128 };
        assert!(edge[0].abs_diff(expected) <= 1, "{linear} {edge:?}");
        assert!(edge[2].abs_diff(expected) <= 1, "{linear} {edge:?}");
        assert_eq!(edge[3], 255);
        assert_eq!(stage.pixel(59), BLUE);
    }
}

#[test]
fn only_alpha_blending_attenuates_the_background() {
    let mut stage = Stage::new(
        r#"Emitter3D(image: "spark", rate: 2, life: 3, velocity: 0, size: 0.5, warmUp: 0.6, blend: .alpha).position([-1, 0, 0])
        Emitter3D(image: "spark", rate: 2, life: 3, velocity: 0, size: 0.5, warmUp: 0.6, blend: .additive).position([1, 0, 0])"#,
        "",
        true,
        false,
        Trust::App,
    );
    stage.sprites.insert("spark".into(), sprite(1, 1, vec![0, 0, 128, 128]).unwrap());
    stage.draw();
    let alpha = stage.pixel(24);
    let additive = stage.pixel(72);
    assert!(alpha[0].abs_diff(128) <= 1, "{alpha:?}");
    assert!(alpha[2].abs_diff(127) <= 1, "{alpha:?}");
    assert!(additive[0].abs_diff(128) <= 1, "{additive:?}");
    assert_eq!(additive[2], 255);
    assert_eq!(alpha[3], 255);
    assert_eq!(additive[3], 255);
}

#[test]
fn only_the_nearer_box_occludes_the_sprite() {
    let mut stage = Stage::new(
        r##"Mesh(.box).material(.unlit("#00ff00")).position([-0.5, 0, 2])
        Mesh(.box).material(.unlit("#00ff00")).position([0.5, 0, -2])
        Emitter3D(image: "spark", rate: 2, life: 3, velocity: 0, size: 0.8, warmUp: 0.6)"##,
        "",
        true,
        false,
        Trust::App,
    );
    stage.sprites.insert("spark".into(), spark());
    stage.draw();
    assert_eq!(stage.pixel(36), GREEN);
    assert_eq!(stage.pixel(60), RED);
    assert_eq!(stage.pixel(70), GREEN);
}

#[test]
fn particles_change_no_color_beside_them() {
    let mut stage = Stage::new(
        r##"Light(.directional, direction: [-0.4, -0.6, -1])
        Light(.point, color: "#ffb070", range: 8).position([1, 1, 3])
        Mesh(.sphere).size(3).material(.pbr("#5f8fb0", roughness: 0.4))
        for i in range(6) key i {
            Mesh(.box).size(0.5).position([i * 0.4 - 0.6, i * 0.5 - 1.3, 2]).rotation([20, i * 15, i * 10]).material(.pbr("#b07a43", roughness: 0.2))
        }
        Emitter3D(image: "left", rate: 2, life: 3, velocity: 0, size: 2, warmUp: 0.6).position([0, 0, 5])"##,
        "",
        true,
        false,
        Trust::App,
    );
    stage.draw();
    let without = stage.pixels.clone();
    let mut bgra = vec![0u8; 16];
    bgra[..4].copy_from_slice(&[0, 0, 255, 255]);
    stage.sprites.insert("left".into(), sprite(4, 1, bgra).unwrap());
    stage.draw();
    let with = stage.pixels.clone();
    assert_eq!(stage.pixel(8), RED);
    let mut colors = HashSet::new();
    let mut changed = 0;
    for y in 0..96 {
        for x in 40..96 {
            let i = (y * 96 + x) * 4;
            colors.insert([without[i], without[i + 1], without[i + 2], without[i + 3]]);
            if with[i..i + 4] != without[i..i + 4] {
                changed += 1;
            }
        }
    }
    assert!(colors.len() > 1000, "{}", colors.len());
    assert_eq!(changed, 0);
}

#[test]
fn the_clock_advances_through_the_cells_of_one_image() {
    let mut stage = Stage::new(
        r#"Emitter3D(image: "sheet", frames: [2, 1], fps: 2, rate: 1, life: 3, velocity: 0, size: 0.5, warmUp: 1.05)"#,
        "",
        false,
        false,
        Trust::App,
    );
    stage.sprites.insert(
        "sheet".into(),
        sprite(
            4,
            1,
            vec![0, 0, 255, 255, 0, 0, 255, 255, 0, 255, 0, 255, 0, 255, 0, 255],
        )
        .unwrap(),
    );
    stage.draw();
    assert!(stage.pixel(48)[0] > 200);
    assert!(stage.pixel(48)[1] < 60);
    for _ in 0..5 {
        stage.advance(0.1);
    }
    assert!(stage.pixel(48)[1] > 200);
    assert!(stage.pixel(48)[0] < 60);
}
