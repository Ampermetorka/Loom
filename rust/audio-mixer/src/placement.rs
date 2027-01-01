use crate::Listener;
use crate::math::{PI, Vector, cross, difference, divided, least, length, most};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub pan: f32,
    pub attenuation: f32,
}

fn clamp(value: f32, low: f32, high: f32) -> f32 {
    least(most(value, low), high)
}

pub(crate) fn nearness(point: Vector, listener: Vector, range: f32) -> f32 {
    if range <= 0.0 {
        return 1.0;
    }
    let share = clamp(length(difference(point, listener)) / range, 0.0, 1.0);
    let squared = share * share;
    let rest = 1.0 - squared * squared;
    rest * rest
}

impl Placement {
    pub fn new(pan: f32, offset: Option<[f32; 3]>, range: f32, rolloff: f32) -> Self {
        let Some([x, y, _]) = offset.filter(|_| range > 0.0) else {
            return Self {
                pan,
                attenuation: 1.0,
            };
        };
        let distance = (x * x + y * y).sqrt();
        let nearness = clamp(1.0 - distance / range, 0.0, 1.0);
        let smoothed = nearness * nearness * (3.0 - 2.0 * nearness);
        Self {
            pan: clamp(pan + x / (range * 0.5), -1.0, 1.0),
            attenuation: if rolloff != 1.0 && rolloff > 0.0 {
                smoothed.powf(rolloff)
            } else {
                smoothed
            },
        }
    }

    pub fn point(&self, listener: &Listener) -> [f32; 3] {
        let side = cross(listener.forward, listener.up);
        let right = divided(side, length(side));
        let ahead = divided(listener.forward, length(listener.forward));
        let angle = self.pan * PI / 2.0;
        let (sine, cosine) = (angle.sin(), angle.cos());
        std::array::from_fn(|axis| {
            listener.position[axis] + right[axis] * sine + ahead[axis] * cosine
        })
    }
}
