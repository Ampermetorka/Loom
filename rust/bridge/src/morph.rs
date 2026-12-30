use crate::find;
use loom_model_poses::{Model, MorphVertex};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LoomModelVertex3D {
    position: [f32; 3],
    u: f32,
    normal: [f32; 3],
    v: f32,
    weights: [f32; 4],
    joints: [u16; 4],
    padding: [u32; 2],
}

impl LoomModelVertex3D {
    #[inline]
    pub(crate) fn new(
        position: [f32; 3],
        normal: [f32; 3],
        [u, v]: [f32; 2],
        weights: [f32; 4],
        joints: [u16; 4],
        card: u32,
        color: u32,
    ) -> Self {
        Self {
            position,
            u,
            normal,
            v,
            weights,
            joints,
            padding: [card, color],
        }
    }
}

impl MorphVertex for LoomModelVertex3D {
    fn position(&mut self) -> &mut [f32; 3] {
        &mut self.position
    }

    fn normal(&mut self) -> &mut [f32; 3] {
        &mut self.normal
    }
}

pub fn apply(
    model: u64,
    mesh: usize,
    weights: &[f32],
    base: &[LoomModelVertex3D],
    out: &mut [LoomModelVertex3D],
) -> bool {
    find::<Model<'static>>(model).is_some_and(|model| {
        model
            .morph(mesh)
            .is_some_and(|morph| morph.apply_into(weights, base, out))
    })
}

#[test]
fn a_morph_keeps_its_targets_and_resets_only_the_vertices_it_moves() {
    use crate::{DONE, REFUSED, free};
    use loom_model_payload::{Limits, Mesh, Target, Words};
    let zeros = [[0; 4]; 65];
    let shifts = [1., 2., 3., 0., 0., 0.].map(f32::to_le_bytes);
    let corners = [0u32, 1, 0].map(u32::to_le_bytes);
    let open = |shifts: &[[u8; 4]], count: usize| {
        let words = Words::from_little_endian_words;
        let target = || Target {
            positions: words(shifts),
            normals: words(&[]),
        };
        let mesh = Mesh {
            colors: &[],
            targets: std::iter::repeat_with(target).take(count).collect(),
            morph_weights: words(&zeros[..count]),
            name: "",
            joint_indices: &[],
            joint_weights: words(&[]),
            cards: words(&[]),
            positions: words(&zeros[..6]),
            normals: words(&[]),
            texcoords: words(&[]),
            material: -1,
            indices: words(&corners),
        };
        let file = loom_model_payload::Model::rigged(vec![], vec![], vec![mesh], vec![], vec![]);
        let opened = crate::pose::model::open(&file.encoded(), Limits::STANDARD);
        assert!(free(opened.parts.id));
        opened.model
    };
    assert_eq!(open(&shifts[..5], 1).state, REFUSED);
    assert_eq!(open(&shifts, 65).state, REFUSED);
    let morph = open(&shifts, 64);
    assert_eq!(morph.state, DONE);
    let mut base = [LoomModelVertex3D::default(); 2];
    base[0].joints = [4, 3, 2, 1];
    let mut out = [LoomModelVertex3D::default(); 2];
    out[1].v = 0.25;
    let mut weights = [0.; 64];
    weights[63] = 2.;
    assert!(!apply(morph.id, 0, &weights, &base, &mut out[..1]));
    assert!(!apply(morph.id, 1, &weights, &base, &mut out));
    for _ in 0..2 {
        assert!(apply(morph.id, 0, &weights, &base, &mut out));
        assert_eq!(out[0].position, [2., 4., 6.]);
        assert_eq!(out[0].joints, base[0].joints);
        assert_eq!(out[1].v, 0.25);
    }
    assert!(free(morph.id));
}
