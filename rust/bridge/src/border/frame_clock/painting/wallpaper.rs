use crate::border::{Number, guard, lend, lend_written, overlaps};
use loom_runtime::display::Pixels;

impl Number for [f32; 3] {}

control_calls! {
    fn loom_wallpaper_pixels(width:usize,height:usize,stride:usize,flip:bool,colors:*const [f32;3],
        length:usize,bytes:*mut u8,count:usize) -> () = (), {
        if overlaps(colors, length, bytes, count) { return; }
        lend(colors, length, |colors| lend_written(bytes, count, |out| {
            let (Some(colors), Some(out)) = (colors, out) else { return };
            let mut stops = [([0.; 2], [0.; 3]); 4];
            for ((stop, [x, y]), &color) in stops.iter_mut().zip(Pixels::phase(0)).zip(colors) {
                *stop = ([x as f32, (1. - y) as f32], color);
            }
            Pixels::gradient(out, [width, height], stride, &stops[..colors.len().min(4)], false, flip);
        }));
    };
}
