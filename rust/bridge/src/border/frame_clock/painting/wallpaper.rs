use crate::border::{Number, guard, lend, lend_written, overlaps};
use crate::vectors::LoomVectorPoint as Point;
use loom_motion::Rect;
use loom_runtime::display::Pixels;

impl Number for [f32; 3] {}

control_calls! {
    fn loom_wallpaper_ends(width:f64,height:f64,rotation:f64) -> Rect = Rect::ZERO, {
        let ([x, y], [u, v]) = Pixels::endpoints([width, height], rotation);
        Rect::new(x, y, u, v)
    };
    fn loom_wallpaper_phase(phase:i64,points:*mut Point,count:usize) -> () = (), lend_written(points, count, |out| {
        if let Some(out) = out {
            for (dst, [x, y]) in out.iter_mut().zip(Pixels::phase(phase)) { *dst = Point { x, y }; }
        }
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
