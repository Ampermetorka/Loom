pub type Matrix = [[f32; 4]; 4];
pub const IDENTITY: Matrix = [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [0., 0., 0., 1.]];

#[inline]
pub fn add<const N: usize>(a: [f32; N], b: [f32; N]) -> [f32; N] {
    std::array::from_fn(|i| a[i] + b[i])
}

#[inline]
pub fn sub<const N: usize>(a: [f32; N], b: [f32; N]) -> [f32; N] {
    std::array::from_fn(|i| a[i] - b[i])
}

#[inline]
pub fn mul<const N: usize>(a: [f32; N], b: [f32; N]) -> [f32; N] {
    std::array::from_fn(|i| a[i] * b[i])
}

#[inline]
pub fn scale<const N: usize>(a: [f32; N], s: f32) -> [f32; N] {
    a.map(|v| v * s)
}

#[inline]
pub fn mix<const N: usize>(a: [f32; N], b: [f32; N], t: f32) -> [f32; N] {
    add(a, scale(sub(b, a), t))
}

#[inline]
pub fn xyz([x, y, z, _]: [f32; 4]) -> [f32; 3] {
    [x, y, z]
}

#[inline]
pub fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
pub fn transform(m: Matrix, p: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|i| m[0][i] * p[0] + m[1][i] * p[1] + m[2][i] * p[2] + m[3][i] * p[3])
}

#[inline]
pub(crate) fn interpolate<const N: usize>(v: [[f32; N]; 3], w: [f32; 3]) -> [f32; N] {
    std::array::from_fn(|i| v[0][i] * w[0] + v[1][i] * w[1] + v[2][i] * w[2])
}

#[inline]
pub(crate) fn shares(w: [f32; 3]) -> [f32; 3] {
    let sum = w[0] + w[1] + w[2];
    if sum > 0. { w.map(|a| a / sum) } else { [1. / 3.; 3] }
}

#[inline]
pub(crate) fn pack(rgb: [f32; 3]) -> u32 {
    let [r, g, b] = rgb.map(|x| (x.clamp(0., 1.) * 255. + 0.5) as u8);
    u32::from_le_bytes([r, g, b, 255])
}

#[inline(always)]
pub(crate) fn whole(x: f32) -> u32 {
    let near = x + 8_388_608.;
    (near.to_bits() - u32::from(near - 8_388_608. > x)) & 0x7f_ffff
}

#[inline(always)]
pub(crate) fn at_least(x: f32, low: f32) -> f32 {
    if x > low { x } else { low }
}

#[inline(always)]
pub(crate) fn at_most(x: f32, high: f32) -> f32 {
    if x < high { x } else { high }
}

#[inline(always)]
pub(crate) fn part(x: f32) -> f32 {
    at_most(at_least(x, 0.), 1.)
}

#[inline(always)]
pub(crate) fn packed([r, g, b]: [f32; 3]) -> u32 {
    let byte = |x: f32| whole(part(x) * 255. + 0.5);
    byte(r) | byte(g) << 8 | byte(b) << 16 | 0xff00_0000
}

#[inline(always)]
pub(crate) fn floor(x: f32) -> f32 {
    if cfg!(any(target_arch = "aarch64", target_feature = "sse4.1")) {
        return x.floor();
    }
    let size = x.abs();
    let near = (size + 8_388_608. - 8_388_608.).copysign(x);
    let below = if near > x { near - 1. } else { near };
    if size < 8_388_608. { below } else { x }
}

#[inline]
pub fn unit(v: [f32; 3]) -> [f32; 3] {
    let n = dot(v, v);
    if n > 0. {
        let length = n.sqrt();
        v.map(|a| a / length)
    } else {
        v
    }
}

#[inline]
pub fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
