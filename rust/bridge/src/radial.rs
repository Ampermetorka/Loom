#![forbid(unsafe_code)]

use loom_runtime::display::VoicePlayback;
use std::sync::Mutex;

pub(crate) fn frames(kind: u32, time: f64, model: &[f64], output: &mut [f64]) -> Option<()> {
    match kind {
        3 => voice(time, model, output),
        4 => {
            let (points, []) = model.as_chunks::<2>() else {
                return None;
            };
            if points.len().checked_mul(6)? != output.len() {
                return None;
            }
            VoicePlayback::outline(points, writer(output));
            Some(())
        }
        _ => None,
    }
}

fn writer(output: &mut [f64]) -> impl FnMut([f64; 2], [f64; 2], [f64; 2]) {
    let mut curves = output.chunks_exact_mut(6);
    move |[x1, y1], [x2, y2], [x, y]| {
        if let Some(curve) = curves.next() {
            curve.copy_from_slice(&[x1, y1, x2, y2, x, y]);
        }
    }
}

type Sampler = Mutex<Box<dyn FnMut(f64, &[f64], &mut [f64]) + Send>>;

fn sampler(serial: u64) -> Sampler {
    let mut sample = VoicePlayback::sampler(serial);
    Mutex::new(Box::new(move |time, input, output| {
        let ranges = std::array::from_fn(|i| [input[8 + 2 * i], input[9 + 2 * i]]);
        let frame = sample(
            time,
            [input[2], input[3]],
            input[4],
            input[5],
            input[6] != 0.,
            input[7] != 0.,
            ranges,
        );
        let (header, paths) = output.split_at_mut(4);
        header[2] = frame.wake();
        header[3] = frame.circle();
        header[1] = header[3].max(1.);
        for (index, path) in paths.chunks_exact_mut(50).enumerate() {
            if let Some((scale, opacity)) = frame.wave(index, writer(&mut path[2..])) {
                path[0] = scale;
                path[1] = opacity;
                header[1] = header[1].max(scale);
            }
        }
    }))
}

fn voice(time: f64, input: &[f64], output: &mut [f64]) -> Option<()> {
    if input.len() != 14 || output.len() != 104 || !time.is_finite() {
        return None;
    }
    let id = input[0].to_bits();
    let id = if id == 0 {
        let state = sampler(input[1].to_bits());
        state.lock().ok()?(time, input, output);
        crate::keep(|_| 0, || Some(state)).id
    } else {
        crate::find::<Sampler>(id)?.lock().ok()?(time, input, output);
        id
    };
    output[0] = f64::from_bits(id);
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_requires_exact_buffers_and_releases_the_playback() {
        let mut input = [f64::NAN; 14];
        input[..8].copy_from_slice(&[0., f64::from_bits(1), 64., 64., 0.5, 1., 1., 0.]);
        let mut out = [0.; 104];
        assert!(frames(3, 0., &input[..13], &mut out).is_none());
        assert!(frames(3, 0., &input, &mut out[..103]).is_none());
        assert!(frames(3, f64::INFINITY, &input, &mut out).is_none());
        frames(3, 0., &input, &mut out).unwrap();
        input[0] = out[0];
        assert_eq!(&out[1..4], &[1., 1. / 60., 0.]);
        assert_eq!(&out[4..6], &[0.8 * 0.1, 0.15]);
        assert_eq!(&out[54..56], &[0.7 * 0.1, 0.3]);
        frames(3, 0.5, &input, &mut out).unwrap();
        assert_eq!(out[0].to_bits(), input[0].to_bits());
        assert!(out[4] > 0.8);
        assert!(crate::free(input[0].to_bits()));
        assert!(frames(3, 0.6, &input, &mut out).is_none());
        assert!(frames(4, 0., &[0., 1., 2.], &mut out[..6]).is_none());
        assert!(frames(4, 0., &[0., 1.], &mut out[..5]).is_none());
    }
}
