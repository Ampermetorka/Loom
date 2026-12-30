use super::Point;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EventPhase(pub u64);
impl EventPhase {
    pub const BEGAN: Self = Self(1);
    pub const STATIONARY: Self = Self(2);
    pub const CHANGED: Self = Self(4);
    pub const ENDED: Self = Self(8);
    pub const CANCELLED: Self = Self(16);
    pub const MAY_BEGIN: Self = Self(32);
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum WheelState<H> {
    #[default]
    Idle,
    Waiting(H),
    Tracking {
        translation: f64,
        skip_change: bool,
    },
    SuppressingMomentum,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WheelStep {
    Ignore,
    Report,
    Update(f64),
    End {
        translation: f64,
        updates: bool,
        cancelled: bool,
        consumes: bool,
    },
}

impl<H> WheelState<H> {
    pub fn tracking(&self) -> bool {
        matches!(self, Self::Tracking { .. })
    }
    pub fn is_idle(&self) -> bool {
        matches!(self, Self::Idle)
    }
    pub fn hold(&mut self, event: H) {
        *self = Self::Waiting(event);
    }
    pub fn release(&mut self) -> Option<H> {
        if matches!(self, Self::Waiting(_))
            && let Self::Waiting(held) = std::mem::take(self)
        {
            Some(held)
        } else {
            None
        }
    }
    pub fn begin(&mut self, dx: f64, horizontal: bool) -> Option<f64> {
        *self = Self::Tracking {
            translation: if horizontal { 0.0 } else { dx },
            skip_change: horizontal,
        };
        (!horizontal).then_some(dx)
    }
    pub fn consumes_momentum(&mut self, phase: EventPhase) -> bool {
        match self {
            Self::Tracking { .. } => true,
            Self::SuppressingMomentum => {
                if phase.0 & (EventPhase::ENDED.0 | EventPhase::CANCELLED.0) != 0 {
                    *self = Self::Idle;
                }
                true
            }
            _ => false,
        }
    }
    pub fn track(&mut self, phase: EventPhase, dx: f64, horizontal: bool) -> Option<WheelStep> {
        let Self::Tracking {
            translation,
            skip_change,
        } = self
        else {
            return None;
        };
        Some(match phase {
            EventPhase::CHANGED => {
                if !*skip_change {
                    *translation += dx;
                }
                *skip_change = false;
                WheelStep::Update(*translation)
            }
            EventPhase::STATIONARY => WheelStep::Report,
            EventPhase::ENDED | EventPhase::CANCELLED => {
                let delta = if !horizontal && phase == EventPhase::ENDED {
                    dx
                } else {
                    0.0
                };
                let end = *translation + delta;
                *self = if horizontal {
                    Self::Idle
                } else {
                    Self::SuppressingMomentum
                };
                WheelStep::End {
                    translation: end,
                    updates: delta != 0.0,
                    cancelled: !horizontal && phase == EventPhase::CANCELLED,
                    consumes: !horizontal,
                }
            }
            _ => WheelStep::Ignore,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RevealRow {
    pub instance: crate::identity::InstanceId,
    pub rtl: bool,
}
pub trait RevealHost {
    type Held;
    fn horizontal_start(&self) -> bool;
    fn sideways(&self, delta: Point) -> bool;
    fn inverted(&self) -> bool;
    fn active(&self) -> bool;
    fn open(&self) -> bool;
    fn revealed(&self) -> Option<crate::identity::InstanceId>;
    fn hit(&mut self, point: Point) -> Option<RevealRow>;
    fn direction_allowed(&mut self, direction: f64) -> bool;
    fn held(&mut self, point: Point, delta: Point) -> Self::Held;
    fn begin(&mut self, row: RevealRow, direction: f64) -> bool;
    fn started(&mut self);
    fn update(&mut self, translation: f64);
    fn end(&mut self, translation: f64, cancelled: bool);
    fn claim(&mut self);
    fn close(&mut self);
    fn replay(&mut self, event: Self::Held);
}
#[derive(Clone, Debug)]
pub struct SwipeWheel<H> {
    pub state: WheelState<H>,
    pub candidate: Option<RevealRow>,
}
impl<H> Default for SwipeWheel<H> {
    fn default() -> Self {
        Self {
            state: WheelState::Idle,
            candidate: None,
        }
    }
}
pub fn vertical(dx: f64, dy: f64) -> bool {
    dy != 0.0 && dy.abs() >= dx.abs()
}
pub fn direction(dx: f64, dy: f64, phase: EventPhase) -> Option<f64> {
    (matches!(phase, EventPhase::BEGAN | EventPhase::CHANGED) && dx.abs() > dy.abs())
        .then_some(if dx > 0.0 { 1.0 } else { -1.0 })
}
impl<H> SwipeWheel<H> {
    pub fn route(
        &mut self,
        host: &mut impl RevealHost<Held = H>,
        phase: EventPhase,
        momentum: EventPhase,
        at: Option<Point>,
        delta: Point,
    ) -> bool {
        if momentum.0 != 0 {
            return self.state.consumes_momentum(momentum);
        }
        let horizontal = host.horizontal_start();
        if phase == EventPhase::MAY_BEGIN {
            return !horizontal && at.and_then(|p| host.hit(p)).is_some();
        }
        let dx = if host.inverted() { delta.x } else { -delta.x };
        if phase == EventPhase::BEGAN {
            if self.state.tracking() {
                host.close();
            }
            self.state = WheelState::Idle;
            self.candidate = if !horizontal || host.sideways(Point { x: dx, y: delta.y }) {
                at.and_then(|p| host.hit(p))
            } else {
                None
            };
        } else if let Some(step) = self.state.track(phase, dx, horizontal) {
            match step {
                WheelStep::Ignore => (),
                WheelStep::Report => host.claim(),
                WheelStep::Update(t) => {
                    host.update(t);
                    host.claim();
                }
                WheelStep::End {
                    translation,
                    updates,
                    cancelled,
                    consumes,
                } => {
                    if updates {
                        host.update(translation);
                    }
                    host.end(translation, cancelled);
                    return consumes;
                }
            }
            return true;
        }
        if horizontal && matches!(phase, EventPhase::ENDED | EventPhase::CANCELLED) {
            return false;
        }
        let vertical = vertical(dx, delta.y);
        let Some(row) = self.candidate else {
            if host.active() && vertical && host.open() {
                host.close();
            }
            return false;
        };
        if dx == 0.0 && delta.y == 0.0 {
            if phase == EventPhase::BEGAN
                && let Some(p) = at
            {
                self.state.hold(host.held(p, delta));
                return true;
            }
            if matches!(phase, EventPhase::CHANGED | EventPhase::STATIONARY) {
                return true;
            }
        }
        self.candidate = None;
        if let Some(dir) = direction(dx, delta.y, phase)
            && (host.revealed() == Some(row.instance)
                || host.direction_allowed(if row.rtl { -dir } else { dir }))
            && host.begin(row, dir)
        {
            host.started();
            if let Some(t) = self.state.begin(dx, horizontal) {
                host.update(t);
            }
            host.claim();
            return true;
        }
        if let Some(held) = self.state.release()
            && vertical
        {
            host.replay(held);
        }
        if vertical && host.open() {
            host.close();
        }
        false
    }
}

#[cfg(test)]
#[path = "swipe_wheel_tests.rs"]
mod tests;
