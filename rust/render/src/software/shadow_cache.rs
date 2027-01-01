use std::collections::HashMap;

pub const SHADOW_AREA: usize = 1 << 20;
pub const ALPHA_SHADOW_BYTES: usize = 4 << 20;

pub struct AlphaShadow {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

pub struct ShadowCache<S> {
    shadows: HashMap<[u32; 9], (S, usize, bool)>,
    shadow_pixels: usize,
    alpha_shadows: HashMap<[u32; 9], (AlphaShadow, usize, bool)>,
    alpha_shadow_bytes: usize,
}

impl<S> Default for ShadowCache<S> {
    fn default() -> Self {
        Self { shadows: HashMap::new(), shadow_pixels: 0, alpha_shadows: HashMap::new(), alpha_shadow_bytes: 0 }
    }
}

pub fn key(size: [f32; 2], radii: [f32; 4], sigma: f32, color: u32, resolution: f32) -> [u32; 9] {
    let [w, h] = size.map(f32::to_bits);
    let [tl, tr, br, bl] = radii.map(f32::to_bits);
    [w, h, tl, tr, br, bl, sigma.to_bits(), color, resolution.to_bits()]
}

fn cached<T>(map: &mut HashMap<[u32; 9], (T, usize, bool)>, used: &mut usize, limit: usize, key: [u32; 9], build: impl FnOnce() -> Option<T>, size: impl FnOnce(&T) -> usize, draw: impl FnOnce(&T)) -> bool {
    if let Some((value, _, hit)) = map.get_mut(&key) {
        *hit = true;
        draw(value);
        return true;
    }
    let Some(value) = build() else { return false };
    draw(&value);
    let cost = size(&value);
    let next = used.saturating_add(cost);
    if next <= limit {
        *used = next;
        map.insert(key, (value, cost, true));
    }
    true
}

impl<S> ShadowCache<S> {
    pub fn sweep(&mut self) {
        self.shadows.retain(|_, (_, _, used)| std::mem::take(used));
        self.shadow_pixels = self.shadows.values().map(|(_, cost, _)| *cost).sum();
        self.alpha_shadows.retain(|_, (_, _, used)| std::mem::take(used));
        self.alpha_shadow_bytes = self.alpha_shadows.values().map(|(_, cost, _)| *cost).sum();
    }
    pub fn shadow_count(&self) -> usize { self.shadows.len() }
    pub fn shadow_pixels(&self) -> usize { self.shadow_pixels }
    pub fn alpha_shadow_count(&self) -> usize { self.alpha_shadows.len() }
    pub fn shadow(&mut self, key: [u32; 9], build: impl FnOnce() -> Option<S>, pixels: impl FnOnce(&S) -> usize, stamp: impl FnOnce(&S)) -> bool {
        cached(&mut self.shadows, &mut self.shadow_pixels, SHADOW_AREA, key, build, pixels, stamp)
    }
    pub fn alpha_shadow(&mut self, key: [u32; 9], build: impl FnOnce() -> Option<AlphaShadow>, draw: impl FnOnce(&AlphaShadow)) -> bool {
        cached(&mut self.alpha_shadows, &mut self.alpha_shadow_bytes, ALPHA_SHADOW_BYTES, key, build, |s| s.pixels.len(), draw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_miss_sweep_and_budgets() {
        let mut cache = ShadowCache::<usize>::default();
        let k1 = key([120., 80.], [12., 12., 12., 4.], 3., 0x40, 1.);
        let mut builds = 0;
        assert!(cache.alpha_shadow(k1, || { builds += 1; Some(AlphaShadow { width: 4, height: 4, pixels: vec![7; 16] }) }, |s| assert_eq!(s.pixels.len(), 16)));
        assert!(cache.alpha_shadow(k1, || { builds += 1; Some(AlphaShadow { width: 4, height: 4, pixels: vec![9; 16] }) }, |s| assert_eq!(s.pixels[0], 7)));
        assert_eq!((builds, cache.alpha_shadow_count(), cache.alpha_shadow_bytes), (1, 1, 16));
        cache.sweep();
        assert_eq!(cache.alpha_shadow_count(), 1);
        cache.sweep();
        assert_eq!((cache.alpha_shadow_count(), cache.alpha_shadow_bytes), (0, 0));
        assert!(cache.alpha_shadow([1; 9], || Some(AlphaShadow { width: 1, height: 1, pixels: vec![0; ALPHA_SHADOW_BYTES + 1] }), |_| {}));
        assert_eq!(cache.alpha_shadow_count(), 0);

        let ck1 = key([50., 50.], [4.; 4], 2., 0x3366ccff, 1.);
        assert!(cache.shadow(ck1, || Some(SHADOW_AREA), |&p| p, |_| {}));
        assert!(cache.shadow([2; 9], || Some(1), |&p| p, |_| {}));
        assert_eq!((cache.shadow_count(), cache.shadow_pixels()), (1, SHADOW_AREA));
        cache.sweep();
        assert_eq!(cache.shadow_count(), 1);
        cache.sweep();
        assert_eq!((cache.shadow_count(), cache.shadow_pixels()), (0, 0));
    }
}
