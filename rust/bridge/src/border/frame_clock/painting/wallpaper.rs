use crate::border::{Number, guard, lend, lend_written, overlaps};
use crate::vectors::LoomVectorPoint as Point;
use loom_motion::Rect;
use loom_runtime::{display::{Pattern, Pixels}, model::Frame};

impl Number for [f32; 3] {}

control_calls! {
    fn loom_wallpaper_canvas(width:f64,height:f64) -> Point = Point::default(), {
        let [x, y] = Pixels::canvas([width, height]).unwrap_or_default();
        Point { x, y }
    };
    fn loom_wallpaper_ends(width:f64,height:f64,rotation:f64) -> Rect = Rect::ZERO, {
        let ([x, y], [u, v]) = Pixels::endpoints([width, height], rotation);
        Rect::new(x, y, u, v)
    };
    fn loom_wallpaper_phase(phase:i64,points:*mut Point,count:usize) -> () = (), lend_written(points, count, |out| {
        if let Some(out) = out {
            for (dst, [x, y]) in out.iter_mut().zip(Pixels::phase(phase)) { *dst = Point { x, y }; }
        }
    });
    fn loom_wallpaper_tiles(rect:Rect,w:f64,h:f64,tiled:bool,bottom:bool,tiles:*mut Rect,count:usize) -> usize = 0,
        lend_written(tiles, count, |out| {
            let Some(out) = out else { return 0 };
            let pattern = Pattern { name: None, size: None, tiled, blends: false, opacity: 1., from_bottom: bottom };
            let frame = Frame { x: rect.min_x(), y: rect.min_y(), width: rect.width(), height: rect.height() };
            let found = pattern.tiles([w, h], frame);
            for (dst, tile) in out.iter_mut().zip(&found) { *dst = Rect::new(tile.x, tile.y, tile.width, tile.height); }
            found.len().min(count)
        });
    fn loom_wallpaper_pixels(width:usize,height:usize,stride:usize,padded:bool,flip:bool,colors:*const [f32;3],
        points:*const Point,length:usize,bytes:*mut u8,count:usize) -> () = (), {
        if overlaps(colors, length, bytes, count) || overlaps(points, length, bytes, count) { return; }
        lend(colors, length, |colors| lend(points, length, |points| lend_written(bytes, count, |out| {
            let (Some(colors), Some(points), Some(out)) = (colors, points, out) else { return };
            let make = |i: usize| ([points[i].x as f32, (1. - points[i].y) as f32], colors[i]);
            if length == 4 {
                let stops: [_; 4] = std::array::from_fn(make);
                Pixels::gradient(out, [width, height], stride, &stops, padded, flip);
            } else {
                let stops = (0..length).map(make).collect::<Vec<_>>();
                Pixels::gradient(out, [width, height], stride, &stops, padded, flip);
            }
        })));
    };
}
