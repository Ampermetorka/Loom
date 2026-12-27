use super::{
    Batch, BoxShape, Canvas, DisplayList, Draw, Error, Painter, Quad, Step, fill,
    host, list, packed, shape,
};

impl Painter<'_> {
    pub(super) fn baked(
        &mut self,
        batch: &mut Batch<'_>,
        canvas: Canvas,
        range: std::ops::Range<usize>,
        dark: bool,
    ) -> Result<(), Error> {
        let mut panel = None;
        for at in range {
            match self.scene.commands[at].step {
                Step::Fill { shell, color } => {
                    fill(batch, canvas, shape(shell), color)?;
                    panel = Some(shell);
                }
                Step::Border { shell, stroke } => {
                    let line = Quad {
                        shape: shape(shell),
                        border: stroke.width as f32,
                        border_color: packed(stroke.color, canvas.alpha),
                        ..Default::default()
                    };
                    list(
                        batch,
                        canvas,
                        DisplayList {
                            commands: &[Draw::Quad(0)],
                            quads: &[line],
                            ..Default::default()
                        },
                        1.,
                    )?;
                    if let Some(panel) = panel {
                        rim(canvas, shape(panel), dark);
                    }
                }
                step => self.step(batch, at, step, canvas)?,
            }
        }
        Ok(())
    }
}

fn rim(canvas: Canvas, panel: BoxShape, dark: bool) {
    let height = panel.frame.height;
    if panel.frame.width <= 1. || height <= 1. || canvas.alpha <= 0. {
        return;
    }
    let radius = f64::from(panel.radii[0]);
    let edge = (radius / height).min(0.5);
    let share = radius / (2. * radius + 1.);
    let (top, bottom) = if dark { (0.22, 0.06) } else { (0.9, 0.35) };
    super::super::transform::contour(Quad { shape: panel, ..Default::default() }, 0.5, canvas.t);
    host::loom_gradient(180.);
    for (at, progress) in [(0., 0.), (edge, share), (1. - edge, 1. - share), (1., 1.)] {
        let alpha = top + (bottom - top) * progress;
        host::loom_gradient_stop(at as f32, packed([1., 1., 1., alpha], canvas.alpha));
    }
    host::loom_path_stroke(0, canvas.t.magnitude() as f32, 0, 0);
}

#[test]
fn glass_rims_transform_curve_points_before_rounding_to_float() {
    use super::{Affine, Frame};
    use host::{Shape, Step};
    let cases = [
        ([0., 7., 20., 20.], 10., 0.965, [0.125, -0.375], [15.1880703, 7.4575, 19.2924995, 11.5619297, 19.2924995, 16.625]),
        ([28., 5., 41., 25.], 7., 0.887, [-0.42, 0.19], [63.2386971, 7.046, 65.82, 9.62730216, 65.82, 12.8114996]),
        ([77., 3., 59., 29.], 12., 0.935, [0.73, 0.53], [129.530945, 4.94, 134.345, 9.75405788, 134.345, 15.6925]),
    ];
    let mut local = host::Stage::default();
    host::swap(&mut local);
    for backing in [1., 2.] {
        for ([x, y, width, height], radius, scale, [dx, dy], first) in cases {
            let t = Affine {
                a: scale, d: scale,
                tx: dx + (x + width / 2.) * (1. - scale),
                ty: dy + (y + height / 2.) * (1. - scale),
                ..Affine::IDENTITY
            };
            let canvas = Canvas { t, alpha: 1., flat: false, mixing: false, shifted: false, transformed: None, refused: None };
            let panel = BoxShape { frame: Frame { x, y, width, height }, radii: [radius; 4], smooth: false };
            host::begin(host::rect(0., 0., 136., 35.), backing);
            rim(canvas, panel, true);
            let scene = host::end();
            let Shape::Path(path, _) = &scene.items()[0].shape else { panic!("missing glass rim") };
            let Step::Cubic(points) = path.contours.steps[2] else { panic!("missing corner") };
            assert_eq!(points, first);
        }
    }
    host::swap(&mut local);
}
