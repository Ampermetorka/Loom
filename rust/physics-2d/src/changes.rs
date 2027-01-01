use crate::types::{BodySim, BodyState};
use crate::world::World;

const BITS: usize = u64::BITS as usize;

#[derive(Debug, Default)]
pub struct Changes(Vec<u64>);

impl Changes {
    #[inline]
    pub fn mark(&mut self, body: i32) {
        let body = body as usize;
        if let Some(marks) = self.0.get_mut(body / BITS) {
            *marks |= 1 << (body % BITS);
        }
    }

    pub fn make_room(&mut self, bodies: usize) {
        self.0.resize(bodies.div_ceil(BITS), 0);
    }

    pub fn bytes(&self) -> usize {
        self.0.capacity() * size_of::<u64>()
    }

    fn take(&mut self, mut visit: impl FnMut(usize)) {
        for (i, marks) in self.0.iter_mut().enumerate() {
            while *marks != 0 {
                visit(i * BITS + marks.trailing_zeros() as usize);
                *marks &= *marks - 1;
            }
        }
    }
}

impl World {
    pub fn take_changes(&mut self, mut visit: impl FnMut(usize, &BodySim, &BodyState)) {
        let (sims, states) = (&self.sims, &self.states);
        self.changes.take(|body| {
            if let (Some(sim), Some(state)) = (sims.get(body), states.get(body)) {
                visit(body, sim, &state.load());
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use crate::admission::WorldDef;
    use crate::geometry::Geometry;
    use crate::joints::{JointDef, JointType};
    use crate::math::V2;
    use crate::types::{BodyDef, BodySim, BodyState, BodyType, ShapeDef};
    use crate::world::World;

    type Row = ([V2; 6], [u32; 4]);

    fn row(sim: &BodySim, state: &BodyState) -> Row {
        let numbers = [state.w, sim.mass, sim.inertia].map(f32::to_bits);
        ([sim.c, sim.q, sim.c0, sim.q0, sim.local_center, state.v], [numbers[0], numbers[1], numbers[2], state.flags])
    }

    struct Dice(u64);

    impl Dice {
        fn pick(&mut self, count: i32) -> i32 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            ((self.0 >> 33) % count as u64) as i32
        }

        fn number(&mut self, reach: f32) -> f32 {
            (self.pick(2001) - 1000) as f32 * reach / 1000.0
        }

        fn point(&mut self, reach: f32) -> V2 {
            V2::new(self.number(reach), self.number(reach))
        }
    }

    fn add(world: &mut World, dice: &mut Dice, kind: BodyType, position: V2) {
        let body = world.create_body(&BodyDef { sleep_enabled: dice.pick(5) != 0, ..BodyDef::new(kind, position) });
        let shape = ShapeDef { sensor: dice.pick(12) == 0, ..ShapeDef::default() };
        world.add_shape(body, &Geometry::rectangle(0.8, 0.8), &shape);
    }

    fn change(world: &mut World, dice: &mut Dice) {
        let (body, other) = (dice.pick(150) - 1, dice.pick(150));
        let (joint, v, turn) = (dice.pick(20), dice.point(4.0), dice.number(5.0));
        match dice.pick(25) {
            0 => world.set_linear_velocity(body, v),
            1 => world.set_angular_velocity(body, turn),
            2 => world.apply_linear_impulse(body, v, (turn > 0.0).then_some(v)),
            3 => world.apply_angular_impulse(body, turn),
            4 => world.apply_force(body, v, Some(v)),
            5 => world.apply_torque(body, turn),
            6 => world.set_transform(body, v, turn),
            7 => world.wake(body),
            8..=11 => world.sleep(body),
            12 => world.destroy_body(body),
            13 | 14 => {
                let kind = [BodyType::Dynamic, BodyType::Kinematic, BodyType::Static][dice.pick(3) as usize];
                add(world, dice, kind, v + V2::new(0.0, 6.0));
            }
            15 | 16 => {
                let kinds = [JointType::Revolute, JointType::Weld, JointType::Mouse, JointType::Motor];
                let kind = kinds[dice.pick(4) as usize];
                world.create_joint(&JointDef { target: v, max_force: 100.0, ..JointDef::new(kind, body, other) });
            }
            17 => world.destroy_joint(joint),
            18 => world.set_joint_target(joint, v),
            19 => world.set_joint_anchor_a(joint, v),
            20 => world.set_motor_speed(joint, turn),
            21 => world.update_pairs(),
            22 => world.sleep_islands(),
            23 => {
                let kind = if turn > 0.0 {
                    BodyType::Dynamic
                } else {
                    BodyType::Kinematic
                };
                let (def, shape) = (
                    BodyDef::new(kind, V2::ZERO),
                    ShapeDef {
                        sensor: joint == 0,
                        ..ShapeDef::default()
                    },
                );
                world.change_body(
                    body,
                    &def,
                    &Geometry::rectangle(0.5 + v.x.abs() / 4.0, 0.8),
                    &shape,
                );
            }
            _ => {
                world.add_shape(body, &Geometry::rectangle(0.3, 0.5), &ShapeDef::default());
            }
        }
    }

    #[test]
    fn whoever_takes_only_the_changes_knows_every_body() {
        for seed in (1..=24).chain([213]) {
            let mut dice = Dice(seed);
            let mut world = World::new(WorldDef { enable_sleep: seed % 3 != 0, ..WorldDef::default() });
            add(&mut world, &mut dice, BodyType::Static, V2::new(0.0, -1.0));
            for i in 0..100 {
                let kind = if i % 9 == 0 { BodyType::Kinematic } else { BodyType::Dynamic };
                add(&mut world, &mut dice, kind, V2::new((i % 14 - 7) as f32, (i / 14) as f32));
            }
            let mut known = Vec::new();
            for step in 0..200 {
                for _ in 0..dice.pick(6) {
                    change(&mut world, &mut dice);
                }
                if dice.pick(4) != 0 {
                    world.step(1.0 / 60.0, 4);
                }
                known.resize_with(world.body_slots(), Row::default);
                world.take_changes(|body, sim, state| known[body] = row(sim, state));
                for (body, (sim, state)) in world.sims.iter().zip(&world.states).enumerate() {
                    assert_eq!(known[body], row(sim, &state.load()), "seed {seed}, step {step}, body {body}");
                }
            }
        }
    }

    #[test]
    fn bodies_at_rest_are_not_taken_again() {
        let mut world = World::new(WorldDef::default());
        world.create_body(&BodyDef::new(BodyType::Static, V2::ZERO));
        for i in 0..80 {
            world.create_body(&BodyDef { awake: i == 70, ..BodyDef::new(BodyType::Dynamic, V2::new(i as f32, 0.0)) });
        }
        let mut taken = Vec::new();
        world.take_changes(|body, _, _| taken.push(body));
        assert!(taken.iter().copied().eq(0..81));
        taken.clear();
        world.step(1.0 / 60.0, 4);
        world.take_changes(|body, _, _| taken.push(body));
        assert_eq!(taken, [71]);
    }
}
