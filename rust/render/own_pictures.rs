use super::{super::derived_from_file, HostPicture, still};
use loom_render::{
    Frame,
    list::{Surface, Trust},
    text::{NamedPicture, PictureSource},
    software::vector_pixels,
    vector::{VectorLimits, VectorPicture},
};
use std::{cell::RefCell, collections::HashMap, path::PathBuf};

const LARGEST_SIDE: f64 = 4096.;
const LARGEST_AREA: f64 = 8_388_608.;
const ABSENT: u8 = 1;
const FAILED: u8 = 2;

struct Painted {
    asked: ([f64; 2], f64, u32),
    image: still::DerivedImage,
    natural: [f64; 2],
}

struct Own {
    source: PictureSource,
    files: RefCell<HashMap<PathBuf, Option<(still::DerivedImage, [f64; 2])>>>,
    vectors: RefCell<HashMap<String, Painted>>,
}

impl Drop for Own {
    fn drop(&mut self) {
        for (image, _) in self.files.get_mut().drain().filter_map(|(_, file)| file) {
            still::loom_image_close_derived(image);
        }
        for (_, painted) in self.vectors.get_mut().drain() {
            still::loom_image_close_derived(painted.image);
        }
    }
}

thread_local! {
    static OWN: RefCell<Option<Own>> = const { RefCell::new(None) };
}

#[cfg_attr(not(feature = "desktop-tools"), allow(dead_code))]
pub fn set_own(source: Option<PictureSource>) {
    let own = source.map(|source| Own { source, files: RefCell::default(), vectors: RefCell::default() });
    drop(OWN.replace(own));
}

pub(super) fn is_set() -> bool {
    OWN.with_borrow(Option::is_some)
}

pub(super) fn answer(name: &str, size: [f64; 2], scale: f64, current: u32) -> Option<HostPicture> {
    OWN.with_borrow(|own| {
        let own = own.as_ref()?;
        let missing = |miss| HostPicture { miss, ..HostPicture::default() };
        Some(match (own.source)(name) {
            None => missing(ABSENT),
            Some(NamedPicture::Waiting) => HostPicture::default(),
            Some(NamedPicture::File { path, scale }) => own.file(path, scale).unwrap_or(missing(FAILED)),
            Some(NamedPicture::Vector(source)) => own.vector(name, &source, (size, scale, current)).unwrap_or(missing(FAILED)),
        })
    })
}

impl Own {
    fn file(&self, path: PathBuf, scale: f64) -> Option<HostPicture> {
        let mut files = self.files.borrow_mut();
        let read = |path: &PathBuf| derived_from_file(path.to_str()?);
        let (image, [width, height]) = (*files.entry(path).or_insert_with_key(read))?;
        Some(HostPicture { id: image.id, width: width / scale, height: height / scale, ..HostPicture::default() })
    }

    fn vector(&self, name: &str, source: &[u8], asked: ([f64; 2], f64, u32)) -> Option<HostPicture> {
        let mut vectors = self.vectors.borrow_mut();
        if vectors.get(name).is_none_or(|painted| painted.asked != asked) {
            let next = paint(source, asked)?;
            if let Some(old) = vectors.insert(name.to_owned(), next) {
                still::loom_image_close_derived(old.image);
            }
        }
        let painted = vectors.get(name)?;
        let made = still::copied(painted.image.id)?;
        let [width, height] = painted.natural;
        Some(HostPicture { id: made.id, ticket: made.ticket, width, height, template: true, ..HostPicture::default() })
    }
}

fn paint(source: &[u8], asked: ([f64; 2], f64, u32)) -> Option<Painted> {
    let (size, scale, current) = asked;
    let picture = VectorPicture::decode(source, &VectorLimits::APP).ok()?;
    let natural = [picture.width, picture.height].map(f64::from);
    let [w, h] = natural;
    let grows = if size == [0.; 2] { 1. } else { (size[0] / w).max(size[1] / h) };
    let factor = (grows * scale).min(LARGEST_SIDE / w.max(h)).min((LARGEST_AREA / (w * h)).sqrt());
    if !factor.is_finite() || factor <= 0. {
        return None;
    }
    let [width, height] = natural.map(|side| (side * factor).round().max(1.));
    let surface = Surface { width: width as f32, height: height as f32, scale: 1., effects: true };
    let color = current.to_be_bytes().map(|channel| f64::from(channel) / 255.);
    let frame = Frame { width, height, ..Frame::default() };
    let pixels = vector_pixels(surface, &picture, frame, color, None, Trust::App).ok()?;
    let image = still::loom_image_derive(pixels.as_slice().into(), width as u32);
    (image.id != 0).then_some(Painted { asked, image, natural })
}
