use loom_glass::{
    Capture, CaptureFormat, Inputs, Numbers, Point, PyramidPlan, Rect, Scene, ShapeTransform, Size,
    plan::Placement,
};

#[repr(C)]
pub struct Request {
    pub shape: Rect,
    pub canvas: Size,
    pub scale: f64,
    pub backdrop: f64,
    pub margin: f64,
    pub pad: f64,
    pub apron: f64,
    pub reach: f64,
    pub outset: f64,
    pub no_base: i64,
    pub y_up: bool,
    pub stretch: bool,
}

pub fn inputs(numbers: &[f64], low: u64, high: u64) -> Inputs {
    Inputs {
        numbers: Numbers::from_packed(numbers, [low, high]).unwrap_or_default(),
        ..Inputs::default()
    }
}

impl Request {
    pub fn planned(self, frames: &[f64], inputs: Inputs, format: &str) -> Planned {
        let union = Scene::union(
            frames
                .chunks_exact(4)
                .map(|r| Rect::new(r[0], r[1], r[2], r[3])),
        );
        let mut scene = Scene::new("", self.margin, Vec::new(), inputs);
        scene.canvas = self.canvas;
        scene.scale = self.scale;
        scene.backdrop_scale = self.backdrop;
        scene.shape_transform = Some(ShapeTransform {
            origin: Point::new(self.shape.x, self.shape.y),
            scale: Size::new(self.shape.width, self.shape.height),
        });
        let opts = &mut scene.render_options;
        opts.pyramid_y_up = self.y_up;
        opts.pyramid_covers_stretch = self.stretch;
        opts.pyramid_apron_k = self.apron;
        opts.pyramid_reach = self.reach;
        opts.pyramid_extra_outset = self.outset;
        opts.pyramid_no_base_mip = self.no_base;
        opts.pyramid_capture_format = CaptureFormat::parse(format);
        let pyramid = PyramidPlan::for_frame(&scene, union);
        let margin = self.margin + self.pad;
        Placement::new(&pyramid, union, self.canvas, self.scale, margin)
            .map(|at| Planned::new(&pyramid, at))
            .unwrap_or_default()
    }
}

#[repr(C)]
#[derive(Default)]
pub struct Pixels {
    x: i64,
    y: i64,
}

impl From<[i64; 2]> for Pixels {
    fn from([x, y]: [i64; 2]) -> Self { Self { x, y } }
}

#[repr(C)]
#[derive(Default)]
pub struct Pyramid {
    capture: Capture,
    cpx: f64,
    radius_l0: f64,
    mips: i64,
    cap_size: Pixels,
    dst0: Pixels,
    tex_coord_base: Pixels,
    cap_origin_canvas: Pixels,
    stored_size: Pixels,
    downsample_capture: bool,
    y_up: bool,
    no_base_mip: bool,
    capture_half: bool,
    skips_pyramid: bool,
    capture_lossy_by_rule: bool,
    pyramid_lossy_by_rule: bool,
}

impl From<&PyramidPlan> for Pyramid {
    fn from(plan: &PyramidPlan) -> Self {
        Self {
            capture: plan.geometry(),
            cpx: plan.cpx,
            radius_l0: plan.radius_l0,
            mips: plan.mips,
            cap_size: plan.cap_size.into(),
            dst0: plan.dst0.into(),
            tex_coord_base: plan.tex_coord_base().into(),
            cap_origin_canvas: plan.cap_origin_canvas().into(),
            stored_size: plan.stored_size().into(),
            downsample_capture: plan.downsample_capture,
            y_up: plan.y_up,
            no_base_mip: plan.no_base_mip,
            capture_half: plan.capture_half,
            skips_pyramid: plan.skips_pyramid(),
            capture_lossy_by_rule: plan.capture_lossy_by_rule(),
            pyramid_lossy_by_rule: plan.pyramid_lossy_by_rule(),
        }
    }
}

#[repr(C)]
#[derive(Default)]
pub struct Planned {
    pyramid: Pyramid,
    geometry: Capture,
    canvas: Rect,
    origin_pixels: Pixels,
    root_pixels: Pixels,
    size: Pixels,
}

impl Planned {
    fn new(pyramid: &PyramidPlan, at: Placement) -> Self {
        let [x, y, width, height] = at.canvas;
        Self {
            pyramid: pyramid.into(),
            geometry: at.geometry,
            canvas: Rect::new(x, y, width, height),
            origin_pixels: at.origin_pixels.into(),
            root_pixels: at.root_pixels.into(),
            size: [at.width, at.height].into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use loom_glass::Recipe;

    #[test]
    fn the_answered_pyramid_states_what_follows_from_its_plan() {
        let shape = Rect::new(100.0, 100.0, 120.0, 80.0);
        let scene = Recipe::default().scene("glass", Size::new(400.0, 300.0), 2.0, &[(shape, 24.0)], 1.0);
        let pair = |pixels: Pixels| [pixels.x, pixels.y];
        for (y_up, no_base_mip, origin, stored) in [(false, false, [40, 60], [256, 128]), (true, true, [40, 144], [128, 64])] {
            let plan = PyramidPlan {
                cpx: 2.0,
                downsample_capture: true,
                y_up,
                window_texels: [400, 300],
                cap_origin: [40, 60],
                cap_size: [160, 96],
                l0_origin: [32, 48],
                dst0: [256, 128],
                no_base_mip,
                mips: 4,
                capture_half: false,
                extent: [160.0, 96.0],
                grid: 8,
                ..PyramidPlan::new(&scene)
            };
            let answer = Pyramid::from(&plan);
            assert_eq!(answer.capture, plan.geometry());
            assert_eq!((answer.cpx, answer.radius_l0, answer.mips), (2.0, plan.radius_l0, 4));
            assert_eq!((pair(answer.cap_size), pair(answer.dst0)), ([160, 96], [256, 128]));
            assert_eq!(pair(answer.tex_coord_base), [-8, -12]);
            assert_eq!(pair(answer.cap_origin_canvas), origin);
            assert_eq!(pair(answer.stored_size), stored);
            assert_eq!((answer.downsample_capture, answer.y_up, answer.no_base_mip, answer.capture_half), (true, y_up, no_base_mip, false));
            assert_eq!(answer.skips_pyramid, plan.skips_pyramid());
            assert!(answer.capture_lossy_by_rule && answer.pyramid_lossy_by_rule);
        }
    }
}
