use super::outline::{point, rect, step};
use super::{Tokens, hex};
use loom_glass::builder::{Builder, Frame, Glass, Member, Parts, Shape};
use loom_glass::outline::outline;
use loom_glass::plan::{GroupLayout, Plan};
use loom_glass::sdf::{self, Step};
use loom_glass::{Point, Recipe, Rect, Size, Style, swift_max, swift_min};

pub fn encoded(frame: Frame, build: impl FnOnce(&mut Builder) -> bool) -> String {
    let mut builder = Builder::new(frame);
    if !build(&mut builder) {
        return "none".into();
    }
    if builder.is_empty() {
        return "empty".into();
    }
    let bytes = builder.finish().and_then(|program| program.encoded());
    bytes.map_or_else(|| "invalid".into(), |bytes| hex(&bytes))
}

pub fn recipe(t: &mut Tokens) -> Recipe {
    let dark = t.flag();
    let style = if t.flag() {
        Style::Clear
    } else {
        Style::Regular
    };
    let (key_window, subdued, interacting) = (t.flag(), t.flag(), t.flag());
    let tint = t.flag().then(|| Recipe::system_blue_tint(dark, t.double()));
    Recipe {
        dark,
        style,
        key_window,
        subdued,
        interacting,
        tint,
        smoothness: t.double(),
        elevation: None,
    }
}

pub fn glass(t: &mut Tokens) -> String {
    let recipe = recipe(t);
    let canvas = Size::new(t.double(), t.double());
    let (scale, pad) = (t.double(), t.double());
    let frames: Vec<(Rect, f64)> = (0..t.int()).map(|_| (rect(t), t.double())).collect();
    let mut scene = recipe.scene("x", canvas, scale, &frames, 1.0);
    scene.render_options.target_gamma = 2.2;
    let (opacity, parts, window) = (t.optional_double(), t.int(), t.flag());
    let Some(plan) = Plan::new(&scene, pad) else {
        return "noplan".into();
    };
    let mut glass = Glass::new(plan.clone());
    glass.opacity = opacity;
    glass.parts = Parts::from_raw(parts as u8);
    glass.foreground_aspect = t.optional_double();
    let frame = if window {
        Frame::window(plan.root_pixels)
    } else {
        Frame::crop(&plan)
    };
    encoded(frame, |builder| builder.glass(&glass, None))
}

fn shifted(step: &Step, [x, y]: [f64; 2]) -> Step {
    let shift = |point: Point| Point::new(point.x - x, point.y - y);
    match *step {
        Step::Move(a) => Step::Move(shift(a)),
        Step::Line(a) => Step::Line(shift(a)),
        Step::Quad(a, b) => Step::Quad(shift(a), shift(b)),
        Step::Cubic(a, b, c) => Step::Cubic(shift(a), shift(b), shift(c)),
        Step::Close => Step::Close,
    }
}

pub fn path_glass(t: &mut Tokens) -> String {
    let recipe = recipe(t);
    let canvas = Size::new(t.double(), t.double());
    let (scale, pad, spacing, dark) = (t.double(), t.double(), t.double(), t.flag());
    let shapes: Vec<(Rect, Vec<Step>)> = (0..t.int())
        .map(|_| {
            let frame = rect(t);
            let steps = (0..t.int()).map(|_| step(t.word(), || point(t)));
            (frame, steps.collect())
        })
        .collect();
    let is_group = shapes.len() > 1;
    let least = |side: fn(&Rect) -> f64| {
        let sides = shapes.iter().map(|(frame, _)| side(frame));
        sides.fold(f64::INFINITY, swift_min)
    };
    let most = |side: fn(&Rect) -> f64| {
        let sides = shapes.iter().map(|(frame, _)| side(frame));
        sides.fold(f64::NEG_INFINITY, swift_max)
    };
    let (x, y) = (least(|frame| frame.x), least(|frame| frame.y));
    let right = most(|frame| frame.x + frame.width);
    let bottom = most(|frame| frame.y + frame.height);
    let whole = if is_group {
        Rect::new(x, y, right - x, bottom - y)
    } else {
        shapes[0].0
    };
    let mut scene = recipe.scene("x", canvas, scale, &[(whole, 0.0)], 1.0);
    scene.render_options.target_gamma = 2.2;
    if is_group {
        scene.tune_group(least(|frame| swift_min(frame.width, frame.height)));
    }
    let Some(plan) = Plan::new(&scene, pad) else {
        return "noplan".into();
    };
    let origin = [plan.canvas[0], plan.canvas[1]];
    let boxes: Vec<Rect> = shapes
        .iter()
        .map(|(f, _)| Rect::new(f.x - origin[0], f.y - origin[1], f.width, f.height))
        .collect();
    let placed = |index: usize, area: Rect| {
        let steps: Vec<Step> = shapes[index]
            .1
            .iter()
            .map(|step| shifted(step, origin))
            .collect();
        outline(&steps, boxes[index], area, Point::default(), scale)
    };
    let mut glass = Glass::new(plan.clone());
    glass.shape = if is_group {
        let layout = GroupLayout::new(&boxes, spacing, dark);
        let members =
            (0..boxes.len()).map(|index| Member::Path(placed(index, layout.rects[index])));
        Shape::Group {
            members: members.collect(),
            rect: [
                layout.rect.x,
                layout.rect.y,
                layout.rect.width,
                layout.rect.height,
            ],
            smoothness: spacing,
            clamp: layout.clamp,
        }
    } else {
        Shape::Path(placed(0, sdf::image_rect(boxes[0], false)), dark)
    };
    encoded(Frame::crop(&plan), |builder| builder.glass(&glass, None))
}
