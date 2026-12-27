#![forbid(unsafe_code)]

use loom_bridge::physics_kernels;
use loom_physics::Kernels;
use loom_physics::math::{Quat, V3};
use loom_physics::scenes::{Random, Scenes};
use loom_physics::shapes::Geometry;
use loom_physics::world::World;
use loom_physics::world_types::{BodyDef, BodyType, JointDef, JointType, ShapeDef};

fn scene(seed: u64, workers: usize, kernels: Kernels) -> (World, Vec<i32>) {
    let mut world = World::default();
    let mut def = world.def;
    def.workers = workers;
    def.parallel_solve_bundles = 1;
    world.set_def(def);
    world.solver_ws.kernels = kernels;
    world.watchdog.enabled = false;
    if seed.is_multiple_of(2) {
        Scenes::ground(&mut world, 30.0);
    } else {
        Scenes::heightfield_ground(&mut world, 16, 40.0);
    }
    let mut bodies = Scenes::mixed(&mut world, 60, seed + 1, 3.0);
    let mut random = Random::new(seed + 1);
    let scale = [1.0, 30.0, 1e6, 1e-20][seed as usize / 2 % 4];
    for i in 0..60 {
        let mut place = |reach: f32| {
            V3::new(
                random.range(-reach, reach),
                random.range(-reach, reach),
                random.range(-reach, reach),
            )
        };
        let position = place(3.0) + V3::new(0.0, 5.0, 0.0);
        let mut def = BodyDef::new(BodyType::Dynamic, position, Quat::IDENTITY);
        def.linear_velocity = place(10.0) * scale;
        def.angular_velocity = place(20.0) * scale;
        let body = world.create_body(def);
        let size = [0.05, 0.3, 0.8][i % 3];
        let shape = ShapeDef::new(
            random.range(0.1, 90.0),
            random.next(),
            random.next(),
            false,
            true,
        );
        let geometry = match i % 4 {
            0 => Geometry::Sphere { radius: size },
            1 => Geometry::Capsule {
                half_height: size,
                radius: size,
            },
            _ => Geometry::Box {
                half_extents: V3::new(size, 0.4, 0.3),
            },
        };
        world.add_shape(body, &geometry, shape);
        if i % 5 == 0 {
            let mut joint = JointDef::new(JointType::from_u8(i as u8 / 5 % 6), bodies[i], body);
            joint.world_anchor = Some(position);
            world.create_joint(joint);
        }
        bodies.push(body);
    }
    (world, bodies)
}

fn state(world: &World, body: i32) -> [u32; 13] {
    let (place, turn) = (world.position(body), world.rotation(body).to_f4().0);
    let (speed, spin) = (world.linear_velocity(body), world.angular_velocity(body));
    let [a, b, c, d] = turn;
    [
        place.x, place.y, place.z, a, b, c, d, speed.x, speed.y, speed.z, spin.x, spin.y, spin.z,
    ]
    .map(f32::to_bits)
}

#[test]
fn every_choice_of_kernels_and_workers_moves_the_bodies_to_the_same_bits() {
    let mut touching = 0;
    for seed in 0..24 {
        let (mut expected, bodies) = scene(seed, 1, Kernels::default());
        let mut others = [
            scene(seed, 1, physics_kernels()).0,
            scene(seed, 4, Kernels::default()).0,
            scene(seed, 4, physics_kernels()).0,
        ];
        for step in 0..90 {
            expected.step(1.0 / 60.0, 4);
            touching += expected.begin_events.len();
            for (kind, world) in others.iter_mut().enumerate() {
                world.step(1.0 / 60.0, 4);
                for &body in &bodies {
                    assert_eq!(
                        state(world, body),
                        state(&expected, body),
                        "{seed} {step} {kind} {body}"
                    );
                }
            }
        }
    }
    assert!(touching > 5000, "{touching}");
}
