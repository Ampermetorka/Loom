use crate::RAMP_FRAMES;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ramp {
    current: f32,
    target: f32,
    step: f32,
    left: usize,
}

impl Ramp {
    pub fn new(value: f32) -> Self {
        Self {
            current: value,
            target: value,
            step: 0.0,
            left: 0,
        }
    }

    pub fn move_to(&mut self, value: f32) {
        if value == self.target {
            return;
        }
        self.target = value;
        self.left = RAMP_FRAMES;
        self.step = (value - self.current) / RAMP_FRAMES as f32;
    }

    pub fn end(&mut self, frames: usize) {
        if frames == 0 {
            self.jump(0.0);
            return;
        }
        self.target = 0.0;
        self.left = frames;
        self.step = -self.current / frames as f32;
    }

    pub fn jump(&mut self, value: f32) {
        *self = Self::new(value);
    }

    #[inline(always)]
    pub fn advance(&mut self) -> f32 {
        if self.left > 0 {
            self.left -= 1;
            self.current = if self.left == 0 {
                self.target
            } else {
                self.current + self.step
            };
        }
        self.current
    }

    pub fn skip(&mut self, frames: usize) {
        for _ in 0..frames.min(self.left) {
            self.advance();
        }
    }

    pub(crate) fn pass(&mut self, current: f32, frames: usize) {
        self.current = current;
        self.left -= frames.min(self.left);
    }

    pub(crate) fn step(&self) -> f32 {
        self.step
    }

    pub(crate) fn target(&self) -> f32 {
        self.target
    }

    pub fn current(&self) -> f32 {
        self.current
    }

    pub fn frames_left(&self) -> usize {
        self.left
    }

    pub fn is_silent(&self) -> bool {
        self.left == 0 && self.current == 0.0
    }

    pub fn is_finite(&self) -> bool {
        self.current.is_finite() && self.target.is_finite() && self.step.is_finite()
    }
}

#[cfg(test)]
mod tests {
    use super::Ramp;

    #[test]
    fn end_over_zero_frames_jumps_to_finite_silence() {
        for start in [1.0, -0.5, 0.0] {
            let mut ramp = Ramp::new(start);
            ramp.end(0);
            assert!(ramp.is_finite(), "start={start}");
            assert!(ramp.is_silent(), "start={start}");
            assert_eq!(ramp.current(), 0.0, "start={start}");
            assert_eq!(ramp.target(), 0.0, "start={start}");
            assert_eq!(ramp.step(), 0.0, "start={start}");
            assert_eq!(ramp.frames_left(), 0, "start={start}");
            assert_eq!(ramp.advance(), 0.0, "start={start}");
        }

        let mut active = Ramp::new(0.25);
        active.move_to(1.0);
        active.end(0);
        assert!(active.is_finite());
        assert!(active.is_silent());
        assert_eq!(active.current(), 0.0);
        assert_eq!(active.step(), 0.0);
        assert_eq!(active.frames_left(), 0);
    }

    #[test]
    fn end_over_positive_frames_ramps_to_zero() {
        let mut single = Ramp::new(0.5);
        single.end(1);
        assert_eq!(single.frames_left(), 1);
        assert_eq!(single.step(), -0.5);
        assert_eq!(single.advance(), 0.0);
        assert!(single.is_silent());

        let mut four = Ramp::new(1.0);
        four.end(4);
        assert_eq!(four.step(), -0.25);
        assert_eq!(four.advance(), 0.75);
        assert_eq!(four.advance(), 0.5);
        assert_eq!(four.advance(), 0.25);
        assert_eq!(four.advance(), 0.0);
        assert!(four.is_silent());
    }
}
