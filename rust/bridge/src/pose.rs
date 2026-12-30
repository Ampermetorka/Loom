pub(crate) mod model;
pub(crate) mod playback;
pub(crate) mod project;
use crate::terrain_particles::rig::{LoomRigPose, LoomRigVector};
use crate::{find, with};
use loom_model_poses::{Bounds, Mode, Model, Scratch};
use loom_terrain_particles::rig::LocalPose;
use loom_terrain_particles::rig_math::Mat4;
use loom_terrain_particles::skeleton::Skeleton;
use std::cell::RefCell;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomPoseBounds {
    lo: LoomRigVector,
    hi: LoomRigVector,
}

impl From<Bounds> for LoomPoseBounds {
    fn from(Bounds { lo, hi }: Bounds) -> Self {
        Self {
            lo: lo.into(),
            hi: hi.into(),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomPoseSample {
    clip: i32,
    root: i32,
    time: f32,
    weight: f32,
    mode: u32,
}

fn joint(index: i32) -> Option<Option<usize>> {
    match index {
        -1 => Some(None),
        _ => usize::try_from(index).ok().map(Some),
    }
}

fn mode(code: u32) -> Option<Mode> {
    Some(match code {
        1 => Mode::From,
        2 => Mode::Mix,
        3 => Mode::Replace,
        4 => Mode::Add,
        _ => return None,
    })
}

pub(crate) fn with_skeleton<T>(
    id: u64,
    work: impl FnOnce(&Skeleton, &[LocalPose]) -> Option<T>,
) -> Option<T> {
    let model = find::<Model<'static>>(id)?;
    work(model.skeleton(), model.bind())
}

pub fn compose(id: u64, local: &[LoomRigPose], globals: &mut [Mat4]) -> bool {
    let Some(model) = find::<Model<'static>>(id).filter(|model| model.bind().len() == local.len())
    else {
        return false;
    };
    SCRATCH.with_borrow_mut(|Frame { local: poses, .. }| {
        poses.clear();
        poses.extend(local.iter().copied().map(LocalPose::from));
        model.compose(poses, globals);
        true
    })
}

pub fn skin(id: u64, globals: &[Mat4], skins: &mut [Mat4]) -> bool {
    with(id, |model: &Model<'static>| {
        let fits = model.bind().len() == globals.len();
        if fits {
            model.skin(globals, skins);
        }
        fits
    })
    .unwrap_or(false)
}

pub fn bounds(id: u64, skins: &[Mat4], hidden: &[u8]) -> Option<LoomPoseBounds> {
    let hides = |submesh| hidden.get(submesh).is_some_and(|&hidden| hidden != 0);
    let bounds = find::<Model<'static>>(id)?.posed_bounds(skins, hides)?;
    Some(bounds.into())
}

#[derive(Default)]
struct Frame {
    replaced: Vec<u8>,
    local: Vec<LocalPose>,
    scratch: Scratch,
    additive: Option<(u64, i32, u32, u32)>,
}

thread_local! {
    static SCRATCH: RefCell<Frame> = RefCell::default();
}

pub fn evaluate(
    id: u64,
    samples: &[LoomPoseSample],
    snapshot: &[LoomRigPose],
    out: &mut [LoomRigPose],
    matrices: Option<(&mut [Mat4], &mut [Mat4])>,
) -> bool {
    let (Some(model), Some((base, layers))) = (find::<Model<'static>>(id), samples.split_first())
    else {
        return false;
    };
    let bind = model.bind();
    if base.mode != 0 || samples.len() > 7 || out.len() != bind.len() {
        return false;
    }
    SCRATCH.with_borrow_mut(|frame| {
        let Frame {
            scratch,
            additive,
            replaced,
            ..
        } = frame;
        let clip = model.clips().get(base.clip as usize);
        if base.clip != -1 && clip.is_none() {
            return false;
        }
        let mask = |layer: &LoomPoseSample| {
            let root = usize::try_from(layer.root).ok()?;
            (root < bind.len()).then(|| model.skeleton().subtree(root))
        };
        replaced.clear();
        for (i, layer) in layers.iter().enumerate() {
            if layer.mode == 3 && layer.weight >= 1.0 {
                let Some(clip) = model.clips().get(layer.clip as usize) else {
                    return false;
                };
                let range = mask(layer);
                replaced.resize(out.len(), 0);
                for j in clip.joints() {
                    if range
                        .as_ref()
                        .is_none_or(|r| r.contains(&model.skeleton().subtree(j).start))
                    {
                        replaced[j] = (i + 1) as u8;
                    }
                }
            }
        }
        if replaced.is_empty() {
            scratch.sample(bind, clip, base.time);
        } else {
            scratch.sample_masked(bind, clip, base.time, |j| replaced[j] == 0);
        }
        for (i, layer) in layers.iter().enumerate() {
            if layer.mode == 1 && layer.clip == -1 {
                if snapshot.len() != out.len() {
                    return false;
                }
                scratch.fade(snapshot.iter().copied().map(Into::into), layer.weight);
                continue;
            }
            let Some(clip) = model.clips().get(layer.clip as usize) else {
                return false;
            };
            let Some(mode) = mode(layer.mode) else {
                return false;
            };
            let range = mask(layer);
            if layer.root != -1 && range.is_none() {
                return false;
            }
            let includes = |j: usize| {
                (replaced.is_empty() || replaced[j] <= (i + 1) as u8)
                    && range
                        .as_ref()
                        .is_none_or(|r| r.contains(&model.skeleton().subtree(j).start))
            };
            if mode == Mode::From && range.is_none() && !replaced.is_empty() {
                scratch.fade_clip(bind, clip, layer.time, layer.weight, includes);
            } else if mode == Mode::Add {
                let key = (id, layer.clip, layer.time.to_bits(), layer.weight.to_bits());
                if *additive != Some(key) {
                    scratch.prepare_additive(bind, clip, layer.time, layer.weight);
                    *additive = Some(key);
                }
                scratch.add(clip, includes);
            } else {
                scratch.mix(bind, clip, layer.time, layer.weight, mode, includes);
            }
        }
        for (pose, &local) in out.iter_mut().zip(scratch.local()) {
            *pose = local.into();
        }
        if let Some((globals, skins)) = matrices {
            model.compose(scratch.local(), globals);
            model.skin(globals, skins);
        }
        true
    })
}

#[cfg(test)]
pub(crate) type Moves<'a> = (u32, &'a [f32], &'a [f32]);

#[cfg(test)]
pub(crate) fn opened(
    meshes: &[(&[f32], Option<u16>)],
    joints: &[(i32, f32, f32)],
    clips: &[&[Moves<'_>]],
) -> crate::LoomBridgeAnswer {
    use loom_model_payload::{Clip, Joint, Limits, Mesh, Track, Words};
    let bytes = |values: &[f32]| values.iter().map(|v| v.to_le_bytes()).collect::<Vec<_>>();
    let words = Words::from_little_endian_words;
    let meshes: Vec<_> = meshes
        .iter()
        .map(|&(positions, joint)| {
            let count = joint.map_or(0, |_| positions.len() / 3);
            let joints = [joint.unwrap_or(0), 0, 0, 0].map(u16::to_le_bytes);
            let indices = (0..positions.len() as u32 / 3).map(u32::to_le_bytes);
            (
                bytes(positions),
                joints.repeat(count),
                bytes(&[1., 0., 0., 0.].repeat(count)),
                indices.collect::<Vec<_>>(),
            )
        })
        .collect();
    let mesh = |(positions, joints, weights, indices)| Mesh {
        colors: &[],
        targets: Vec::new(),
        morph_weights: words(&[]),
        name: "",
        joint_indices: joints,
        joint_weights: words(weights),
        cards: words(&[]),
        positions: words(positions),
        normals: words(&[]),
        texcoords: words(&[]),
        material: -1,
        indices: words(indices),
    };
    let meshes = meshes.iter().map(|(a, b, c, d)| mesh((a, b, c, d)));
    let places: Vec<_> = joints
        .iter()
        .map(|&(_, place, shift)| {
            let mut inverse_bind = loom_terrain_particles::rig_math::IDENTITY_MATRIX;
            inverse_bind[3][0] = shift;
            let pose = [place, 0., 0., 0., 0., 0., 1., 1., 1., 1.];
            bytes(&[&pose, inverse_bind.as_flattened()].concat())
        })
        .collect();
    let names = ["root", "middle", "tip"];
    let joints = names.iter().zip(joints).zip(&places);
    let joints = joints.map(|((name, joint), place)| Joint {
        name,
        parent: joint.0,
        transform: words(place),
    });
    let keys: Vec<Vec<_>> = clips
        .iter()
        .map(|tracks| {
            tracks
                .iter()
                .map(|(i, t, v)| (*i, bytes(t), bytes(v)))
                .collect()
        })
        .collect();
    let clips = keys.iter().zip(["a", "b"]).map(|(tracks, name)| Clip {
        name,
        duration: 1.,
        tracks: tracks
            .iter()
            .map(|(joint, times, places)| Track {
                joint: *joint,
                times: words(times),
                translations: words(places),
                rotations: words(&[]),
                scales: words(&[]),
            })
            .collect(),
        events: Vec::new(),
    });
    let file = loom_model_payload::Model::rigged(
        Vec::new(),
        Vec::new(),
        meshes.collect(),
        joints.collect(),
        clips.collect(),
    );
    let opened = model::open(&file.encoded(), Limits::STANDARD);
    assert!(crate::free(opened.parts.id));
    opened.model
}

#[test]
fn matrices_and_bounds_follow_the_joints_and_damaged_models_are_refused() {
    use crate::{DONE, REFUSED, free};
    use loom_terrain_particles::rig_math::{IDENTITY_MATRIX, translation};
    let near = [-1., 0., 0., 1., 1., 1., 1., -1., -1.];
    let wide = [-5., -5., -5., 5., 5., 5., 5., -5., 5.];
    let joints = [(-1, 0., 0.), (0, 1., -1.)];
    let walk: &[Moves<'_>] = &[(0, &[0., 1.], &[0., 0., 0., 4., 0., 0.])];
    let answer = opened(&[(&near, Some(1)), (&wide, None)], &joints, &[walk]);
    assert_eq!(answer.state, DONE);
    let id = answer.id;

    let base = LoomPoseSample {
        clip: 0,
        root: -1,
        time: 1.,
        weight: 1.,
        mode: 0,
    };
    let mut local = [LoomRigPose::from(LocalPose::default()); 2];
    let [mut globals, mut skins] = [[IDENTITY_MATRIX; 2]; 2];
    let matrices = Some((&mut globals[..], &mut skins[..]));
    assert!(evaluate(id, &[base], &[], &mut local, matrices));
    assert_eq!(globals.map(|m| translation(m)[0]), [4., 5.]);
    assert_eq!(skins.map(|m| translation(m)[0]), [4., 4.]);
    let [mut composed, mut skinned] = [[IDENTITY_MATRIX; 2]; 2];
    assert!(compose(id, &local, &mut composed) && skin(id, &composed, &mut skinned));
    assert_eq!((composed, skinned), (globals, skins));
    assert!(!compose(id, &local[..1], &mut composed[..1]));
    assert!(!skin(id, &globals[..1], &mut skinned[..1]));

    let ends = |b: LoomPoseBounds| (b.lo.x, b.hi.x);
    assert_eq!(bounds(id, &skins, &[0, 1]).map(ends), Some((3., 5.)));
    assert_eq!(bounds(id, &skins, &[1, 0]).map(ends), Some((-5., 5.)));
    assert!(bounds(id, &skins, &[1, 1]).is_none());
    assert!(bounds(id, &skins[..1], &[0, 0]).is_none());
    let alone = opened(&[(&near, Some(1))], &joints, &[walk]).id;
    let animated = with(alone, |model: &Model<'static>| model.bounds());
    assert_eq!(animated.map(|b| (b.lo[0], b.hi[0])), Some((-1., 7.)));

    for parent in [-2, 1, 2] {
        let joints = [joints[0], (parent, 1., -1.)];
        assert_eq!(opened(&[(&near, None)], &joints, &[]).state, REFUSED);
    }
    for joint in [2, u16::MAX - 1] {
        let refused = opened(&[(&near, Some(joint))], &joints, &[]);
        assert_eq!(refused.state, REFUSED);
    }
    assert!(free(id) && free(alone));
}

#[test]
fn shared_offsets_follow_the_model_clip_time_and_weight_but_not_the_joint_mask() {
    use crate::{REFUSED, free};
    let mesh = [([0.; 9], None)];
    let mesh = mesh.each_ref().map(|(places, joint)| (&places[..], *joint));
    let joints = [(-1, 0., 0.), (0, 0., 0.)];
    let [near, far] = [4., 8.].map(|distance| [0., 0., 0., distance, 0., 0.]);
    let [a, b]: [[Moves<'_>; 1]; 2] = [&near, &far].map(|places| [(0, &[0., 1.][..], &places[..])]);
    let short: &[Moves<'_>] = &[(0, &[0., 1.], &near[..5])];
    assert_eq!(opened(&mesh, &joints, &[short]).state, REFUSED);
    let first = opened(&mesh, &joints, &[&a, &b]);
    let second = opened(&mesh, &joints, &[&b, &a]);
    let base = LoomPoseSample {
        clip: -1,
        root: -1,
        time: 0.,
        weight: 1.,
        mode: 0,
    };
    let sample = |id, clip, root, time, weight| {
        let mut out = [LoomRigPose::from(LocalPose::default()); 2];
        let layer = LoomPoseSample {
            clip,
            root,
            time,
            weight,
            mode: 4,
        };
        assert!(evaluate(id, &[base, layer], &[], &mut out, None));
        out[0].translation.x
    };
    assert_eq!(sample(first.id, 0, 1, 0.5, 1.), 0.);
    assert_eq!(sample(first.id, 0, 0, 0.5, 1.), 2.);
    assert_eq!(sample(first.id, 0, 0, 0.5, 0.5), 1.);
    assert_eq!(sample(first.id, 0, 0, 1., 0.5), 2.);
    assert_eq!(sample(first.id, 1, 0, 1., 0.5), 4.);
    assert_eq!(sample(second.id, 1, 0, 1., 0.5), 2.);
    assert!(free(first.id) && free(second.id));
}

#[test]
fn replacement_only_hides_earlier_tracks_in_its_subtree() {
    use crate::free;
    let bind = LoomRigPose::from(LocalPose::default());
    let joints = [(-1, 0., 0.), (0, 0., 0.), (1, 0., 0.)];
    let all: [Moves<'_>; 3] = [0, 1, 2].map(|joint| (joint, &[0.][..], &[4., 0., 0.][..]));
    let pair: [Moves<'_>; 2] = [0, 1].map(|joint| (joint, &[0.][..], &[8., 0., 0.][..]));
    let id = opened(&[(&[0.; 9], None)], &joints, &[&all, &pair]).id;
    let base = LoomPoseSample {
        clip: 0,
        root: -1,
        time: 0.,
        weight: 1.,
        mode: 0,
    };
    let from = LoomPoseSample {
        clip: 1,
        mode: 1,
        weight: 0.5,
        ..base
    };
    let replace = LoomPoseSample {
        clip: 1,
        root: 1,
        mode: 3,
        ..base
    };
    let mix = LoomPoseSample {
        mode: 2,
        weight: 0.5,
        ..base
    };
    let mut out = [bind; 3];
    assert!(evaluate(
        id,
        &[base, from, replace, mix],
        &[],
        &mut out,
        None
    ));
    assert_eq!(out.map(|p| p.translation.x), [5., 6., 3.]);
    assert!(evaluate(id, &[base, from], &[], &mut out, None));
    assert_eq!(out.map(|p| p.translation.x), [6., 6., 2.]);
    assert!(free(id));
}
