use super::{queries::query, stage::{Reply, Stage}};
use loom_runtime::{model::Frame, session::Input};

#[derive(Debug, PartialEq)]
pub(super) struct Look {
    pub(super) frame: Frame,
    pub(super) opacity: f64,
    pub(super) offset: [f64; 2],
    pub(super) fill: [f64; 4],
    pub(super) covers: bool,
    pub(super) moves: bool,
    pub(super) scale: f64,
    pub(super) border: f64,
    pub(super) radii: [f64; 4],
    pub(super) side: Option<f64>,
    pub(super) trim: Option<f64>,
    pub(super) mask_width: Option<f64>,
    pub(super) blur: Option<f64>,
    pub(super) shadow_radius: Option<f64>,
    pub(super) shadow_opacity: Option<f64>,
    pub(super) shadow_x: Option<f64>,
    pub(super) reveal: Option<f64>,
    pub(super) letters: Option<f64>,
    pub(super) mask_end: Option<f64>,
    pub(super) path: Option<Vec<f64>>,
    pub(super) mask: Option<Vec<f64>>,
}

impl Reply<'_> {
    fn field(&mut self) -> Option<f64> {
        (self.byte() != 0).then(|| self.number())
    }

    fn points(&mut self) -> Option<Vec<f64>> {
        let points: Vec<_> = (0..self.count()).map(|_| self.number()).collect();
        (!points.is_empty()).then_some(points)
    }
}

impl Stage {
    pub(super) fn look(&self, name: &str) -> Look {
        self.letters(name, 0)
    }

    pub(super) fn letters(&self, name: &str, total: i64) -> Look {
        let data = query(self.id, &[Input::Text("presentation"), Input::Text(name), Input::Int(total)]).unwrap_or_else(|| panic!("no view {name}"));
        let mut r = Reply(&data);
        let [x, y, width, height, opacity] = r.numbers();
        let (offset, fill, covers, moves) = (r.numbers(), r.numbers(), r.byte() != 0, r.byte() != 0);
        let ([scale, border], radii, _) = (r.numbers(), r.numbers(), r.byte());
        let [side, trim, mask_width, blur, shadow_radius, shadow_opacity, shadow_x, reveal, letters, mask_end] = std::array::from_fn(|_| r.field());
        let look = Look {
            frame: Frame { x, y, width, height }, opacity, offset, fill, covers, moves, scale, border, radii,
            side, trim, mask_width, blur, shadow_radius, shadow_opacity, shadow_x, reveal, letters, mask_end, path: r.points(), mask: r.points(),
        };
        assert!(r.0.is_empty());
        look
    }
}
