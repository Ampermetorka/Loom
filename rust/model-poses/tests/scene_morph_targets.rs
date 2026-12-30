#![forbid(unsafe_code)]
use loom_model_payload::{Limits, decode};
use loom_model_poses::{Model, Poses};
use loom_scene_3d::{Id, ModelPoses, Trust};

fn face(skinned: bool) -> Vec<u8> {
    let words = |v: &[u32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>();
    let floats = |v: &[f32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>();
    let flags = 1 | 64 | if skinned { 4 } else { 0 };
    let mut bytes = words(&[
        0x334d4754,
        3,
        0,
        0,
        1,
        skinned as u32,
        0,
        0,
        3,
        1,
        flags,
        u32::MAX,
    ]);
    bytes.extend(floats(&[-1., -1., 0., 1., -1., 0., 0., 1., 0.]));
    bytes.extend(floats(&[0., 0., 1.].repeat(3)));
    if skinned {
        bytes.extend([0; 24]);
        bytes.extend(floats(&[1., 0., 0., 0.].repeat(3)));
    }
    bytes.extend(words(&[1, 0, 1]));
    bytes.extend(floats(&[0., 0., 0., 0., 0., 0., 0., 0., 1.]));
    bytes.extend(words(&[0, 1, 2]));
    if skinned {
        bytes.extend(words(&[4]));
        bytes.extend(b"root");
        bytes.extend(words(&[u32::MAX]));
        bytes.extend(floats(&[0., 0., 0., 0., 0., 0., 1., 1., 1., 1.]));
        bytes.extend(floats(&std::array::from_fn::<_, 16, _>(|i| {
            if i % 5 == 0 { 1. } else { 0. }
        })));
    }
    bytes.extend(words(&[1, 7]));
    bytes.extend(b"breathe");
    bytes.extend(floats(&[1.]));
    bytes.extend(words(&[1, 0, 2]));
    bytes.extend(floats(&[0., 1., 0., 1.]));
    bytes
}

#[test]
fn swapping_paused_clip_times_moves_only_the_selected_vertex_of_each_face() {
    for skinned in [false, true] {
        let bytes = face(skinned);
        let payload = decode(&bytes, Limits::STANDARD).unwrap();
        let model = Model::new(&payload, Trust::App).unwrap();
        let clip = model.clip("breathe").unwrap();
        let morph = model.morph(0).unwrap();
        let mesh = &model.asset().meshes[0];
        let nodes = [0, 1].map(|index| {
            (
                Id {
                    index,
                    generation: 1,
                },
                0,
            )
        });
        let mut poses = Poses::default();
        for (id, asset) in nodes {
            poses
                .bind(id, asset, &model)
                .play(&model, clip, false, 0., Some(0.), Some(0.));
        }
        let mut vertices = Vec::new();
        for times in [[0., 0.], [1., 0.4], [0.4, 1.], [0., 0.]] {
            for ((id, _), time) in nodes.into_iter().zip(times) {
                poses.player(id).unwrap().set_time(&model, time);
            }
            poses.evaluate(1. / 60., &nodes, &mut Vec::new());
            for ((id, _), time) in nodes.into_iter().zip(times) {
                assert_eq!(poses.skin(id).unwrap().len(), usize::from(skinned));
                let weights = poses.player(id).unwrap().weights(&model, 0);
                assert_eq!(weights, [time]);
                assert_eq!(morph.apply(weights, mesh, &mut vertices), time > 0.);
                if time > 0. {
                    assert_eq!(vertices[0].position, mesh.positions[0]);
                    assert_eq!(vertices[1].position, mesh.positions[1]);
                    assert_eq!(vertices[2].position, [0., 1., time]);
                }
            }
        }
        assert_eq!(mesh.positions[2], [0., 1., 0.]);
    }
}
