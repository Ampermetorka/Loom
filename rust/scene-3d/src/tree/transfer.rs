use super::*;
use loom_physics::{
    math::{Quat, V3},
    world_types::{BodyDef, BodyType, ShapeDef},
};

fn graph() -> Driver {
    let mut driver = Driver::new(Trust::App);
    let scene = &mut driver.scene;
    for i in 0..8 {
        let node = Node {
            pose: Pose {
                position: [i as f32, (i % 3) as f32, -(i as f32) * 0.25],
                rotation: [(i * 7) as f32, (i * 11) as f32, i as f32],
                scale: [1., (i % 3 + 1) as f32, 0.5],
            },
            visible: true,
            size: [0.5, 1., 2.],
            shape: (i >= 2).then_some(Bounds {
                lo: [-0.5; 3],
                hi: [0.5; 3],
            }),
        };
        let authored = AuthoredNode {
            key: i,
            parent: (i >= 2).then_some(i % 2),
            node,
            motion: None,
            animation: (0., None),
            surface: None,
            model: None,
            emitter: false,
            panel: None,
            navigation_order: None,
            light: None,
        };
        let frame = scene.frame(0., 0., &[Command::Sync(&authored)], &mut NoPhysics);
        assert_eq!(frame.rejected, 0);
        assert_eq!(frame.added[0].index as u64, i);
    }
    driver
}

fn bits(driver: &mut Driver, fresh: bool) -> Vec<u32> {
    let scene = &mut driver.scene;
    if fresh {
        for i in 0..scene.data.nodes.len() {
            scene.data.queue(i);
        }
    }
    let drawn = driver.frame(0., [400., 300.], &[], &mut NoPhysics, &mut Rest);
    let frame = drawn.snapshot;
    assert!(frame.data.models.is_empty());
    let mut words = vec![];
    for (node, out) in frame.data.nodes.iter().zip(&frame.data.placed) {
        for m in [node.pose.matrix(), out.world, out.instance] {
            words.extend(m.into_iter().flatten().map(f32::to_bits));
        }
        let bounds = out.bounds.unwrap_or(Bounds {
            lo: [0.; 3],
            hi: [0.; 3],
        });
        words.extend(bounds.lo.map(f32::to_bits));
        words.extend(bounds.hi.map(f32::to_bits));
        words.extend([u32::from(out.shown), u32::from(out.bounds.is_some())]);
    }
    words.extend([
        u32::from(frame.moving),
        u32::from(frame.tweening),
        u32::from(drawn.lively),
    ]);
    words
}

#[test]
fn cross_attachment_and_broken_physics_match_a_fresh_rest_pose() {
    let (mut cached, mut fresh) = (graph(), graph());
    let mut compare = |label: &str, change: fn(&mut Tables)| {
        change(&mut cached.scene.data);
        change(&mut fresh.scene.data);
        assert_eq!(bits(&mut cached, false), bits(&mut fresh, true), "{label}");
    };
    for _ in 0..2 {
        compare("warm rest", |_| {});
    }
    compare("broken driven parent", |d| {
        let id = d.id(1);
        let pose = Pose {
            position: [5., 4., 3.],
            ..Pose::default()
        };
        let spec = rigid::Spec {
            character: None,
            drag: false,
            breaks: 1.,
            suspension: None,
            mass: None,
            inertia: None,
            body: BodyDef::new(
                BodyType::Dynamic,
                V3::from_array(pose.position),
                Quat::IDENTITY,
            ),
            shape: ShapeDef::default(),
            form: rigid::Form::Box,
            explicit_form: None,
            scale: pose.scale,
            size: d.nodes[1].size,
        };
        d.bodies.specs.insert(1, spec);
        d.driven.insert(id, pose.matrix());
        d.broken.insert(id, spec);
        d.queue(1);
    });
    compare("no longer driven", |d| {
        assert!(d.broken.contains_key(&d.id(1)));
        d.bodies.specs.remove(&1);
    });
    compare("cross-node attachment", |d| {
        assert!(d.driven.is_empty() && d.broken.is_empty());
        d.attachments.specs.insert(
            5,
            attachment::Attachment {
                to: Some("n2".into()),
                target: Some(2),
                joint: None,
            },
        );
    });
    compare("attachment target moves", |d| {
        assert_eq!(d.attachments.bases[&d.id(5)], d.placed[2].world);
        d.nodes[2].pose.position = add(d.nodes[2].pose.position, [3., -1., 4.]);
        d.queue(2);
    });
    compare("attachment removed", |d| {
        assert_eq!(d.attachments.bases[&d.id(5)], d.placed[2].world);
        d.attachments.specs.remove(&5);
    });
    compare("rest after complex bypass", |d| {
        assert!(d.attachments.bases.is_empty())
    });
}
