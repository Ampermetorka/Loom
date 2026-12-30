use super::*;
use loom_terrain_particles::rig_math::SwayState;

const MAX_SWAYS: usize = 2048;

pub(crate) struct SwaySpec {
    pub wind: bool,
    pub push: Vec<String>,
    pub radius: f32,
    pub stiffness: f32,
    pub damping: f32,
    pub amount: f32,
    pub kick: Option<u64>,
    pub seed: u32,
}

pub(crate) struct Air<'a> {
    pub wind: V,
    pub gust: f32,
    pub planes: &'a [V4],
}

struct Sway {
    spec: SwaySpec,
    movers: Vec<u64>,
    state: SwayState,
    kick: Option<u64>,
    kicks: u32,
    tilt: Option<Matrix>,
}

#[derive(Default)]
pub(crate) struct Sways(std::collections::BTreeMap<u64, Sway>);

impl Sways {
    pub(crate) fn set(&mut self, key: u64, spec: Option<SwaySpec>) {
        let Some(spec) = spec else {
            self.0.remove(&key);
            return;
        };
        if let Some(sway) = self.0.get_mut(&key) {
            sway.spec = spec;
        } else if self.0.len() < MAX_SWAYS {
            let sway = Sway {
                spec,
                movers: Vec::new(),
                state: SwayState::default(),
                kick: None,
                kicks: 0,
                tilt: None,
            };
            self.0.insert(key, sway);
        }
    }

    pub(crate) fn retain(&mut self, keep: impl Fn(&u64) -> bool) {
        self.0.retain(|key, _| keep(key));
    }

    pub(crate) fn resolve(&mut self, find: impl Fn(&str) -> Option<u64>) {
        for sway in self.0.values_mut() {
            sway.movers.clear();
            sway.movers
                .extend(sway.spec.push.iter().filter_map(|name| find(name)));
        }
    }

    pub(crate) fn speeds(&self) -> Vec<(u64, f32)> {
        self.0.iter().map(|(&key, sway)| (key, sway.state.vx.hypot(sway.state.vz))).collect()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Sway {
    fn push(&self, [x, _, z]: V, movers: impl Iterator<Item = V>) -> Option<[f32; 2]> {
        let mut target = None;
        for mover in movers {
            let way = [x - mover[0], z - mover[2]];
            let distance = (way[0] * way[0] + way[1] * way[1]).sqrt();
            if distance < self.spec.radius && distance > 1e-3 {
                let near = 1. - distance / self.spec.radius;
                let force = near * near * 0.6 * self.spec.amount;
                let [a, b] = target.unwrap_or_default();
                target = Some([a + way[0] / distance * force, b + way[1] / distance * force]);
            }
        }
        target
    }

    fn shake(&mut self) {
        if self.kick == self.spec.kick {
            return;
        }
        if self.kick.is_some() || self.kicks > 0 {
            let mut hash = self
                .spec
                .seed
                .wrapping_add(self.kicks.wrapping_mul(0x9E37_79B9));
            hash ^= hash >> 15;
            hash = hash.wrapping_mul(0x2C1B_3C6D);
            hash ^= hash >> 12;
            let angle = (hash & 0xFFFF) as f32 / 65535. * std::f32::consts::TAU;
            self.state.vx += angle.cos() * (4. * self.spec.amount);
            self.state.vz += angle.sin() * (4. * self.spec.amount);
        }
        self.kick = self.spec.kick;
        self.kicks = self.kicks.wrapping_add(1);
    }
}

impl Tables {
    pub(super) fn tilt(&self, i: usize) -> Option<Matrix> {
        if self.sways.is_empty() {
            return None;
        }
        self.sways.0.get(&(*self.keys.get(i)?)?)?.tilt
    }
}

impl Scene {
    pub(crate) fn sways(&mut self) -> &mut Sways {
        &mut self.data.sways
    }

    pub(crate) fn sway(&mut self, time: f32, dt: f32, air: &Air<'_>) -> bool {
        let d = &mut self.data;
        if d.sways.is_empty() {
            return false;
        }
        let mut sways = std::mem::take(&mut d.sways);
        let flat = [air.wind[0], 0., air.wind[2]];
        let strength = length(flat);
        let is_windy = strength > 1e-3;
        let way = if is_windy {
            normalized(flat)
        } else {
            [0.94, 0., 0.34]
        };
        let force = if is_windy {
            (0.4 + strength * 0.3).min(2.)
        } else {
            1.
        } * air.gust;
        let mut is_swaying = false;
        for (key, sway) in &mut sways.0 {
            let find = |key| {
                d.resolve(*d.authored.get(key)?)
                    .filter(|&i| d.placed[i].shown)
            };
            let Some(i) = find(key) else {
                continue;
            };
            let Placed { world, bounds, .. } = d.placed[i];
            let base = xyz(world[3]);
            let movers = sway.movers.iter().filter_map(find);
            let pushed = sway.push(base, movers.map(|i| xyz(d.placed[i].world[3])));
            sway.shake();
            let state = sway.state;
            let is_settled = state.x.hypot(state.z) < 1e-3 && state.vx.hypot(state.vz) < 1e-3;
            if !sway.spec.wind && pushed.is_none() && is_settled {
                if sway.tilt.take().is_some() {
                    sway.state = SwayState::default();
                    d.queue(i);
                }
                continue;
            }
            let is_away = bounds.is_some_and(|b| !b.visible(air.planes, 1.));
            if is_away && (is_settled || sway.spec.wind) {
                continue;
            }
            let mut target = pushed.unwrap_or_default();
            if sway.spec.wind {
                let phase = (base[0] * way[0] + base[2] * way[2]) * 0.8;
                let gust = 0.55
                    + 0.3 * (time * 1.3 - phase).sin()
                    + 0.15 * (time * 2.9 - phase * 1.7 + base[0] * 0.3).sin();
                let lean = gust * 0.07 * force * sway.spec.amount;
                target = [target[0] + way[0] * lean, target[1] + way[2] * lean];
            }
            sway.state = state.step(target, sway.spec.stiffness, sway.spec.damping, dt);
            sway.tilt = Some(SwayState::matrix(sway.state.x, sway.state.z));
            d.queue(i);
            is_swaying = true;
        }
        d.sways = sways;
        is_swaying
    }
}
