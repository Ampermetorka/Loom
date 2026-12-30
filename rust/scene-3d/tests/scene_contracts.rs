#![forbid(unsafe_code)]
use loom_compiler::{Options, libraries::Libraries};
use loom_raster_3d::{
    Renderer, Texture,
    metal::{self, Command, Draw, Frames, Shot},
};
use loom_runtime::{binary::DecodeProfile, document::decode, session::Session};
use loom_scene_3d::{DocumentScene, NoPhysics, Rest, Trust};
use std::sync::Arc;

#[path = "scene_contracts/documents.rs"]
mod documents;
#[path = "scene_contracts/focus.rs"]
mod focus;
#[path = "scene_contracts/geometry.rs"]
mod geometry;
#[path = "scene_contracts/letters.rs"]
mod letters;
#[path = "scene_contracts/lighting.rs"]
mod lighting;
#[path = "scene_contracts/linear.rs"]
mod linear;
#[path = "scene_contracts/models.rs"]
mod models;
#[path = "scene_contracts/shaders.rs"]
mod shaders;
#[path = "scene_contracts/surfaces.rs"]
mod surfaces;
#[path = "scene_contracts/weather.rs"]
mod weather;

fn document(source: &str) -> Result<loom_compiler::Document, String> {
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let product = loom_compiler::compile(source, &options).map_err(|error| format!("{error:?}"))?;
    Ok(product.document)
}

fn compile(source: &str) -> Result<Vec<u8>, String> {
    Ok(document(source)?.encoded().unwrap())
}

fn open(source: &str) -> Session<'static> {
    let bytes = compile(source).unwrap();
    let doc = decode(&bytes, DecodeProfile::Bundled).unwrap().into_owned();
    Session::open(doc, loom_runtime::model::Trust::App).unwrap()
}

struct Stage {
    session: Session<'static>,
    scene: DocumentScene,
    root: usize,
    frames: Frames,
}

struct Picture {
    draw: Arc<Draw>,
    pixels: Vec<u8>,
    width: usize,
    lively: bool,
}

impl Picture {
    fn at(&self, x: usize, y: usize) -> [u8; 4] {
        let start = 4 * (y * self.width + x);
        self.pixels[start..start + 4].try_into().unwrap()
    }
    fn vector(&self, offset: usize) -> [f32; 4] {
        std::array::from_fn(|i| {
            let at = offset + 4 * i;
            f32::from_le_bytes(self.draw.bytes()[at..at + 4].try_into().unwrap())
        })
    }
    fn uniform(&self, slot: usize) -> [f32; 4] {
        self.vector(16 * slot)
    }
    fn cards(&self) -> Vec<usize> {
        self.draw
            .commands()
            .iter()
            .filter_map(|command| match command {
                Command::Draw {
                    vertices: 6,
                    instances,
                } => Some(*instances),
                _ => None,
            })
            .collect()
    }
}

impl Stage {
    fn new(source: &str) -> Self {
        let session = open(source);
        let root = DocumentScene::containers(&session, 0, None, 4)[0];
        let mut scene = DocumentScene::new(Trust::App);
        scene.driver.glyph_mask = Some(mask);
        Self {
            session,
            root,
            scene,
            frames: Frames::default(),
        }
    }

    fn at_time(&mut self, time: f64) -> Picture {
        self.scene.driver.time = time;
        self.render(0., [480, 360])
    }

    fn render(&mut self, elapsed: f64, size: [usize; 2]) -> Picture {
        let frame = self
            .scene
            .frame_session(
                &self.session,
                1,
                self.root,
                elapsed,
                size.map(|n| n as f32 / 2.),
                &mut NoPhysics,
                &mut Rest,
            )
            .unwrap();
        let shot = Shot {
            size,
            ..Shot::default()
        };
        let draw = self.frames.draw(frame.picture, &shot).unwrap().clone();
        metal::check(draw.commands(), draw.bytes().len(), draw.resources()).unwrap();
        let [width, height] = size;
        let pixels = Renderer::default()
            .draw(frame.picture, width, height)
            .unwrap()
            .pixels
            .to_vec();
        Picture {
            draw,
            pixels,
            width,
            lively: frame.lively,
        }
    }
}

fn mask(letter: char, [width, height]: [usize; 2], bold: bool) -> Option<Vec<u8>> {
    Some(
        (0..width * height)
            .map(|i| {
                let x = i % width;
                let y = i / width;
                let ink = match letter {
                    '█' | '▓' => true,
                    '.' => x.abs_diff(width / 2) < 4 && y.abs_diff(height / 2) < 5,
                    '₿' => x < width / 2,
                    _ => (x + y + letter as usize * 7) % 37 < if bold { 24 } else { 18 },
                };
                if ink { 255 } else { 0 }
            })
            .collect(),
    )
}

fn luma(pixel: &[u8]) -> i32 {
    pixel[..3].iter().map(|&v| i32::from(v)).sum()
}
