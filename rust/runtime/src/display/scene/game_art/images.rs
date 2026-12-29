use super::{Affine, Frame};
use loom_game::{FLIP_DIAGONAL, FLIP_HORIZONTAL, FLIP_VERTICAL};
use loom_scene_2d::{CHUNK, Layout, Picture};
use std::sync::Arc;

const MAX_TILES: usize = 65_536;

#[derive(Default)]
pub struct MapImages {
    pub names: Vec<Arc<str>>,
    pub tiles: Vec<TileImage>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TileImage {
    pub image: u32,
    pub part: Frame,
    pub frame: Frame,
    pub turn: Option<Affine>,
    pub opacity: f32,
}

fn turned(area: Frame, flags: u32) -> Option<Affine> {
    let flip = |bit, start: f64, side: f64| if flags & bit != 0 { (-1., 2. * start + side) } else { (1., 0.) };
    let (a, tx) = flip(FLIP_HORIZONTAL, area.x, area.width);
    let (d, ty) = flip(FLIP_VERTICAL, area.y, area.height);
    let mirror = Affine { a, b: 0., c: 0., d, tx, ty };
    if flags & FLIP_DIAGONAL != 0 {
        return Some(Affine { a: 0., b: 1., c: 1., d: 0., tx: area.x - area.y, ty: area.y - area.x }.then(mirror));
    }
    (flags & (FLIP_HORIZONTAL | FLIP_VERTICAL) != 0).then_some(mirror)
}

pub(super) fn visible(
    picture: &Picture<'_>,
    layout: Layout,
    clip: Frame,
    density: f64,
    transform: Option<Affine>,
) -> MapImages {
    let map = picture.map;
    let mut found = MapImages::default();
    if map.tilesets.iter().all(|set| set.image.is_empty()) {
        return found;
    }
    let Some(chunks) = layout.chunks([clip.x, clip.y, clip.width, clip.height]) else { return found };
    let [left, top, right, bottom] = chunks.map(i64::from);
    let view = transform.unwrap_or(Affine::moved(0., 0.)).then(Affine::scaled(density, density));
    let Some(back) = view.inverse() else { return found };
    let seen = view.bounds(clip);
    let [width, height] = layout.chunk_size();
    let axis = |start: f64, side: f64, tile: i64| {
        let pitch = (side - 0.01).ceil() / (CHUNK * tile) as f64;
        move |cell: i64, from: i64, length: i64| {
            let chunk = (start + (cell / CHUNK) as f64 * side).round();
            let edge = |texel: i64| chunk + (texel as f64 * pitch - 0.5).ceil();
            let from = cell % CHUNK * tile + from;
            (edge(from), edge(from + length))
        }
    };
    let origin = view.bounds(Frame { x: layout.origin[0], y: layout.origin[1], width: 0., height: 0. });
    let across = axis(origin.x, width * view.a, map.tile_width);
    let down = axis(origin.y, height * view.d, map.tile_height);
    found.names.extend(map.tilesets.iter().map(|set| Arc::from(set.image.as_str())));
    for layer in map.layers.iter().filter(|layer| layer.opacity > 0. && picture.shows(layer)) {
        for y in top * CHUNK..((bottom + 1) * CHUNK).min(layer.height) {
            for x in left * CHUNK..((right + 1) * CHUNK).min(layer.width) {
                let gid = layer.gids[(y * layer.width + x) as usize];
                let Some((set, local)) = map.tileset(gid) else { continue };
                if map.tilesets[set].image.is_empty() {
                    continue;
                }
                let part = map.tilesets[set].source_rect(local);
                if part.width <= 0 || part.height <= 0 {
                    continue;
                }
                let (w, h) =
                    if gid & FLIP_DIAGONAL != 0 { (part.height, part.width) } else { (part.width, part.height) };
                let (x0, x1) = across(x, (part.width - w) / 2, w);
                let (y0, y1) = down(y, map.tile_height - part.height + (part.height - h) / 2, h);
                if x0 >= x1
                    || y0 >= y1
                    || x0 >= seen.x + seen.width
                    || y0 >= seen.y + seen.height
                    || x1 <= seen.x
                    || y1 <= seen.y
                {
                    continue;
                }
                let area = back.bounds(Frame { x: x0, y: y0, width: x1 - x0, height: y1 - y0 });
                if found.tiles.len() == MAX_TILES {
                    return found;
                }
                let (width, height) =
                    if gid & FLIP_DIAGONAL != 0 { (area.height, area.width) } else { (area.width, area.height) };
                found.tiles.push(TileImage {
                    image: set as u32,
                    part: Frame {
                        x: part.x as f64,
                        y: part.y as f64,
                        width: part.width as f64,
                        height: part.height as f64,
                    },
                    frame: Frame { width, height, ..area },
                    turn: turned(area, gid),
                    opacity: layer.opacity.min(1.),
                });
            }
        }
    }
    found
}
