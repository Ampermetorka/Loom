use crate::glyph::{GlyphTriangle, cell_hash, hash, pick, slot};
use crate::math::{add, dot, mul, scale, sub, unit};
use crate::{ShadowMap, View};
use std::f64::consts::TAU;

#[derive(Clone, Debug, Default)]
pub struct Water {
    pub ripples: Vec<[f32; 2]>,
    pub rain: f32,
}

fn length([x, y]: [f32; 2]) -> f32 {
    (x * x + y * y).sqrt()
}

impl Water {
    fn drop(&self, p: [f32; 2], time: f32) -> f32 {
        let cell = p.map(|v| (v / 0.7).floor());
        if cell_hash(cell).is_none() {
            return 0.;
        }
        let h = hash((cell[0] as i32 as u32).wrapping_add(9001), (cell[1] as i32 as u32).wrapping_add(77));
        if ((h >> 8) & 255) as f32 / 255. >= self.rain {
            return 0.;
        }
        let phase = time * (5325. / 4096.) + (h & 65535) as f32 / 65535.;
        let life = phase - phase.floor();
        let offset = [((h >> 16) & 255) as f32 / 510., (h >> 24) as f32 / 510.];
        let gap = (length(sub(p, scale(add(add(cell, [0.25; 2]), offset), 0.7))) - life * 0.3).abs();
        (1. - gap / 0.025).max(0.) * (1. - life)
    }

    pub fn waves(&self, p: [f32; 2], time: f64, ink: f32, shadow: f32) -> f32 {
        if !time.is_finite() || ![p[0], p[1], ink, shadow].into_iter().all(f32::is_finite) {
            return 0.;
        }
        let time = (time % 4096.) as f32;
        let phase = time * (TAU / 4096.) as f32;
        let wave = (p[1] * 14. + (p[0] * 3. + phase * 652.).sin() * 1.2 + phase * 717.).sin();
        let glint = wave.max(0.).powf(28.) * 0.5 * shadow;
        let marks = if (p[1] * 3. + p[0] * 0.9 + phase * 196.).sin() >= 0.65 { 0.25 * ink } else { 0. };
        let mut rings = 0f32;
        for &ripple in self.ripples.iter().take(4) {
            let distance = length(sub(p, ripple));
            let crest = (distance * 20. - phase * 2282.).sin();
            if crest > 0. {
                rings += crest.powf(22.) * (-distance * 0.65).exp()
            }
        }
        if self.rain > 0. {
            rings += self.drop(p, time)
        }
        marks + glint + rings.min(1.) * 0.9
    }
}

fn streak(r: [f32; 3], l: [f32; 3], jitter: f32) -> f32 {
    let rr = r[0] * r[0] + r[2] * r[2];
    let ll = l[0] * l[0] + l[2] * l[2];
    if rr <= 1e-6 || ll <= 1e-6 {
        return 0.;
    }
    let lateral = 1. - (r[0] * l[0] + r[2] * l[2]) / (rr * ll).sqrt();
    let vertical = r[1] - l[1] + jitter;
    (-lateral / 0.0012 - vertical * vertical / 0.05).exp()
}

fn reflection(centre: [f32; 3], hash: u32, view: &View, shadow: f32) -> [f32; 3] {
    let [x, y, z] = unit(sub(view.eye, centre));
    let r = [-x, y, -z];
    let light = &view.light;
    let jitter = ((hash >> 24) as f32 / 255. - 0.5) * 0.06;
    let mut glow = scale(light.sun, streak(r, light.towards_sun, jitter) * shadow);
    for point in light.points.iter().take(4) {
        let d = sub(point.position, centre);
        let distance = dot(d, d).sqrt();
        let falloff = 1. - distance / (point.range * 2.5);
        if falloff > 0. {
            let dir = d.map(|v| v / distance.max(1e-4));
            glow = add(glow, scale(point.color, streak(r, dir, jitter) * falloff));
        }
    }
    glow
}

impl GlyphTriangle<'_> {
    pub(crate) fn water(
        &self,
        view: &View,
        map: Option<&ShadowMap>,
        base: [f32; 3],
        world: [f32; 3],
        dx: [f32; 3],
        dy: [f32; 3],
    ) -> [f32; 3] {
        let light = &view.light;
        let shadow = map.map_or(1., |m| m.visibility(world, [0., 1., 0.]));
        let keep = light.shadow_ambient + (1. - light.shadow_ambient) * shadow;
        let eye = unit(sub(view.eye, world));
        let fresnel = (1. - eye[1].clamp(0., 1.)).powf(4.);
        let lit = mul(base, add(scale(light.ambient, 0.5), [0.08; 3]));
        let sky = scale(light.fog_color, fresnel * 0.3);
        let mut color = scale(add(lit, sky), keep);
        let cloud = light.clouds.as_ref().map_or(1., |c| c.sunlight(world));
        color = scale(color, 1. - 0.3 * (1. - cloud));
        let p = [world[0], world[2]];
        let size = self.g.cell;
        let drift = (self.detail.time * 0.12) as f32;
        let grid = [(p[0] + drift) / size[0], p[1] / size[1]];
        let cell = grid.map(f32::floor);
        let Some(h) = cell_hash(cell) else { return light.distance_fogged(view.eye, color, world) };
        let centre = [(cell[0] + 0.5) * size[0] - drift, world[1], (cell[1] + 0.5) * size[1]];
        let glow = reflection(centre, h, view, shadow * cloud);
        let level = glow[0].max(glow[1]).max(glow[2]);
        let gradient = |d: [f32; 3]| {
            let v = sub(self.interpolate(d, |v| v.world), scale(world, d[0] + d[1] + d[2]));
            [v[0] / size[0], v[2] / size[1]]
        };
        let uv = sub(grid, cell);
        let across = gradient(dx);
        let down = gradient(dy);
        if level > 0.18 {
            let (code, brightness) = if level > 0.55 { (b'=', 1.4) } else { (b'-', 0.8) };
            if let Some(letter) = self.glyph(code) {
                let ink = letter.ink(uv, across, down);
                color = add(color, scale(glow, ink * brightness / level));
            }
        } else {
            let mut choice = h;
            let live = self.g.live;
            if live.enabled() {
                let mut phase = self.detail.time * f64::from(live.rate) + f64::from((h >> 8) & 255) / 255.;
                if live.wind > 0. {
                    phase += self.detail.gust(world) * f64::from(live.wind)
                }
                if let Some(turn) = slot(phase) {
                    choice = pick(h, turn)
                }
            }
            if let Some(letter) = self.picked(choice) {
                let ink = letter.ink(uv, across, down);
                if ink > 0. {
                    let tint = add(add(scale(base, 0.65), [0.35; 3]), scale(light.sun, 0.15));
                    let waves = self.detail.water.waves(p, self.detail.time, self.g.ink, shadow);
                    color = add(color, scale(tint, ink * waves * keep));
                }
            }
        }
        light.distance_fogged(view.eye, color, world)
    }
}

#[cfg(test)]
mod tests;
