#![forbid(unsafe_code)]

use loom_physics::{
    islands::BodyFlags,
    math::{Quat, V3},
    scenes::{Random, Scenes},
    shapes::Geometry,
    world::World,
    world_types::{BodyDef, BodyType, JointDef, JointType, ShapeDef},
};

fn add_box(world: &mut World, kind: BodyType, at: V3, half_extents: V3) -> i32 {
    let body = world.create_body(BodyDef::new(kind, at, Quat::IDENTITY));
    world.add_shape(
        body,
        &Geometry::Box { half_extents },
        ShapeDef {
            enable_events: true,
            ..ShapeDef::default()
        },
    );
    body
}

#[test]
fn a_contact_can_be_read_alone_after_a_push() {
    let mut world = World::default();
    let floor = add_box(&mut world, BodyType::Static, V3::ZERO, V3::splat(0.5));
    let body = add_box(
        &mut world,
        BodyType::Dynamic,
        V3::new(0., 1.05, 0.),
        V3::splat(0.5),
    );
    for _ in 0..60 {
        if !world.begin_contact_events().is_empty() {
            break;
        }
        world.step(1. / 60., 4);
    }
    let hit = world.begin_contact_events()[0];
    assert_eq!(
        [hit.body_a.min(hit.body_b), hit.body_a.max(hit.body_b)],
        [floor, body]
    );
    let impulse = world.contact_impulse(hit);
    world.apply_force(body, V3::new(1., 0., 0.), None);
    assert_eq!(world.contact_impulse(hit).to_bits(), impulse.to_bits());
}

#[test]
fn the_live_joint_count_tracks_a_chain_of_event_boxes() {
    let mut world = World::default();
    let bodies: Vec<_> = (0..100)
        .map(|i| {
            add_box(
                &mut world,
                BodyType::Dynamic,
                V3::new(i as f32 * 1.5, 3., 0.),
                V3::splat(0.5),
            )
        })
        .collect();
    assert_eq!(world.joint_count, 0);
    for (i, pair) in bodies.windows(2).enumerate() {
        let mut joint = JointDef::new(JointType::Ball, pair[0], pair[1]);
        joint.world_anchor = Some((world.position(pair[0]) + world.position(pair[1])) * 0.5);
        assert!(world.create_joint(joint) >= 0);
        assert_eq!(world.joint_count, i + 1);
    }
    assert!(world.create_joint(JointDef::new(JointType::Ball, bodies[0], bodies[0])) < 0);
    assert_eq!(world.joint_count, 99);
    world.step(1. / 60., 4);
    assert_eq!(world.joint_count, 99);
}

struct Trial {
    random: Random,
    world: World,
    bodies: Vec<i32>,
    joints: Vec<i32>,
}

fn pick(random: &mut Random, n: usize) -> usize {
    (random.range(0., n as f32) as usize).min(n - 1)
}

fn vector(random: &mut Random, limit: f32) -> V3 {
    V3::new(
        random.range(-limit, limit),
        random.range(-limit, limit),
        random.range(-limit, limit),
    )
}

impl Trial {
    fn new(seed: u64) -> Self {
        let mut world = World::default();
        world.watchdog.enabled = false;
        Scenes::ground(&mut world, 30.);
        let mut bodies = Scenes::mixed(&mut world, 40, 7, 12.);
        for i in 0..8 {
            bodies.push(add_box(
                &mut world,
                BodyType::Kinematic,
                V3::new(i as f32 - 4., 1., 0.),
                V3::new(0.6, 0.2, 0.6),
            ));
        }
        Self {
            random: Random::new(seed),
            world,
            bodies,
            joints: vec![],
        }
    }

    fn command(&mut self) -> usize {
        let Self {
            random: r,
            world: w,
            bodies,
            joints,
        } = self;
        let body = bodies[pick(r, bodies.len())];
        let op = pick(r, 16);
        match op {
            0 => w.set_linear_velocity(
                body,
                if pick(r, 3) == 0 {
                    V3::ZERO
                } else {
                    vector(r, 4.)
                },
            ),
            1 => w.set_angular_velocity(body, vector(r, 4.)),
            2 => w.apply_linear_impulse(
                body,
                vector(r, 2.),
                (pick(r, 2) != 0).then(|| vector(r, 0.3)),
            ),
            3 => w.apply_angular_impulse(body, vector(r, 1.)),
            4 => w.apply_force(body, vector(r, 20.), None),
            5 => w.apply_torque(body, vector(r, 5.)),
            6 => w.wake(body),
            7 => w.sleep(body),
            8 if joints.len() < 60 => {
                let kind = if pick(r, 2) == 0 {
                    JointType::Ball
                } else {
                    JointType::Hinge
                };
                let mut joint = JointDef::new(kind, body, bodies[pick(r, bodies.len())]);
                joint.world_anchor = Some(vector(r, 3.));
                let made = w.create_joint(joint);
                if made >= 0 {
                    joints.push(made);
                }
            }
            9 if !joints.is_empty() && pick(r, 3) == 0 => {
                w.destroy_joint(joints.remove(pick(r, joints.len())));
            }
            10 if pick(r, 8) == 0 => {
                w.set_transform(body, vector(r, 3.) + V3::new(0., 5., 0.), Quat::IDENTITY)
            }
            11 if bodies.len() > 20 && pick(r, 10) == 0 => {
                w.destroy_body(bodies.remove(pick(r, bodies.len())));
            }
            12 if pick(r, 6) == 0 => {
                let ball = w.create_body(BodyDef::new(
                    BodyType::Dynamic,
                    vector(r, 3.) + V3::new(0., 5., 0.),
                    Quat::IDENTITY,
                ));
                w.add_shape(ball, &Geometry::Sphere { radius: 0.4 }, ShapeDef::default());
                bodies.push(ball);
            }
            13 => {
                let from = vector(r, 6.);
                w.ray_cast_closest(from, from + V3::new(0., -8., 0.), u32::MAX);
            }
            _ => {}
        }
        op
    }

    fn read(&mut self, fresh: bool) -> (i32, usize, Vec<u32>) {
        let Self {
            random: r,
            world: w,
            bodies,
            joints,
        } = self;
        let body = bodies[pick(r, bodies.len())];
        let kind = pick(r, 10);
        let joint = (!joints.is_empty()).then(|| joints[pick(r, joints.len())]);
        if fresh {
            w.profiling = false;
        }
        let sim = &w.sims[body as usize];
        let state = &w.states[body as usize];
        let xyz = |v: V3| vec![v.x, v.y, v.z];
        let result = match kind {
            0 => {
                let (p, q) = if fresh {
                    (sim.origin(), sim.q)
                } else {
                    (w.position(body), w.rotation(body))
                };
                vec![p.x, p.y, p.z, q.w]
            }
            1 => xyz(if fresh {
                state.v()
            } else {
                w.linear_velocity(body)
            }),
            2 => xyz(if fresh {
                state.w()
            } else {
                w.angular_velocity(body)
            }),
            3 => {
                let awake = if fresh {
                    state.flags() & BodyFlags::AWAKE != 0
                } else {
                    w.is_awake(body)
                };
                vec![u8::from(awake) as f32]
            }
            4 => {
                let asleep = if fresh {
                    w.awake_body_count == 0 && w.move_buffer.is_empty()
                } else {
                    w.is_sleeping()
                };
                vec![w.awake_body_count as f32, u8::from(asleep) as f32]
            }
            5 => vec![
                w.joint_count as f32,
                w.body_count as f32,
                if fresh {
                    w.contacts.len()
                } else {
                    w.contact_count()
                } as f32,
            ],
            6 => {
                if fresh {
                    vec![sim.mass, sim.c.y]
                } else {
                    vec![w.mass(body), w.center(body).y]
                }
            }
            7 => joint
                .map(|j| vec![w.joint_impulse(j), w.hinge_angle(j)])
                .unwrap_or_default(),
            8 => {
                let hits = if fresh {
                    &w.begin_events[..]
                } else {
                    w.begin_contact_events()
                };
                hits.iter()
                    .flat_map(|hit| [hit.body_a as f32, hit.body_b as f32, hit.speed])
                    .collect()
            }
            _ => {
                let mut all = vec![];
                w.visit_touching(body, |other, point, _, impulse| {
                    all.extend([other as f32, point.x, impulse])
                });
                all
            }
        };
        (body, kind, result.into_iter().map(f32::to_bits).collect())
    }
}

#[test]
fn reads_after_commands_match_fresh_world_state_bit_for_bit() {
    for seed in 1..=8 {
        let (mut direct, mut fresh) = (Trial::new(seed), Trial::new(seed));
        for step in 0..30 {
            for _ in 0..60 {
                let op = fresh.command();
                assert_eq!(direct.command(), op);
                let reads = pick(&mut direct.random, 5);
                assert_eq!(reads, pick(&mut fresh.random, 5));
                for _ in 0..reads {
                    assert_eq!(
                        direct.read(false),
                        fresh.read(true),
                        "seed {seed}, step {step}, command {op}"
                    );
                }
            }
            fresh.world.step(1. / 60., 4);
            direct.world.step(1. / 60., 4);
        }
    }
}
