use super::{LoomPoseSample, joint, mode};
use crate::gltf::{self, Part};
use crate::morph::LoomModelVertex3D;
use crate::{LoomBridgeAnswer, REFUSED_ANSWER, keep, with};
use loom_model_payload::{Block, Error, Limits, Model as Payload, Table, Words, decode};
use loom_model_poses::{Bounds, Model, Morph, Sample, named_clips};
use loom_render::scene_pictures::{Submesh, Trust};
use loom_terrain_particles::rig_math::IDENTITY_MATRIX;
use std::cell::RefCell;
use std::cmp::Ordering;

#[repr(C)]
pub struct LoomModelAsset {
    pub model: LoomBridgeAnswer,
    pub parts: LoomBridgeAnswer,
}

#[derive(Default)]
struct Parts {
    table: Table,
    blocks: Vec<Part>,
}

impl Parts {
    fn list(&mut self, count: usize, part: Part) {
        self.table.count(count);
        if count > 0 {
            self.blocks.push(part);
        }
    }

    fn words(&mut self, words: Vec<u32>) {
        self.list(words.len(), Part::Block(Block::U32(words)));
    }

    fn bounds(&mut self, bounds: Bounds) {
        self.table.floats([bounds.lo, bounds.hi].as_flattened());
    }

    fn mesh(&mut self, mesh: Submesh<'_>, weights: usize) {
        self.table.name(mesh.name);
        self.table.index(mesh.material);
        self.table.word(u32::from(!mesh.cards.is_empty()));
        self.table.word(u32::from(!mesh.joints.is_empty()));
        self.table.count(weights);
        self.bounds(mesh.bounds);
        let vertices: Vec<_> = (0..mesh.positions.len())
            .map(|i| vertex(&mesh, i))
            .collect();
        let offsets = mesh.triangle_offsets().collect();
        let empty = Bounds {
            lo: [f32::MAX; 3],
            hi: [-f32::MAX; 3],
        };
        let corners = mesh
            .rank_bounds()
            .iter()
            .map(|bounds| bounds.unwrap_or(empty));
        let corners: Vec<_> = corners.flat_map(|bounds| [bounds.lo, bounds.hi]).collect();
        let corners = corners.into_flattened();
        self.list(vertices.len(), Part::Vertices(vertices));
        self.words(mesh.indices);
        self.words(offsets);
        self.list(corners.len(), Part::Block(Block::F32(corners)));
    }
}

fn vertex(mesh: &Submesh<'_>, i: usize) -> LoomModelVertex3D {
    let joints = mesh.joints.as_chunks::<4>().0.get(i).copied();
    let color = mesh.colors.as_chunks::<4>().0.get(i);
    LoomModelVertex3D::new(
        mesh.positions[i],
        mesh.normals[i],
        mesh.uv.get(i).copied().unwrap_or_default(),
        mesh.weights.get(i).copied().unwrap_or([1., 0., 0., 0.]),
        joints.unwrap_or_default().map(u16::from_le_bytes),
        mesh.cards.get(i).copied().unwrap_or_default(),
        color.map_or(0, |&color| !u32::from_le_bytes(color)),
    )
}

fn bytes(payload: &Payload<'_>, meshes: &[Submesh<'_>], model: &Model<'_>) -> usize {
    let joints = payload.clips().iter().flat_map(|clip| &clip.tracks);
    let joints = joints.map(|t| [t.times, t.translations, t.rotations, t.scales].map(Words::len));
    let morphs = payload.morph_clips().iter().flat_map(|clip| &clip.tracks);
    let morphs = morphs.map(|t| t.times.len() + t.weights.len());
    let keys = joints.flatten().chain(morphs).sum::<usize>() * size_of::<f32>();
    let textures: usize = payload
        .textures()
        .iter()
        .map(|texture| texture.rgba.len())
        .sum();
    let meshes = meshes.iter().enumerate().map(|(i, mesh)| {
        mesh.positions.len() * size_of::<LoomModelVertex3D>()
            + mesh.indices.len() * size_of::<u32>()
            + model.morph(i).map_or(0, Morph::bytes)
    });
    keys + textures + meshes.sum::<usize>()
}

fn read(file: &[u8], limits: Limits) -> Result<(Model<'static>, Parts), Error> {
    let payload = decode(file, limits)?;
    let (asset, model) = Model::new(&payload, Trust::App)?.split()?;
    let clips = named_clips(&payload);
    let mut out = Parts::default();
    for count in [
        payload.materials().len(),
        payload.textures().len(),
        asset.meshes.len(),
        payload.joints().len(),
        clips.len(),
        bytes(&payload, &asset.meshes, &model),
    ] {
        out.table.count(count);
    }
    out.bounds(model.bind_bounds());
    out.bounds(model.bounds());
    for material in payload.materials() {
        out.table.material(material);
    }
    for texture in payload.textures() {
        out.table.count(texture.width);
        out.table.count(texture.height);
        out.list(
            texture.rgba.len(),
            Part::Block(Block::U8(texture.rgba.to_vec())),
        );
    }
    for (mesh, weights) in asset
        .meshes
        .into_iter()
        .zip(model.weight_starts().windows(2))
    {
        out.mesh(mesh, weights[1] - weights[0]);
    }
    let mut global = vec![IDENTITY_MATRIX; model.bind().len()];
    model.compose(model.bind(), &mut global);
    for (i, joint) in payload.joints().iter().enumerate() {
        let subtree = model.skeleton().subtree(i);
        out.table.joint(joint);
        out.table.count(subtree.start);
        out.table.count(subtree.len());
        out.table.floats(global[i].as_flattened());
    }
    for ((name, joints, _), clip) in clips.into_iter().zip(model.clips()) {
        let mut events: Vec<_> = joints.map_or(&[][..], |clip| &clip.events).iter().collect();
        events.sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap_or(Ordering::Equal));
        out.table.name(name);
        out.table.float(clip.duration());
        out.table.count(events.len());
        for event in events {
            out.table.float(event.time);
            out.table.name(event.name);
        }
    }
    Ok((model, out))
}

pub fn open(file: &[u8], limits: Limits) -> LoomModelAsset {
    match read(file, limits) {
        Ok((model, parts)) => LoomModelAsset {
            model: keep(|_| 0, || Some(model)),
            parts: gltf::kept_blocks(parts.table.0, parts.blocks.into_iter()),
        },
        Err(error) => LoomModelAsset {
            model: REFUSED_ANSWER,
            parts: gltf::refused(error),
        },
    }
}

thread_local! {
    static SCRATCH: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
}

pub fn weights(
    id: u64,
    samples: &[LoomPoseSample],
    snapshot: &[f32],
    output: &mut [f32],
    activity: &mut [u8],
) -> bool {
    if samples.len() > 7 {
        return false;
    }
    with(id, |model: &Model<'static>| {
        let starts = model.weight_starts();
        if activity.len() != starts.len() {
            return None;
        }
        let (clip, time, layers) = match samples.split_first() {
            Some((base, _)) if base.mode != 0 => return None,
            Some((base, layers)) => (usize::try_from(base.clip).ok(), base.time, layers),
            None => (None, 0., &[][..]),
        };
        model.clip_weights(clip, time, output)?;
        SCRATCH.with_borrow_mut(|scratch| {
            for layer in layers {
                let root = joint(layer.root)?;
                if root.is_some_and(|root| root >= model.bind().len()) {
                    return None;
                }
                let sample = Sample {
                    clip: joint(layer.clip)?,
                    joint: root,
                    time: layer.time,
                    weight: layer.weight,
                    mode: mode(layer.mode)?,
                };
                model.layer_weights(&sample, snapshot, output, scratch)?;
            }
            Some(())
        })?;
        for (i, range) in starts.windows(2).enumerate() {
            let shape = model.morph(i);
            let moves = shape.is_some_and(|shape| shape.moves(&output[range[0]..range[1]]));
            activity[i + 1] = u8::from(moves);
            activity[0] |= u8::from(moves);
        }
        Some(())
    })
    .flatten()
    .is_some()
}

#[test]
fn a_file_opens_as_a_model_and_a_table_of_what_is_drawn() {
    use loom_model_payload::{Clip, Event, Joint, Mesh, Texture};
    let bytes = |values: &[f32]| values.iter().map(|v| v.to_le_bytes()).collect::<Vec<_>>();
    let words = Words::from_little_endian_words;
    let positions = bytes(&[0., 0., 0., 1., 0., 0., 0., 2., 0.]);
    let normals = bytes(&[0., 0., 1.].repeat(3));
    let texcoords = bytes(&[0.5, 0.25, 0., 0., 1., 1.]);
    let weights = bytes(&[1., 0., 0., 0.].repeat(3));
    let place = [
        &[0., 0., 0., 0., 0., 0., 1., 1., 1., 1.],
        IDENTITY_MATRIX.as_flattened(),
    ]
    .concat();
    let transform = bytes(&place);
    let mesh = Mesh {
        colors: &[1, 2, 3, 4, 0, 0, 0, 0, 5, 6, 7, 8],
        targets: Vec::new(),
        morph_weights: words(&[]),
        name: "m",
        joint_indices: &[[0; 2]; 12],
        joint_weights: words(&weights),
        cards: words(&[]),
        positions: words(&positions),
        normals: words(&normals),
        texcoords: words(&texcoords),
        material: -1,
        indices: words(&[[2, 0, 0, 0], [0; 4], [1, 0, 0, 0]]),
    };
    let event = |time, name| Event { time, name };
    let file = Payload::rigged(
        Vec::new(),
        vec![Texture {
            width: 1,
            height: 1,
            rgba: &[9, 8, 7, 6],
        }],
        vec![mesh],
        vec![Joint {
            name: "r",
            parent: -1,
            transform: words(&transform),
        }],
        vec![Clip {
            name: "c",
            duration: 2.,
            tracks: Vec::new(),
            events: vec![event(1.5, "z"), event(0.5, "b"), event(0.5, "a")],
        }],
    );
    let LoomModelAsset { model, parts } = open(&file.encoded(), Limits::STANDARD);
    let floats = |values: &[f32]| values.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
    let mut table = vec![0; parts.length];
    assert!(gltf::indices(parts.id, 0, Some(&mut table)));
    let expected = [
        vec![0, 1, 1, 1, 1, 4 + 3 * 64 + 3 * 4],
        floats(&[0., 0., 0., 1., 2., 0.]),
        floats(&[-2., -2., -2., 2., 2., 2.]),
        vec![1, 1, 4],
        vec![1, u32::from(b'm'), u32::MAX, 0, 1, 0],
        floats(&[0., 0., 0., 1., 2., 0.]),
        vec![3, 3, 2, 6],
        vec![1, u32::from(b'r'), u32::MAX],
        floats(&place),
        vec![0, 1],
        floats(IDENTITY_MATRIX.as_flattened()),
        vec![1, u32::from(b'c'), 2f32.to_bits(), 3],
        vec![0.5f32.to_bits(), 1, u32::from(b'b')],
        vec![0.5f32.to_bits(), 1, u32::from(b'a')],
        vec![1.5f32.to_bits(), 1, u32::from(b'z')],
    ];
    assert_eq!(table, expected.concat());

    let mut pixels = [0; 4];
    assert!(gltf::colors(parts.id, 1, Some(&mut pixels)));
    assert_eq!(pixels, [9, 8, 7, 6]);
    let mut vertices = [LoomModelVertex3D::default(); 3];
    assert!(!gltf::vertices(parts.id, 2, Some(&mut vertices[..2])));
    assert!(!gltf::vertices(parts.id, 3, Some(&mut vertices)));
    assert!(gltf::vertices(parts.id, 2, Some(&mut vertices)));
    let vertex = |position, uv, color| {
        LoomModelVertex3D::new(
            position,
            [0., 0., 1.],
            uv,
            [1., 0., 0., 0.],
            [0; 4],
            0,
            color,
        )
    };
    assert_eq!(
        vertices,
        [
            vertex([0., 0., 0.], [0.5, 0.25], !0x0403_0201),
            vertex([1., 0., 0.], [0., 0.], !0),
            vertex([0., 2., 0.], [1., 1.], !0x0807_0605),
        ]
    );
    let mut triangle = [0; 3];
    assert!(gltf::indices(parts.id, 3, Some(&mut triangle)));
    assert_eq!(triangle, [2, 0, 1]);
    let mut ends = [0; 2];
    assert!(gltf::indices(parts.id, 4, Some(&mut ends)));
    assert_eq!(ends, [0, 1]);
    let mut corners = [0.; 6];
    assert!(gltf::floats(parts.id, 5, Some(&mut corners)));
    assert_eq!(corners, [0., 0., 0., 1., 2., 0.]);
    assert!(crate::free(parts.id) && crate::free(model.id));
}
