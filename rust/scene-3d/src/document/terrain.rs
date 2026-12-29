use super::*;
use crate::terrain::Land;
use loom_terrain_particles::{
    terrain::{ColorStop, Grid, GridParams, Noise},
    tiles::{Tile, TileScratch},
};

pub(super) fn terrain(r: Record<'_>, trust: Trust) -> Option<(Mesh, Land)> {
    let height = Record::new(r.values, r.get("height").unwrap_or(Value::Null));
    let list = |v: Value| {
        if let Value::List(id) = v {
            r.values.list(id).ok()
        } else {
            None
        }
    };
    let rows = height.list("_0");
    let size = r.list("size").unwrap_or_default();
    let limit = match trust {
        Trust::Untrusted => 128,
        Trust::User => 256,
        Trust::App => 512,
    };
    let dimension = |i: usize, samples: Option<usize>| {
        let fallback = samples.unwrap_or(33).saturating_sub(1);
        (r.number(size.get(i).copied(), fallback as f32) as usize).clamp(1, limit)
    };
    let width = dimension(0, rows.and_then(|l| list(*l.first()?)).map(<[_]>::len));
    let depth = dimension(1, rows.map(<[_]>::len));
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
                if let Some(values) = list(*row) {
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
        if let Some([h, c]) = list(*value)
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
    let grid = Grid::new(params, &heights).ok()?;
    let mut scratch = TileScratch::default();
    let mut tile = Mesh::default();
    let mut mesh = Mesh::default();
    let limit = trust.limits().triangles * 3;
    for i in 0..grid.chunk_count() {
        Tile::new(&grid, i)
            .ok()?
            .mesh(&mut scratch, &mut tile)
            .ok()?;
        if mesh.vertices.len() + tile.vertices.len() > limit
            || mesh.indices.len() + tile.indices.len() > limit
        {
            return None;
        }
        let base = mesh.vertices.len() as u32;
        mesh.vertices.extend_from_slice(&tile.vertices);
        mesh.indices.extend(tile.indices.iter().map(|i| base + i));
    }
    mesh.compute_bounds();
    mesh.is_valid_for_upload().then(|| (mesh, Land::new(heights, params)))
}
