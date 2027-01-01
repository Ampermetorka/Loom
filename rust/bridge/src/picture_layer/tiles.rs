use super::{Rect, change};
use crate::{LoomBridgeAnswer, find, keep};
use loom_render::picture_layer::tiles::{Action, Tiles};
use std::sync::Mutex;

#[derive(Default)]
#[repr(C)]
pub(crate) struct Tile {
    key: u64,
    device: Rect,
    frame: Rect,
    width: usize,
    height: usize,
    kind: u32,
    stale: bool,
    pixels: LoomBridgeAnswer,
}

pub(crate) fn with<T: Default>(id: u64, work: impl FnOnce(&mut Tiles) -> T) -> T {
    find::<Mutex<Tiles>>(id)
        .and_then(|t| t.lock().ok().map(|mut g| work(&mut g)))
        .unwrap_or_default()
}

pub(crate) fn prepare(id: u64, size: [f64; 2], scale: f64, view: Option<loom_render::Frame>) -> LoomBridgeAnswer {
    if id == 0 {
        let mut tiles = Tiles::default();
        tiles.prepare(size, scale, view);
        return keep(|_: &Mutex<Tiles>| 0, || Some(Mutex::new(tiles)));
    }
    with(id, |t| t.prepare(size, scale, view));
    LoomBridgeAnswer::default()
}

pub(crate) fn next(id: u64, did_paint: bool, canvas: u64) -> Tile {
    if did_paint && !change(canvas, |stack| {
        with(id, |t| t.painted(stack.last()));
        Some(())
    }) {
        with(id, |t| t.painted(None));
    }
    with(id, |t| match t.action() {
        Some(Action::Paint(device, frame)) => Tile {
            device: device.into(),
            frame: frame.into(),
            kind: 1,
            ..Default::default()
        },
        Some(Action::Retire(key)) => Tile {
            key,
            kind: 2,
            ..Default::default()
        },
        Some(Action::Clear(key)) => Tile {
            key,
            kind: 3,
            ..Default::default()
        },
        Some(Action::Show(key, frame, width, height, changed)) => Tile {
            key,
            frame: frame.into(),
            width,
            height,
            kind: if changed { 4 } else { 5 },
            pixels: if changed {
                crate::bytes(|| {
                    let mut out = vec![0u8; width.checked_mul(height)?.checked_mul(4)?];
                    t.read(key, &mut out).then_some(out)
                })
            } else {
                LoomBridgeAnswer::default()
            },
            ..Default::default()
        },
        None => Tile { stale: t.stale(), ..Default::default() },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picture_layer::{context::batch, open};
    use loom_render::context::codec::{Reader, Writer};

    #[test]
    fn prepare_opens_lazily_and_next_completes_painted_and_failed_tiles() {
        let view = loom_render::Frame { x: 0., y: 0., width: 10., height: 10. };
        let opened = prepare(0, [10., 10.], 2., Some(view));
        assert_ne!(opened.id, 0);
        let id = opened.id;
        assert_eq!(next(id, false, 0).kind, 1);
        let after_fail = next(id, true, 0);
        assert_eq!(after_fail.kind, 3);
        let done_stale = next(id, false, 0);
        assert_eq!((done_stale.kind, done_stale.stale), (0, true));

        assert_eq!(prepare(id, [10., 10.], 2., Some(view)).id, 0);
        let paint = next(id, false, 0);
        assert_eq!(paint.kind, 1);
        let canvas = open(paint.device, None).unwrap();
        let mut w = Writer::new();
        w.u64(canvas.answer.id);
        w.u32(2);
        w.u8(3);
        for v in [0., 0., 1., 1.] { w.f64(v); }
        w.u8(9);
        w.u8(1);
        w.u8(0);
        w.frame(paint.device.into());
        assert!(batch(&mut Reader::new(&w.into_bytes())).is_some());
        let update = next(id, true, canvas.answer.id);
        assert_eq!((update.kind, update.width, update.height), (4, 20, 20));
        assert_ne!(update.pixels.id, 0);
        let done = next(id, false, 0);
        assert_eq!((done.kind, done.stale), (0, false));
        assert!(crate::free(update.pixels.id) && crate::free(canvas.answer.id) && crate::free(id));
    }
}
