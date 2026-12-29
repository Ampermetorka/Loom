use crate::Matrix;
use crate::math::{cross, dot, sub, unit};

pub(crate) struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        self.0 ^ self.0 >> 29
    }
    pub fn below(&mut self, count: usize) -> usize {
        (self.next() % count as u64) as usize
    }
    pub fn part(&mut self) -> f32 {
        (self.next() >> 40) as f32 / 16_777_216.
    }
    pub fn number(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.part()
    }
    pub fn signed(&mut self, reach: f32) -> f32 {
        (self.part() * 2. - 1.) * reach
    }
    pub fn point<const N: usize>(&mut self, reach: f32) -> [f32; N] {
        std::array::from_fn(|_| self.signed(reach))
    }
}

pub(crate) fn perspective(fov: f32, aspect: f32, near: f32, far: f32) -> Matrix {
    let y = 1. / (fov * 0.5).tan();
    let z = far / (near - far);
    [[y / aspect, 0., 0., 0.], [0., y, 0., 0.], [0., 0., z, -1.], [0., 0., z * near, 0.]]
}

pub(crate) fn ortho(width: f32, height: f32, near: f32, far: f32) -> Matrix {
    let z = 1. / (near - far);
    [[1. / width, 0., 0., 0.], [0., 1. / height, 0., 0.], [0., 0., z, 0.], [0., 0., near * z, 1.]]
}

pub(crate) fn look_at(eye: [f32; 3], target: [f32; 3]) -> Matrix {
    let ahead = unit(sub(target, eye));
    let up = if ahead[1].abs() > 0.999 { [0., 0., -1.] } else { [0., 1., 0.] };
    let side = unit(cross(ahead, up));
    let above = cross(side, ahead);
    let column = |i: usize| [side[i], above[i], -ahead[i], 0.];
    [column(0), column(1), column(2), [-dot(side, eye), -dot(above, eye), dot(ahead, eye), 1.]]
}

pub(crate) fn product(a: Matrix, b: Matrix) -> Matrix {
    b.map(|column| crate::math::transform(a, column))
}
