use super::*;
use crate::terrain::Land;
use loom_terrain_particles::terrain::{ColorStop, Grid, GridParams, Noise};

fn side(trust: Trust) -> usize {
    match trust {
        Trust::Untrusted => 128,
        Trust::User => 256,
        Trust::App => 512,
    }
}

fn list<'a>(r: Record<'a>, v: Value) -> Option<&'a [Value]> {
    let Value::List(id) = v else { return None };
    r.values.list(id).ok()
}

fn cells(r: Record<'_>, rows: Option<&[Value]>, trust: Trust) -> [usize; 2] {
    let size = r.list("size").unwrap_or_default();
    let limit = side(trust);
    let dimension = |i: usize, samples: Option<usize>| {
        let fallback = samples.unwrap_or(33).saturating_sub(1);
        (r.number(size.get(i).copied(), fallback as f32) as usize).clamp(1, limit)
    };
    let width = dimension(0, rows.and_then(|l| list(r, *l.first()?)).map(<[_]>::len));
    let depth = dimension(1, rows.map(<[_]>::len));
    [width, depth]
}

fn terrain(r: Record<'_>, trust: Trust, old: Option<Land>) -> Option<Land> {
    let height = Record::new(r.values, r.get("height").unwrap_or(Value::Null));
    let rows = height.list("_0");
    let [width, depth] = cells(r, rows, trust);
    let cell = r.float("cell", 1.).clamp(0.01, 100.);
    let mut heights = vec![0.; (width + 1) * (depth + 1)];
    match height.text("case") {
        Some("noise") => {
            let seed = height
                .get("seed")
                .and_then(|v| r.values.double(v))
                .filter(|n| n.is_finite())
                .unwrap_or(0.) as i32 as u32;
            Noise {
                seed,
                amplitude: height.float("amplitude", 1.).clamp(0., 1024.),
                scale: height.float("scale", 16.).clamp(0.01, 65536.),
                octaves: height.float("octaves", 4.).clamp(1., 8.) as usize,
            }
            .heights(width, depth, cell, &mut heights)
            .ok()?;
        }
        Some("grid") => {
            for (dst, row) in heights
                .chunks_exact_mut(width + 1)
                .zip(rows.unwrap_or_default())
            {
                if let Some(values) = list(r, *row) {
                    for (out, v) in dst.iter_mut().zip(values) {
                        *out = r.number(Some(*v), 0.).clamp(-1024., 1024.);
                    }
                }
            }
        }
        _ => heights.fill(height.float("_0", 0.).clamp(-1024., 1024.)),
    }
    let mut stops = Vec::<ColorStop>::new();
    for value in r.list("colors").unwrap_or_default().iter().take(16) {
        if let Some([h, c]) = list(r, *value)
            && let Some(h) = r.values.double(*h).filter(|h| h.is_finite())
        {
            let height = h.clamp(-1024., 1024.) as f32;
            let color = r.color(Some(*c), u32::MAX);
            if let Some(stop) = stops.iter_mut().find(|s| s.height == height) {
                stop.color = color;
            } else {
                stops.push(ColorStop { height, color });
            }
        }
    }
    stops.sort_by(|a, b| a.height.total_cmp(&b.height));
    let params = GridParams {
        width,
        depth,
        cell,
        step: r.float("step", 0.5).clamp(0.01, 100.),
        blocks: r.text("style") == Some("blocks"),
        stops: &stops,
        steep: r.get("steep").map(|v| r.color(Some(v), u32::MAX)),
    };
    if let Some(old) = old.filter(|old| old.is_made_of(&heights, params)) {
        return Some(old);
    }
    Grid::new(params, &heights).ok()?;
    Some(Land::new(heights, params))
}

impl DocumentScene {
    pub(super) fn has_room_for_land(&mut self, r: Record<'_>) -> bool {
        let rows = Record::new(r.values, r.get("height").unwrap_or(Value::Null)).list("_0");
        let [width, depth] = cells(r, rows, self.trust);
        let used: usize = self.driver.scene.lands().values().map(|land| land.params.width * land.params.depth).sum();
        used + width * depth <= side(self.trust).pow(2)
    }

    pub(super) fn land(&mut self, key: u64, r: Record<'_>, old: Option<Land>) -> Option<(u32, Bounds)> {
        let mut land = terrain(r, self.trust, old)?;
        land.redraw(self.trust)?;
        let slot = self.mesh_slot(key)?;
        self.driver.picture.parts(slot, land.parts.iter().map(|(_, mesh)| mesh));
        let bounds = land.bounds()?;
        self.driver.scene.lands().insert(key, land);
        Some((slot, bounds))
    }
}
