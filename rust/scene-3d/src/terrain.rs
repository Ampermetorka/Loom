#[cfg(all(target_vendor = "apple", target_arch = "aarch64"))]
use super::apple_math::inverse;
use super::*;
use loom_physics::heightfield::HeightSamples;
use loom_terrain_particles::{
    Error,
    terrain::{self, Brush, ColorStop, Grid, GridParams, HeightField},
    tiles::{Tile, TileScratch},
};
pub struct Terrain<'a> {
    grid: HeightField<'a>,
    size: [usize; 2],
    origin: [f32; 2],
    cell: f32,
    blocks: bool,
}
impl<'a> Terrain<'a> {
    pub fn new(p: GridParams<'_>, heights: &'a [f32]) -> Result<Self, Error> {
        Ok(Self::from_grid(p, Grid::new(p, heights)?.into_field()))
    }
    #[inline]
    pub fn borrow_samples(p: GridParams<'_>, heights: &'a [f32]) -> Result<Self, Error> {
        Ok(Self::from_grid(p, HeightField::borrow(p, heights)?))
    }
    #[inline]
    fn from_grid(p: GridParams<'_>, grid: HeightField<'a>) -> Self {
        Self {
            grid,
            size: [p.width, p.depth],
            origin: p.origin(),
            cell: p.cell,
            blocks: p.blocks,
        }
    }
    #[inline]
    pub fn surface(&self, x: f32, z: f32) -> Option<(f32, V)> {
        let hit = self.grid.surface_with_normal(x, z, normalized)?;
        Some((hit.height, hit.normal))
    }
    #[inline]
    pub fn ray(&self, o: V, d: V) -> Option<(f32, V)> {
        if !o.into_iter().chain(d).all(f32::is_finite) {
            return None;
        }
        if d[0] == 0. && d[2] == 0. {
            let (height, normal) = self.surface(o[0], o[2])?;
            let t = (height - o[1]) / d[1];
            return (t >= 0. && t.is_finite()).then_some((t, normal));
        }
        if self.blocks {
            self.traverse::<true>(o, d)
        } else {
            self.traverse::<false>(o, d)
        }
    }

    #[inline(always)]
    fn traverse<const BLOCKS: bool>(&self, o: V, d: V) -> Option<(f32, V)> {
        let (mut start, mut end) = (0f32, f32::MAX);
        for (k, lo) in [0, 2].into_iter().zip(self.origin) {
            if d[k] == 0. {
                if o[k] < lo || o[k] > -lo {
                    return None;
                }
            } else {
                let a = (lo - o[k]) / d[k];
                let b = (-lo - o[k]) / d[k];
                start = start.max(a.min(b));
                end = end.min(a.max(b))
            }
        }
        if start > end || !start.is_finite() {
            return None;
        }
        let entry = add(o, scale(d, start));
        if !entry[0].is_finite() || !entry[2].is_finite() {
            return None;
        }
        let cell = self.cell;
        let [x, z] = self.origin;
        let [w, h] = self.size;
        let mut i = (((entry[0] - x) / cell) as usize).min(w - 1);
        let mut j = (((entry[2] - z) / cell) as usize).min(h - 1);
        let [dx, dz] = [d[0], d[2]].map(|v| if v > 0. { 1isize } else { -1 });
        let boundary = |k: usize, index: usize, origin: f32, delta: isize| {
            if d[k] == 0. {
                f32::INFINITY
            } else {
                (origin + (index + (delta > 0) as usize) as f32 * cell - o[k]) / d[k]
            }
        };
        let mut tx = boundary(0, i, x, dx);
        let mut tz = boundary(2, j, z, dz);
        let mut previous: Option<f32> = None;
        let mut wall = [0.; 3];
        while i < w && j < h {
            let a = [
                x + i as f32 * cell,
                self.grid.sample(i, j)?,
                z + j as f32 * cell,
            ];
            let next = tx.min(tz).min(end);
            if BLOCKS {
                let y = o[1] + d[1] * start;
                if let Some(p) = previous {
                    if p != a[1] && y >= p.min(a[1]) && y <= p.max(a[1]) {
                        return Some((start, if p < a[1] { wall } else { wall.map(|x| 0. - x) }));
                    }
                }
                if d[1] != 0. {
                    let t = (a[1] - o[1]) / d[1];
                    if t >= start && t <= next {
                        return Some((t, [0., 1., 0.]));
                    }
                }
                previous = Some(a[1])
            } else {
                let b = self.grid.raw(i + 1, j)?;
                let c = self.grid.raw(i, j + 1)?;
                let far = self.grid.raw(i + 1, j + 1)?;
                let mut best: Option<(f32, V)> = None;
                for upper in [false, true] {
                    let n = if upper {
                        [c - far, cell, b - far]
                    } else {
                        [a[1] - b, cell, a[1] - c]
                    };
                    let denom = dot(d, n);
                    if denom == 0. {
                        continue;
                    }
                    let anchor = if upper {
                        [x + (i + 1) as f32 * cell, far, z + (j + 1) as f32 * cell]
                    } else {
                        a
                    };
                    let t = dot(sub(anchor, o), n) / denom;
                    if !(t >= start && t <= next) {
                        continue;
                    }
                    let p = add(o, scale(d, t));
                    let diag = (p[0] - a[0]) + (p[2] - a[2]);
                    if (if upper { diag >= cell } else { diag <= cell })
                        && best.is_none_or(|b| t < b.0)
                    {
                        best = Some((t, normalized(n)))
                    }
                }
                if best.is_some() {
                    return best;
                }
            }
            if next >= end {
                break;
            }
            let cross_z = tz <= tx;
            if tx <= tz {
                i = i.wrapping_add_signed(dx);
                tx = boundary(0, i, x, dx);
                wall = [-dx as f32, 0., 0.]
            }
            if cross_z {
                j = j.wrapping_add_signed(dz);
                tz = boundary(2, j, z, dz);
                wall = [0., 0., -dz as f32]
            }
            start = next
        }
        None
    }
}

pub(crate) struct Land {
    pub samples: std::sync::Arc<std::sync::RwLock<HeightSamples>>,
    pub params: GridParams<'static>,
    stops: Vec<ColorStop>,
    steep: Option<u32>,
    source: Option<Vec<f32>>,
    stale: Vec<usize>,
    pub parts: Vec<(Bounds, loom_raster_3d::Mesh)>,
}
impl Land {
    pub(crate) fn new(heights: Vec<f32>, params: GridParams<'_>) -> Self {
        let step = if params.blocks { params.step } else { 0. };
        let samples = HeightSamples::new(heights, params.width + 1, params.depth + 1, step);
        let chunks = params.width.div_ceil(terrain::CHUNK_SIDE) * params.depth.div_ceil(terrain::CHUNK_SIDE);
        Self {
            samples: std::sync::Arc::new(samples.into()),
            params: GridParams { stops: &[], steep: None, ..params },
            stops: params.stops.to_vec(),
            steep: params.steep,
            source: None,
            stale: (0..chunks).collect(),
            parts: Vec::with_capacity(chunks),
        }
    }

    pub(crate) fn is_made_of(&self, heights: &[f32], params: GridParams<'_>) -> bool {
        let Ok(samples) = self.samples.read() else { return false };
        params == GridParams { stops: &self.stops, steep: self.steep, ..self.params }
            && self.source.as_ref().unwrap_or(&samples.heights) == heights
    }

    pub(crate) fn sculpt(&mut self, matrix: Matrix, [x, z]: [f32; 2], radius: f32, amount: f32) -> Option<Vec<usize>> {
        let [left, back] = self.params.origin();
        let whole = Bounds { lo: [left, -1100., back], hi: [-left, 1100., -back] }.placed(matrix);
        let reach = Bounds { lo: [x - radius, whole.lo[1], z - radius], hi: [x + radius, whole.hi[1], z + radius] };
        let reach = reach.placed(inverse(matrix)?);
        let brush = Brush {
            center: [x, z],
            radius,
            amount,
            scale_y: length(xyz(matrix[1])),
            local_min: [reach.lo[0], reach.lo[2]],
            local_max: [reach.hi[0], reach.hi[2]],
            world_x: matrix.map(|column| column[0]),
            world_z: matrix.map(|column| column[2]),
        };
        let mut samples = self.samples.write().ok()?;
        self.source.get_or_insert_with(|| samples.heights.clone());
        let mut changed = Vec::new();
        terrain::sculpt(self.params, &mut samples.heights, brush, &mut changed).ok()?;
        self.stale.extend(&changed);
        Some(changed)
    }

    pub(crate) fn redraw(&mut self, trust: Trust) -> Option<bool> {
        let mut stale = std::mem::take(&mut self.stale);
        if stale.is_empty() {
            return Some(false);
        }
        stale.sort_unstable();
        stale.dedup();
        let samples = self.samples.read().ok()?;
        let params = GridParams { stops: &self.stops, steep: self.steep, ..self.params };
        let grid = Grid::borrow_samples(params, &samples.heights).ok()?;
        let mut scratch = TileScratch::default();
        let mut left = trust.limits().triangles * 3;
        for chunk in stale {
            let mut mesh = loom_terrain_particles::Mesh::default();
            Tile::new(&grid, chunk).ok()?.mesh(&mut scratch, &mut mesh).ok()?;
            mesh.compute_bounds();
            left = left.checked_sub(mesh.vertices.len().max(mesh.indices.len()))?;
            if !mesh.is_valid_for_upload() {
                return None;
            }
            let part = (Bounds { lo: mesh.lo, hi: mesh.hi }, generated_mesh(mesh, trust).ok()?);
            if let Some(old) = self.parts.get_mut(chunk) {
                *old = part;
            } else {
                self.parts.push(part);
            }
        }
        Some(true)
    }

    pub(crate) fn bounds(&self) -> Option<Bounds> {
        self.parts.iter().map(|(bounds, _)| *bounds).reduce(Bounds::union)
    }

    pub(crate) fn read<T>(&self, ask: impl FnOnce(Terrain<'_>) -> Option<T>) -> Option<T> {
        let samples = self.samples.read().ok()?;
        ask(Terrain::borrow_samples(self.params, &samples.heights).ok()?)
    }
}

pub struct Ground<'g, 'a> {
    terrain: &'g Terrain<'a>,
    matrix: Matrix,
    inverse: Matrix,
    direction: V,
    start: f32,
    vertical: bool,
}

impl Ground<'_, '_> {
    #[inline]
    pub fn height(&self, x: f32, z: f32) -> Option<f32> {
        self.hit(x, z).map(|(height, _)| height)
    }

    pub fn surface(&self, x: f32, z: f32) -> Option<(f32, V)> {
        let (height, normal) = self.hit(x, z)?;
        let axes = [0, 1, 2].map(|i| dot(xyz(self.inverse[i]), normal));
        Some((height, normalized(axes)))
    }

    #[inline(always)]
    fn hit(&self, x: f32, z: f32) -> Option<(f32, V)> {
        let origin = xyz(transform(self.inverse, [x, self.start, z, 1.]));
        let ([x, y, z], normal) = if self.vertical {
            let hit = self
                .terrain
                .grid
                .surface_with_normal(origin[0], origin[2], |n| n)?;
            ([origin[0], hit.height, origin[2]], hit.normal)
        } else {
            let (distance, normal) = self.terrain.ray(origin, self.direction)?;
            (add(origin, scale(self.direction, distance)), normal)
        };
        Some((transform(self.matrix, [x, y, z, 1.])[1], normal))
    }
}

impl<'a> Terrain<'a> {
    pub fn placed(&self, matrix: Matrix) -> Option<Ground<'_, 'a>> {
        let inverse = inverse(matrix)?;
        let direction = xyz(inverse[1]).map(|n| -n);
        let vertical = direction[0] == 0. && direction[2] == 0.;
        let start = if vertical {
            0.
        } else {
            let extent = matrix[0][1].abs() * -self.origin[0]
                + matrix[1][1].abs() * 1100.
                + matrix[2][1].abs() * -self.origin[1];
            let top = matrix[3][1] + extent;
            top + (top.abs() * f32::EPSILON * 2.).max(1.)
        };
        Some(Ground {
            terrain: self,
            matrix,
            inverse,
            direction,
            start,
            vertical,
        })
    }
}
