use crate::desktop_input::Screen;
use loom_render::{
    Frame,
    bindings::{PageScene, Prepared},
    geometry::Affine,
    list::{Revision, Surface, TextLine},
    page_images::{ImageAsset, PageImages},
    scene_drawing::SceneDrawing,
    software::{Bitmap, Glyph, GlyphMask, GlyphSource, PaintError, PictureSource, paint_with_pictures},
    step_fills::{Label, StepFills},
};
use loom_runtime::{
    display::{Shell, Step},
    layout::box_model::Size,
};

const ROWS: usize = 6;
const LETTER: f64 = 8.;

struct Ink {
    texts: Vec<String>,
}

impl PictureSource for Ink {
    fn pixels(&self, _: u32, draw: &mut dyn FnMut(Bitmap<'_>) -> Result<(), PaintError>) -> Result<(), PaintError> {
        draw(Bitmap::new(&[255, 0, 0, 255, 0, 0, 255, 255], 2, 1, 8).unwrap())
    }
}

impl GlyphSource for Ink {
    fn glyphs(
        &self,
        line: TextLine,
        scale: f32,
        draw: &mut dyn FnMut(Glyph<'_>) -> Result<(), PaintError>,
    ) -> Result<(), PaintError> {
        let [r, g, b, a] = line.tint.unwrap().to_be_bytes().map(|n| f32::from(n) / 255.);
        let text = &self.texts[line.block as usize];
        if text.trim().is_empty() {
            return Ok(());
        }
        let width = text.len() * LETTER as usize;
        let column = |x: usize| (text.as_bytes()[x / LETTER as usize] as usize * (x % LETTER as usize + 1)) as u8;
        let coverage: Vec<u8> = (0..width * ROWS).map(|i| column(i % width) | 1).collect();
        draw(
            GlyphMask {
                origin: [line.x, line.baseline - 8.].map(|v| (v * scale).round() as i32),
                width,
                coverage: &coverage,
                rgba: [r, g, b, a * line.opacity],
            }
            .into(),
        )
    }
}

#[derive(PartialEq)]
pub struct Picture {
    pub width: usize,
    pub pixels: Vec<[u8; 4]>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "a picture {} wide with {} pixels", self.width, self.pixels.len())
    }
}

impl Screen {
    pub fn fills(&self) -> Vec<(Shell, [f64; 4])> {
        let shown = self.page.snapshot().unwrap();
        let commands = &shown.display.drawing().unwrap().commands;
        let fills = commands.iter().filter_map(|command| match command.step {
            Step::Fill { shell, color } => Some((shell, color)),
            _ => None,
        });
        fills.collect()
    }

    pub fn picture(&mut self) -> Picture {
        let size = self.surface.viewport;
        self.drawn(|scene, page, _, ink| {
            let runtime = page.frame();
            let surface = Surface { width: size.width as f32, height: size.height as f32, scale: 1., effects: true };
            let layer = paint_with_pictures(surface, scene.list(), scene.frame(runtime), Some(ink), ink).unwrap();
            Picture { width: size.width as usize, pixels: layer.bgra().as_chunks::<4>().0.to_vec() }
        })
    }

    pub fn icons(&mut self) -> Vec<(String, Frame, f32)> {
        self.drawn(|scene, _, names, _| {
            let pictures = scene.list().pictures.iter();
            pictures.map(|drawn| (names[drawn.handle as usize].clone(), drawn.shape.frame, drawn.opacity)).collect()
        })
    }

    fn drawn<T>(&mut self, read: impl FnOnce(&SceneDrawing, &PageScene<'_>, &[String], &Ink) -> T) -> T {
        self.page.set_scene_only(true);
        self.surface.resources += 1;
        self.settle();
        let page = self.page.snapshot().unwrap();
        let size = self.surface.viewport;
        let (mut images, mut names) = (PageImages::default(), Vec::new());
        images
            .prepare(&page, Affine::IDENTITY, |request| {
                names.push(request.name.to_string());
                let size = Size { width: 16., height: 16. };
                let handle = names.len() as u32 - 1;
                Ok(Some(ImageAsset { handle, size, tint: request.tint_rgba, time: 0., grows: 1., viewport: None }))
            })
            .unwrap();
        let (mut steps, mut segments, mut texts) = (Vec::new(), Vec::new(), Vec::new());
        let mut label = |text: &str, letter: f64| {
            let shown = text.trim_matches('\u{200b}').to_owned();
            let width = shown.len() as f64 * letter;
            texts.push(shown);
            Ok(Label { block: texts.len() as u32 - 1, width, height: 14., ascent: 11. })
        };
        StepFills::prepare_pictured(&mut steps, &page, &images, |_, text, _, _| label(text, LETTER)).unwrap();
        StepFills::prepare_segments(&mut segments, &page, &images, |text, size, _, _| label(text, f64::from(size) / 2.)).unwrap();
        steps.append(&mut segments);
        let revision = Some((&images, Revision::from(&page)));
        let bindings = Prepared { layout: Some(page.layout), steps: &steps, image_rows: revision, ..Prepared::default() };
        let scene = PageScene::new(&page, bindings);
        let resources = scene.frame().resources;
        let bounds = Frame { width: size.width, height: size.height, ..Frame::default() };
        let drawing = SceneDrawing::new(page.display.drawing().unwrap(), bounds, resources, page.display).unwrap();
        read(&drawing, &scene, &names, &Ink { texts })
    }
}
