use crate::{
    Frame,
    drawing::{Effect, Scene, Step},
    geometry::Affine,
    runtime::PageLayout,
};

const NEAR: f64 = 1e-6;
const MOST_PIXELS: f64 = 8e6;
const LONGEST_SIDE: f64 = 4000.;
const STEADY: f64 = 4096.;

pub fn even(t: Affine) -> bool {
    t.b.abs() < 1e-9 && t.c.abs() < 1e-9 && t.a > 0. && (t.a - t.d).abs() <= t.a * 1e-4
}

pub fn uniform(t: Affine) -> bool {
    let (x, y) = (t.a.hypot(t.b), t.c.hypot(t.d));
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-4 * x.max(y);
    x > 0. && near(x, y) && (t.a * t.c + t.b * t.d).abs() <= 1e-4 * x * y
}

fn detail(t: Affine) -> f64 {
    t.magnitude()
        .max(t.a.hypot(t.b).max(t.c.hypot(t.d)).min(1.))
}

pub fn turned_scale(t: Affine) -> f64 {
    if uniform(t) {
        ((t.magnitude() * STEADY).round() / STEADY).max(1. / STEADY)
    } else {
        ((detail(t) * 16.).round() / 16.).max(1. / 16.)
    }
}

fn scaled(size: f64) -> Affine {
    Affine { a: size, d: size, ..Affine::IDENTITY }
}

struct Turn {
    element: u32,
    origin: [f64; 2],
    deep: Option<Projection>,
}

impl Turn {
    fn inside(self, canvas: Affine, layout: &PageLayout, device: f64) -> Affine {
        if let Some(deep) = self.deep
            && let Some(node) = layout.layout.tree.nodes.get(self.element as usize)
        {
            let [x, y] = self.origin;
            let size = deep.raster(Frame { x, y, width: node.frame.width, height: node.frame.height }, device);
            return if size > 0. && size.is_finite() { scaled(size) } else { canvas };
        }
        if even(canvas) || canvas.inverse().is_none() { canvas } else { scaled(turned_scale(canvas)) }
    }
}

#[derive(Default)]
pub struct OpenTurns(Vec<(u32, usize)>);

impl OpenTurns {
    pub fn enter(&mut self, scene: &Scene, index: usize) {
        while self.0.last().is_some_and(|&(end, _)| end as usize <= index) {
            self.0.pop();
        }
        if let Some(Step::Group { effect, end }) = scene.commands.get(index).map(|command| command.step)
            && matches!(effect, Effect::Transform(_) | Effect::Replica { .. } | Effect::Project { .. })
        {
            self.0.push((end, index));
        }
    }

    pub fn scale(&self, scene: &Scene, layout: &PageLayout, device: f64) -> f64 {
        let mut canvas = Affine::IDENTITY;
        let mut open: Option<Turn> = None;
        for &(_, at) in &self.0 {
            let command = &scene.commands[at];
            let Step::Group { effect, .. } = command.step else { continue };
            let joins = matches!(effect, Effect::Project { .. })
                && open.as_ref().is_some_and(|turn| turn.element == command.element);
            if !joins && let Some(turn) = open.take() {
                canvas = turn.inside(canvas, layout, device);
            }
            let placed = |t: crate::drawing::Affine| Affine { a: t.a, b: t.b, c: t.c, d: t.d, tx: t.tx, ty: t.ty };
            match effect {
                Effect::Transform(transform) => {
                    canvas = placed(transform).then(canvas);
                    open = Some(Turn { element: command.element, origin: scene.turn_origin(at), deep: None });
                }
                Effect::Replica { transform, .. } => canvas = placed(transform).then(canvas),
                Effect::Project { matrix, anchor } => {
                    let Some(matrix) = scene.matrices.get(matrix as usize) else { continue };
                    let turn = open.get_or_insert_with(|| Turn {
                        element: command.element,
                        origin: scene.turn_origin(at),
                        deep: None,
                    });
                    let own = Projection::around(matrix.0, anchor);
                    match own.affine().filter(|_| turn.deep.is_none()) {
                        Some(flat) => canvas = flat.then(canvas),
                        None => turn.deep = Some(own.then(turn.deep.unwrap_or(Projection::flat(canvas)))),
                    }
                }
                _ => {}
            }
        }
        device * open.map_or(canvas, |turn| turn.inside(canvas, layout, device)).magnitude()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Projection(pub [f64; 9]);

impl Projection {
    pub fn flat(t: Affine) -> Self {
        Self([t.a, t.b, 0., t.c, t.d, 0., t.tx, t.ty, 1.])
    }

    pub fn around(m: [f64; 16], [x, y]: [f64; 2]) -> Self {
        let own = Self([m[0], m[1], m[3], m[4], m[5], m[7], m[12], m[13], m[15]]);
        let moved = |tx, ty| Self::flat(Affine { tx, ty, ..Affine::IDENTITY });
        moved(-x, -y).then(own).then(moved(x, y))
    }

    pub fn then(self, next: Self) -> Self {
        let (a, b) = (self.0, next.0);
        Self(std::array::from_fn(|i| {
            let (row, column) = (i / 3 * 3, i % 3);
            a[row] * b[column] + a[row + 1] * b[column + 3] + a[row + 2] * b[column + 6]
        }))
    }

    pub fn affine(self) -> Option<Affine> {
        let [a, b, p, c, d, q, tx, ty, r] = self.0;
        (p == 0. && q == 0. && r > 0.).then(|| Affine { a: a / r, b: b / r, c: c / r, d: d / r, tx: tx / r, ty: ty / r })
    }

    pub fn flattened(self, part: Frame) -> Affine {
        let [a, b, p, c, d, q, tx, ty, r] = self.0;
        let (x, y) = (part.x + part.width / 2., part.y + part.height / 2.);
        let w = (x * p + y * q + r).max(NEAR);
        let (u, v) = ((x * a + y * c + tx) / w, (x * b + y * d + ty) / w);
        let (a, b, c, d) = ((a - u * p) / w, (b - v * p) / w, (c - u * q) / w, (d - v * q) / w);
        Affine { a, b, c, d, tx: u - a * x - c * y, ty: v - b * x - d * y }
    }

    pub fn is_finite(self) -> bool {
        self.0.iter().all(|&v| (v as f32).is_finite())
    }

    fn stretch(self, part: Frame) -> f64 {
        let [a, b, p, c, d, q, tx, ty, r] = self.0;
        let (right, bottom) = (part.x + part.width, part.y + part.height);
        let corners = [[part.x, part.y], [right, part.y], [right, bottom], [part.x, bottom]];
        corners.into_iter().fold(0., |most: f64, [x, y]| {
            let w = (x * p + y * q + r).max(NEAR);
            let (u, v) = ((x * a + y * c + tx) / w, (x * b + y * d + ty) / w);
            most.max((a - u * p).hypot(b - v * p) / w).max((c - u * q).hypot(d - v * q) / w)
        })
    }

    pub fn raster(self, part: Frame, device: f64) -> f64 {
        let most = (MOST_PIXELS / (part.width * part.height)).sqrt().min(LONGEST_SIDE / part.width.max(part.height)) / device;
        most.min(((self.stretch(part) * 4.).ceil() / 4.).max(0.25))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_turned_in_depth_grows_at_its_near_side_and_a_flat_one_stays_affine() {
        let card = Frame { x: 10., y: 0., width: 100., height: 50. };
        let flat = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 3., 4., 0., 1.];
        let moved = Projection::around(flat, [60., 25.]).affine().unwrap();
        assert_eq!((moved.a, moved.tx, moved.ty), (1., 3., 4.));
        let (sine, cosine) = 1_f64.sin_cos();
        let deep = [cosine, 0., -sine, sine / 400., 0., 1., 0., 0., sine, 0., cosine, -cosine / 400., 0., 0., 0., 1.];
        let turned = Projection::around(deep, [60., 25.]);
        assert!(turned.affine().is_none() && turned.is_finite());
        let flat = turned.flattened(card);
        assert!(flat.straight() && (flat.a - cosine).abs() < 1e-12 && (flat.d - 1.).abs() < 1e-12);
        assert!((flat.tx - 60. * (1. - cosine)).abs() < 1e-9 && flat.ty.abs() < 1e-9);
        let [left, right] = [10., 110.].map(|x| x * turned.0[2] + turned.0[8]);
        assert!(((left + right) / 2. - 1.).abs() < 1e-12 && left != right);
        assert_eq!(turned.raster(card, 2.) * 4. % 1., 0.);
        assert!(turned.raster(Frame { width: 1e5, ..card }, 2.) < 0.03);
    }
}
