#![forbid(unsafe_code)]

use loom_runtime::display::VoicePlayback;

pub(crate) fn frames(model: &[f64], output: &mut [f64]) -> Option<()> {
    let (points, []) = model.as_chunks::<2>() else {
        return None;
    };
    if points.len().checked_mul(6)? != output.len() {
        return None;
    }
    let mut curves = output.chunks_exact_mut(6);
    VoicePlayback::outline(points, |[x1, y1], [x2, y2], [x, y]| {
        if let Some(curve) = curves.next() {
            curve.copy_from_slice(&[x1, y1, x2, y2, x, y]);
        }
    });
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voice_outline_requires_exact_buffers() {
        let mut out = [0.; 6];
        assert!(frames(&[0., 1., 2.], &mut out).is_none());
        assert!(frames(&[0., 1.], &mut out[..5]).is_none());
        frames(&[0., 1.], &mut out).unwrap();
        assert_eq!(out[4..], [0., 1.]);
    }
}
