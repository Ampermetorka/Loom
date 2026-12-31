use super::{super::derived_from_file, HostPicture, still};
use loom_bridge::{PictureRect, VectorPlacement};
use loom_render::{
    Frame,
    text::{NamedPicture, PictureLook, PictureSource, PlateCorner},
    vector::{VectorLimits, VectorPicture, fit},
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
            Some(NamedPicture::Vector(source, look)) => own.vector(name, &source, look, (size, scale, current)).unwrap_or(missing(FAILED)),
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

    fn vector(&self, name: &str, source: &[u8], look: PictureLook, asked: ([f64; 2], f64, u32)) -> Option<HostPicture> {
        let mut vectors = self.vectors.borrow_mut();
        if vectors.get(name).is_none_or(|painted| painted.asked != asked) {
            let next = paint(source, look, asked)?;
            if let Some(old) = vectors.insert(name.to_owned(), next) {
                still::loom_image_close_derived(old.image);
            }
        }
        let painted = vectors.get(name)?;
        let made = still::copied(painted.image.id)?;
        let [width, height] = painted.natural;
        let has_tint = look.tint.is_some() || look.plate.is_some();
        let fallback_tint = look.tint.filter(|_| look.plate.is_none()).unwrap_or(0);
        Some(HostPicture { id: made.id, ticket: made.ticket, width, height, template: look.is_template, has_tint, fallback_tint, ..HostPicture::default() })
    }
}

fn paint(source: &[u8], look: PictureLook, asked: ([f64; 2], f64, u32)) -> Option<Painted> {
    let (size, scale, current) = asked;
    let picture = VectorPicture::decode(source, &VectorLimits::APP).ok()?;
    let own = [picture.width, picture.height].map(f64::from);
    let natural = look.plate.map_or(own.map(|side| side * look.zoom.unwrap_or(1.)), |plate| [plate.side; 2]);
    let [w, h] = natural;
    let grows = if size == [0.; 2] { 1. } else { (size[0] / w).max(size[1] / h) };
    let factor = (grows * scale).min(LARGEST_SIDE / w.max(h)).min((LARGEST_AREA / (w * h)).sqrt());
    if !factor.is_finite() || factor <= 0. {
        return None;
    }
    let [width, height] = natural.map(|side| (side * factor).round().max(1.));
    let whole = Frame { width, height, ..Frame::default() };
    let pixels = placement(&picture, look, whole)
        .vector(width as usize, height as usize, current, look.plate.and(look.tint).map_or(u64::MAX, u64::from), source)?;
    let image = still::loom_image_derive(pixels.as_slice().into(), width as u32);
    (image.id != 0).then_some(Painted { asked, image, natural })
}

fn placement(picture: &VectorPicture<'_>, look: PictureLook, whole: Frame) -> VectorPlacement {
    let mut placed = VectorPlacement::default();
    let mut frame = whole;
    if let Some(plate) = look.plate {
        let k = whole.width / plate.side;
        let inset = k * plate.inset;
        placed.plate = PictureRect { x: inset, y: inset, width: whole.width - 2. * inset, height: whole.height - 2. * inset };
        placed.radius = match plate.corner {
            PlateCorner::Square => 0.,
            PlateCorner::Round => k * 5.,
            PlateCorner::Circle => placed.plate.width / 2.,
        };
        placed.color = plate.color;
        let [width, height] = [picture.width, picture.height].map(|side| f64::from(side) * k);
        frame = Frame { x: (whole.width - width) / 2., y: (whole.height - height) / 2., width, height };
    }
    let inside = fit(picture, frame);
    let turned = |is_turned, scale: f64, shift: f64, extent: f64| if is_turned { (-scale, extent - shift) } else { (scale, shift) };
    (placed.sx, placed.tx) = turned(look.is_mirrored, inside.a, inside.tx, whole.width);
    (placed.sy, placed.ty) = turned(look.is_flipped, inside.d, inside.ty, whole.height);
    placed
}
