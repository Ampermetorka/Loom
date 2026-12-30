fn push_word(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_floats(out: &mut Vec<u8>, values: &[f32]) {
    for &v in values {
        push_word(out, v.to_bits());
    }
}

fn push_name(out: &mut Vec<u8>, name: &str) {
    push_word(out, name.len() as u32);
    out.extend_from_slice(name.as_bytes());
}

struct JointDef {
    name: String,
    parent: i32,
    translation: Vec3,
    rotation: Quat,
    scale: Vec3,
}

struct TrackDef {
    joint: u32,
    times: Vec<f32>,
    translations: Vec<f32>,
    rotations: Vec<f32>,
    scales: Vec<f32>,
}

struct ClipDef {
    name: String,
    duration: f32,
    tracks: Vec<TrackDef>,
}

fn encode_rig_payload(joints: &[JointDef], clips: &[ClipDef]) -> Vec<u8> {
    let mut out = Vec::new();
    push_word(&mut out, 0x334d_4754);
    push_word(&mut out, 2);
    push_word(&mut out, 0);
    push_word(&mut out, 0);
    push_word(&mut out, 1);
    push_word(&mut out, joints.len() as u32);
    push_word(&mut out, clips.len() as u32);
    push_word(&mut out, 0);
    push_word(&mut out, 3);
    push_word(&mut out, 1);
    push_word(&mut out, 0);
    push_word(&mut out, u32::MAX);
    push_floats(&mut out, &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
    for idx in [0u32, 1, 2] {
        push_word(&mut out, idx);
    }
    for joint in joints {
        push_name(&mut out, &joint.name);
        push_word(&mut out, joint.parent as u32);
        push_floats(&mut out, &joint.translation);
        push_floats(&mut out, &joint.rotation);
        push_floats(&mut out, &joint.scale);
        for col in &IDENTITY_MATRIX {
            push_floats(&mut out, col);
        }
    }
    for clip in clips {
        push_name(&mut out, &clip.name);
        push_word(&mut out, clip.duration.to_bits());
        push_word(&mut out, clip.tracks.len() as u32);
        push_word(&mut out, 0);
        for track in &clip.tracks {
            push_word(&mut out, track.joint);
            push_word(&mut out, track.times.len() as u32);
            let flags = u32::from(!track.translations.is_empty())
                | (u32::from(!track.rotations.is_empty()) << 1)
                | (u32::from(!track.scales.is_empty()) << 2);
            push_word(&mut out, flags);
            push_floats(&mut out, &track.times);
            push_floats(&mut out, &track.translations);
            push_floats(&mut out, &track.rotations);
            push_floats(&mut out, &track.scales);
        }
    }
    out
}

fn fixture_bytes() -> Vec<u8> {
    let joints = [
        JointDef {
            name: "hips".to_owned(),
            parent: -1,
            translation: [0.0; 3],
            rotation: IDENTITY,
            scale: [1.0; 3],
        },
        JointDef {
            name: "thigh".to_owned(),
            parent: 0,
            translation: [0.0, 1.0, 0.0],
            rotation: IDENTITY,
            scale: [1.0; 3],
        },
        JointDef {
            name: "shin".to_owned(),
            parent: 1,
            translation: [0.0, -0.5, 0.125],
            rotation: IDENTITY,
            scale: [1.0; 3],
        },
        JointDef {
            name: "foot".to_owned(),
            parent: 2,
            translation: [0.0, -0.5, -0.125],
            rotation: IDENTITY,
            scale: [1.0; 3],
        },
        JointDef {
            name: "head".to_owned(),
            parent: 0,
            translation: [0.0, 1.5, 0.0],
            rotation: IDENTITY,
            scale: [1.0; 3],
        },
        JointDef {
            name: "scarf".to_owned(),
            parent: 4,
            translation: [0.0, 0.0, -0.25],
            rotation: IDENTITY,
            scale: [1.0; 3],
        },
    ];
    encode_rig_payload(
        &joints,
        &[ClipDef {
            name: "walk".to_owned(),
            duration: 1.0,
            tracks: Vec::new(),
        }],
    )
}
