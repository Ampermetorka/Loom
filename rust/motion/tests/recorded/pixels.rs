use crate::support::{Random, digest};
use loom_motion::layer_motion::PixelStepTrack;

pub fn cases() -> Vec<[f64; 7]> {
    let curve = [0.2, 0.6, 0.45, 1.];
    let row = |from, to, scale, [a, b, c, d]: [f64; 4]| [from, to, scale, a, b, c, d];
    let mut rows = vec![row(0., 4096., 1., curve), row(0., 4097., 1., curve)];
    let edges =
        [-0., 0., f64::INFINITY, f64::NEG_INFINITY, f64::NAN, 5e-324, f64::MAX, -2_f64.powi(63), 2_f64.powi(63)];
    for edge in edges {
        for place in 0..7 {
            rows.push(row(-1.5, 5.25, 2., curve));
            rows.last_mut().unwrap()[place] = edge;
        }
    }
    let mut random = Random::new(4044);
    for _ in 0..512 {
        let from = random.between(-1000., 1000.);
        let (to, scale) = (from + random.between(-30., 30.), random.pick(&[1., 1.5, 2., 3.]));
        rows.push(row(from, to, scale, [(); 4].map(|()| random.share())));
    }
    rows
}

pub fn steps([from, to, scale, controls @ ..]: [f64; 7]) -> String {
    let track = PixelStepTrack::new(from, to, scale, || controls);
    track.map_or("-".into(), |track| digest(&[track.values, track.times].concat()))
}
