use safer_ffi::prelude::*;

const RATE: u32 = 60;
const MOST_RATE: f64 = 1000.;

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LoomScreen {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub work_x: f64,
    pub work_y: f64,
    pub work_width: f64,
    pub work_height: f64,
    pub scale: f64,
    pub id: u32,
    pub rate: u32,
    pub active: bool,
}

pub trait Connected {
    fn name(&self) -> &str;
    fn start(&self) -> [f64; 2];
    fn is_primary(&self) -> bool;
    fn has_origin(&self) -> bool;
}

pub fn ordered<Monitor: Connected>(mut monitors: Vec<Monitor>) -> Vec<Monitor> {
    monitors.sort_by(|a, b| {
        let ([x, y], [next_x, next_y]) = (a.start(), b.start());
        x.total_cmp(&next_x).then(y.total_cmp(&next_y)).then_with(|| a.name().cmp(b.name()))
    });
    let primary = monitors.iter().position(Monitor::is_primary).or_else(|| monitors.iter().position(Monitor::has_origin));
    if let Some(primary) = primary {
        monitors[..=primary].rotate_right(1);
    }
    monitors
}

pub fn numbers(monitors: &[impl Connected]) -> Vec<u32> {
    let mut order: Vec<_> = (0..monitors.len()).collect();
    order.sort_by_key(|index| monitors[*index].name());
    let mut numbers = vec![None; monitors.len()];
    for index in order {
        let name = monitors[index].name().to_lowercase();
        let mut number = name.bytes().fold(2_166_136_261, |number: u32, byte| (number ^ u32::from(byte)).wrapping_mul(16_777_619));
        while numbers.contains(&Some(number)) {
            number = number.wrapping_add(1);
        }
        numbers[index] = Some(number);
    }
    numbers.into_iter().flatten().collect()
}

pub fn rate(refresh: f64) -> u32 {
    if refresh > 1. { refresh.min(MOST_RATE).round() as u32 } else { RATE }
}
