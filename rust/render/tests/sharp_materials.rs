#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_raster_3d::Renderer;
use loom_runtime::{
    access::AccessHost,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::{SlotId, Trust},
    page::{Page, Surface},
    session::{Event, Input},
};
use loom_scene_3d::{DocumentScene, NoPhysics, Rest, Trust as SceneTrust};
use std::collections::HashSet;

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
    surface: Surface,
    scene: DocumentScene,
    renderer: Renderer,
    root: usize,
    pixels: Vec<u8>,
    ticks: bool,
    lively: bool,
    dirty: bool,
}

impl Stage {
    fn new(turns: usize, color: &str, options: &str, rules: &str, trust: Trust) -> Self {
        let source = format!(
            "shader made \"\"\"\nLOOM_MATERIAL(made) {{\n    float sum = 0;\n    for (int i = 0; i < {turns}; i++) {{ for (int k = 0; k < {turns}; k++) {{ sum = sum * 0.5 + 0.25; }} }}\n    return half4(half3(({color}) * sum * 2), 1);\n}}\n\"\"\"\nstate side = 1\n{rules}\nScene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0]), background: \"#000000\"{options}) {{\n    Mesh(geometry: [\"positions\": [-1, -1, 0, 1, -1, 0, 1, 1, 0, -1, 1, 0], \"indices\": [0, 1, 2, 0, 2, 3]]).scale(side).material(.shader(\"made\"))\n}}.frame(width: 100, height: 100)"
        );
        let libraries = Libraries::standard();
        let compile_options = Options {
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
        let bytes = loom_compiler::compile(&source, &compile_options)
            .unwrap()
            .document
            .encoded()
            .unwrap();
        let surface = Surface {
            viewport: Size { width: 100., height: 100. },
            ..Surface::default()
        };
        let page = Page::open_owned(&bytes, trust, &[], &[], surface, &mut Host).unwrap();
        let snap = page.snapshot().unwrap();
        let ticks = snap.session.has_handler("tick");
        let root = DocumentScene::containers(snap.session, 0, None, 4)[0];
        let scene_trust = match trust {
            Trust::App => SceneTrust::App,
            Trust::User => SceneTrust::User,
            Trust::Untrusted => SceneTrust::Untrusted,
        };
        let mut scene = DocumentScene::new(scene_trust);
        scene.driver.raster_size = Some([100, 100]);
        let _ = scene
            .frame_session(snap.session, 1, root, 0., [100.; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        drop(snap);
        Self {
            page,
            surface,
            scene,
            renderer: Renderer::default(),
            root,
            pixels: Vec::new(),
            ticks,
            lively: false,
            dirty: true,
        }
    }

    fn advance(&mut self, seconds: f64) {
        let mut left = seconds;
        while left > 0. {
            let step = left.min(0.1);
            let snap = self.page.snapshot().unwrap();
            let frame = self
                .scene
                .frame_session(snap.session, 1, self.root, step, [100.; 2], &mut NoPhysics, &mut Rest)
                .unwrap();
            self.lively = frame.lively;
            left -= step;
        }
    }

    fn draw(&mut self) -> bool {
        if !self.dirty && !self.renderer.refining() {
            return false;
        }
        let refine = !self.dirty && self.renderer.refining();
        let snap = self.page.snapshot().unwrap();
        let frame = self
            .scene
            .frame_session(snap.session, 1, self.root, 0., [100.; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        self.lively = frame.lively;
        let image = if refine {
            self.renderer.refine_with_sprites(frame.picture).unwrap()
        } else {
            self.renderer.draw_progressive(frame.picture, 100, 100).unwrap()
        };
        self.pixels = image.pixels.to_vec();
        self.dirty = false;
        true
    }

    fn frame(&mut self) -> bool {
        if self.ticks || self.lively {
            self.advance(1. / 60.);
        }
        self.draw()
    }

    fn change(&mut self, side: f64) {
        self.page
            .step(&[Event::Set(SlotId(0), Input::Double(side))], &[], self.surface, &mut Host)
            .unwrap();
        self.dirty = true;
    }

    fn red(&self, x: usize, y: usize) -> i32 {
        i32::from(self.pixels[(y * 100 + x) * 4])
    }

    fn roughest(&self) -> f64 {
        let mut worst = 0.0f64;
        for y in 28..72 {
            for x in 28..72 {
                let ideal = ((x as f64 + 0.5) / 25. - 1.) * 127.5;
                worst = worst.max((f64::from(self.red(x, y)) - ideal).abs());
            }
        }
        worst
    }

    fn scene_time(&self) -> f64 {
        self.scene.driver.time
    }

    fn wants_clock(&self) -> bool {
        self.renderer.refining() || self.lively || self.ticks
    }
}

#[test]
fn a_picture_at_rest_gets_sharp_in_frames_of_limited_work_and_then_asks_for_no_more() {
    let mut stage = Stage::new(90, "surface.local.x * 0.5 + 0.5", "", "", Trust::User);
    assert!(stage.draw());
    assert!(stage.roughest() > 2.);
    let mut frames = 0;
    while stage.wants_clock() && frames < 100 {
        let time = stage.scene_time();
        assert!(stage.frame());
        assert_eq!(stage.scene_time(), time);
        frames += 1;
    }
    assert!(frames > 1 && frames < 20, "{frames}");
    assert!(stage.roughest() <= 1., "{}", stage.roughest());
    assert!(!stage.frame());
    assert!(!stage.wants_clock());
}

#[test]
fn a_picture_that_is_sharp_from_the_start_asks_for_no_frames() {
    let mut stage = Stage::new(8, "surface.local.x * 0.5 + 0.5", "", "", Trust::User);
    assert!(stage.draw());
    assert!(stage.roughest() <= 1., "{}", stage.roughest());
    assert!(!stage.wants_clock());
    assert!(!stage.draw());
}

#[test]
fn a_change_starts_again_within_the_limit_of_one_frame() {
    let mut stage = Stage::new(90, "surface.local.x * 0.5 + 0.5", "", "", Trust::User);
    assert!(stage.draw());
    assert!(stage.frame());
    for i in 0..4 {
        stage.change(0.99 - i as f64 / 100.);
        assert!(stage.draw());
    }
    while stage.wants_clock() {
        assert!(stage.frame());
    }
    let mut whole = Stage::new(90, "surface.local.x * 0.5 + 0.5", "", "", Trust::User);
    whole.change(0.96);
    assert!(whole.draw());
    while whole.wants_clock() {
        assert!(whole.frame());
    }
    assert_eq!(stage.pixels, whole.pixels);
}

#[test]
fn a_vignette_covers_the_picture_once_while_it_gets_sharp() {
    let sharp = |turns: usize, options: &str| {
        let mut stage = Stage::new(turns, "surface.local.x * 0.5 + 0.5", options, "", Trust::App);
        assert!(stage.draw());
        while stage.wants_clock() {
            assert!(stage.frame());
        }
        stage.pixels
    };
    let slow = sharp(90, ", vignette: 0.8");
    let quick = sharp(8, ", vignette: 0.8");
    let plain = sharp(8, "");
    assert_ne!(quick, plain);
    assert!(slow.iter().zip(&quick).all(|(&a, &b)| a.abs_diff(b) <= 1));
}

#[test]
fn all_bands_show_the_time_of_the_first_draw_though_the_clock_runs() {
    let mut stage = Stage::new(90, "u.time * 0.25", "", "on tick(seconds) { }", Trust::User);
    stage.advance(1.);
    assert!(stage.draw());
    let first = stage.red(50, 50);
    assert!(first > 0, "{first}");
    for _ in 0..40 {
        let _ = stage.frame();
    }
    assert!(stage.scene_time() > 0.6, "{}", stage.scene_time());
    let column: HashSet<i32> = (28..72).map(|y| stage.red(50, y)).collect();
    assert_eq!(column, HashSet::from([first]));
}

#[test]
fn the_picture_is_the_same_in_every_run() {
    let shots = || -> Vec<Vec<u8>> {
        let mut stage = Stage::new(90, "surface.local.x * 0.5 + 0.5", "", "", Trust::User);
        (0..3)
            .map(|_| {
                assert!(stage.frame());
                stage.pixels.clone()
            })
            .collect()
    };
    assert_eq!(shots(), shots());
}
