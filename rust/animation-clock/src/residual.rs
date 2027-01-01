use crate::{swift, timing};

pub fn spring(mass: f64, stiffness: f64, damping: f64, velocity: f64, at: f64) -> f64 {
    let ok = mass > 0.0 && stiffness > 0.0;
    if !ok {
        return 1.0;
    }
    let omega = (stiffness / mass).sqrt();
    let zeta = damping / (2.0 * (stiffness * mass).sqrt());
    1.0 - remaining(omega, zeta, velocity, at)
}

pub fn remaining(omega: f64, damping: f64, velocity: f64, time: f64) -> f64 {
    let ok = damping < 1.0;
    if !ok {
        return (-omega * time).exp() * (1.0 + (omega - velocity) * time);
    }
    let turn = omega * (1.0 - damping * damping).sqrt();
    (-damping * omega * time).exp()
        * ((turn * time).cos() + (damping * omega - velocity) / turn * (turn * time).sin())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ResidualCurve {
    Linear,
    Bezier(f64, f64, f64, f64),
    Spring {
        mass: f64,
        stiffness: f64,
        damping: f64,
        velocity: f64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResidualTrack<'a> {
    pub path: Option<&'a [u8]>,
    pub residual: bool,
    pub has_point: bool,
    pub first: f64,
    pub second: f64,
    pub begin: f64,
    pub duration: f64,
    pub speed: f64,
    pub curve: ResidualCurve,
}

impl ResidualTrack<'_> {
    pub fn progress(&self, now: f64) -> f64 {
        let elapsed = ResidualMotion::elapsed(self.begin, now);
        let speed = if self.speed == 0.0 { 1.0 } else { self.speed };
        let t = swift::max(0.0, elapsed * speed);
        match self.curve {
            ResidualCurve::Spring { mass, stiffness, damping, velocity } => {
                if t >= self.duration { 1.0 } else { spring(mass, stiffness, damping, velocity, t) }
            }
            ResidualCurve::Linear => {
                if !(self.duration > 0.0) {
                    return 1.0;
                }
                swift::min(1.0, swift::max(0.0, t / self.duration))
            }
            ResidualCurve::Bezier(a, b, c, d) => {
                if !(self.duration > 0.0) {
                    return 1.0;
                }
                let x = swift::min(1.0, swift::max(0.0, t / self.duration));
                swift::min(1.0, swift::max(0.0, timing::bezier(a, b, c, d, x)))
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ResidualMotion {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl ResidualMotion {
    pub const FOLD_LIMIT: usize = 2;

    pub fn new(from: (f64, f64), to: (f64, f64), old: (f64, f64), new: (f64, f64)) -> Option<Self> {
        let motion = Self { x: from.0 - to.0, y: from.1 - to.1, width: old.0 - new.0, height: old.1 - new.1 };
        let starts = motion.moves() || motion.height != 0.0 || motion.width != 0.0;
        starts.then_some(motion)
    }

    pub fn moves(&self) -> bool {
        Self::shows(self.x) || Self::shows(self.y)
    }

    pub fn changes_height(&self) -> bool {
        Self::shows(self.height)
    }

    pub fn changes_width(&self) -> bool {
        Self::shows(self.width)
    }

    pub fn fold_offset(&mut self, earlier: (f64, f64), left: f64) {
        self.x += earlier.0 * left;
        self.y += earlier.1 * left;
    }

    pub fn fold_height(&mut self, earlier: f64, left: f64) {
        self.height += earlier * left;
    }

    pub fn fold_width(&mut self, earlier: f64, left: f64) {
        self.width += earlier * left;
    }

    pub fn fold_tracks(&mut self, tracks: &[ResidualTrack<'_>], now: f64) -> bool {
        let mut count = 0usize;
        for track in tracks {
            if track.residual {
                count += 1;
            } else if Self::disturbs(track.path) {
                return false;
            }
        }
        if count < Self::FOLD_LIMIT {
            return false;
        }
        for track in tracks {
            if !track.residual {
                continue;
            }
            let left = 1.0 - track.progress(now);
            match track.path {
                Some(b"position") if track.has_point => self.fold_offset((track.first, track.second), left),
                Some(b"bounds.size.height") => self.fold_height(track.first, left),
                Some(b"bounds.size.width") => self.fold_width(track.first, left),
                _ => {}
            }
        }
        true
    }

    pub fn shows(change: f64) -> bool {
        change.abs() > 0.001
    }

    pub fn elapsed(begin: f64, now: f64) -> f64 {
        if begin == 0.0 { 0.0 } else { now - begin }
    }

    pub fn disturbs(path: Option<&[u8]>) -> bool {
        path.is_some_and(|path| path.starts_with(b"position") || path.starts_with(b"bounds"))
    }
}
