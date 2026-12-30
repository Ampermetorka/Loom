use super::*;
use loom_terrain_particles::rig::{GroundHit, GroundQuery};

pub(crate) struct Grounds<'a> {
    pub snapshot: &'a Snapshot<'a>,
    pub walker: Id,
}

impl Grounds<'_> {
    const NARROWEST: f32 = 0.25;

    pub fn hit(&self, q: GroundQuery) -> Option<GroundHit> {
        const REACH: f32 = 0.1;
        let height = self.height(q)?;
        let slope = |dx: f32, dz: f32| {
            let rise = |sign: f32| {
                let near = GroundQuery {
                    x: q.x + dx * sign,
                    z: q.z + dz * sign,
                    bottom: q.bottom - 1.,
                    ..q
                };
                self.height(near).map(|h| (h - height) * sign)
            };
            [rise(1.), rise(-1.)]
                .into_iter()
                .flatten()
                .filter(|rise| rise.abs() < REACH * 1.2)
                .min_by(|a, b| a.abs().total_cmp(&b.abs()))
                .map_or(0., |rise| rise / REACH)
        };
        let normal = normalized([-slope(REACH, 0.), 1., -slope(0., REACH)]);
        Some(GroundHit { height, normal })
    }

    fn height(&self, q: GroundQuery) -> Option<f32> {
        if ![q.x, q.z, q.top, q.bottom].iter().all(|v| v.is_finite()) || q.top <= q.bottom {
            return None;
        }
        let ground = |&key: &u64| {
            self.snapshot
                .get(self.snapshot.authored(key)?)
                .filter(|placed| placed.shown)?;
            let (height, _) = self.snapshot.ground(key, q.x, q.z)?;
            (q.bottom..=q.top).contains(&height).then_some(height)
        };
        let terrains = self.snapshot.data.lands.keys().filter_map(ground);
        let solids = (0..self.snapshot.data.nodes.len()).filter_map(|i| self.top(i, q));
        terrains.chain(solids).max_by(f32::total_cmp)
    }

    fn top(&self, i: usize, q: GroundQuery) -> Option<f32> {
        let tables = self.snapshot.data;
        let (id, placed) = self.snapshot.at(i)?;
        let bounds = placed.bounds?;
        let is_solid = tables.surfaces.get(i)?.is_some() && tables.links[i].motion == NONE;
        let is_under = (0..3).all(|axis| match axis {
            1 => bounds.lo[1] <= q.top && bounds.hi[1] >= q.bottom,
            _ => {
                let at = if axis == 0 { q.x } else { q.z };
                (bounds.lo[axis]..=bounds.hi[axis]).contains(&at)
                    && bounds.hi[axis] - bounds.lo[axis] >= Self::NARROWEST
            }
        });
        if !is_solid
            || !is_under
            || self.is_terrain(id)
            || self.is_terrain(self.snapshot.parent(id))
            || self.is_walker(id)
        {
            return None;
        }
        let inverse = inverse(placed.instance)?;
        let origin = xyz(transform(inverse, [q.x, q.top, q.z, 1.]));
        let distance = tables.nodes[i]
            .shape?
            .ray(origin, xyz(transform(inverse, [0., -1., 0., 0.])))?;
        (distance <= q.top - q.bottom).then_some(q.top - distance)
    }

    fn is_terrain(&self, id: impl Into<Option<Id>>) -> bool {
        id.into()
            .and_then(|id| self.snapshot.key(id))
            .is_some_and(|key| self.snapshot.has_ground(key))
    }

    fn is_walker(&self, id: Id) -> bool {
        std::iter::successors(Some(id), |&id| self.snapshot.parent(id)).any(|id| id == self.walker)
    }
}
