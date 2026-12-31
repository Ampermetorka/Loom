#![forbid(unsafe_code)]

use loom_model_payload::{Error, Limits, decode};

fn words(bytes: &mut Vec<u8>, values: &[u32]) {
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes())
    }
}

fn meshes(count: u32, vertices: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    words(&mut bytes, &[0x334d4754, 1, 0, 0, count]);
    for _ in 0..count {
        words(&mut bytes, &[vertices, 1, 0, u32::MAX]);
        for vertex in 0..vertices * 3 {
            words(&mut bytes, &[(vertex as f32).to_bits()]);
        }
        words(&mut bytes, &[0, 1, 2]);
    }
    bytes
}

fn name(bytes: &mut Vec<u8>, name: &str) {
    words(bytes, &[name.len() as u32]);
    bytes.extend_from_slice(name.as_bytes());
}

fn floats(bytes: &mut Vec<u8>, values: &[f32]) {
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes())
    }
}

fn posed(skinned: bool, clip: bool, morphs: bool) -> Vec<u8> {
    let mut bytes = Vec::new();
    let joints = u32::from(skinned || clip);
    let flags = 4 * u32::from(skinned) + 64 * u32::from(morphs);
    words(
        &mut bytes,
        &[
            0x334d4754,
            2 + u32::from(morphs),
            0,
            0,
            1,
            joints,
            u32::from(clip),
            0,
        ],
    );
    words(&mut bytes, &[3, 1, flags, u32::MAX]);
    floats(&mut bytes, &[0., 0., 0., 1., 0., 0., 0., 1., 0.]);
    if skinned {
        bytes.extend_from_slice(&[0; 24]);
        floats(
            &mut bytes,
            &[1., 0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0.],
        );
    }
    if morphs {
        words(&mut bytes, &[2]);
        floats(&mut bytes, &[0., 0.5]);
        for shift in [0.25, 0.5] {
            words(&mut bytes, &[1]);
            floats(&mut bytes, &[shift; 9]);
        }
    }
    words(&mut bytes, &[0, 1, 2]);
    if joints == 1 {
        name(&mut bytes, "root");
        words(&mut bytes, &[u32::MAX]);
        let mut joint = [0.0f32; 26];
        for index in [6, 7, 8, 9, 10, 15, 20, 25] {
            joint[index] = 1.0
        }
        floats(&mut bytes, &joint);
    }
    let one = 1.0f32.to_bits();
    if clip {
        name(&mut bytes, "walk");
        words(
            &mut bytes,
            &[one, 1, 1, 0, 2, 1, 0, one, 0, 0, 0, 0, 0, 0, 0],
        );
        name(&mut bytes, "step");
    }
    if morphs {
        words(&mut bytes, &[1]);
        name(&mut bytes, "open");
        words(&mut bytes, &[one, 1, 0, 2]);
        floats(&mut bytes, &[0., 1., 0., 0., 1., 1.]);
    }
    bytes
}

fn lit() -> Vec<u8> {
    let mut bytes = Vec::new();
    words(&mut bytes, &[0x334d4754, 3, 1, 1, 1, 0, 0, 0]);
    floats(&mut bytes, &[1., 1., 1., 1., 0., 1.]);
    words(&mut bytes, &[0, 0, 4 | 1 << 8 | 1 << 9]);
    words(&mut bytes, &[1, 0.5f32.to_bits(), 0]);
    floats(&mut bytes, &[1., 0.5, 0.]);
    words(&mut bytes, &[0, 0, 0, 1f32.to_bits(), 0]);
    words(&mut bytes, &[1, 1, u32::MAX]);
    words(&mut bytes, &[3, 1, 0, 0]);
    floats(&mut bytes, &[0., 0., 0., 1., 0., 0., 0., 1., 0.]);
    words(&mut bytes, &[0, 1, 2]);
    bytes
}

fn stands_every_length_and_byte_change(payload: &[u8]) {
    let limits = Limits::UNTRUSTED;
    assert_eq!(decode(payload, limits).unwrap().encoded(), payload);
    for length in 0..payload.len() {
        let shorter = decode(&payload[..length], limits);
        assert_eq!(shorter.err(), Some(Error::Malformed), "{length}");
    }
    let mut longer = payload.to_vec();
    longer.push(0);
    assert_eq!(decode(&longer, limits).err(), Some(Error::Malformed));
    for index in 0..payload.len() {
        for bit in [1, 0x80, 0xff] {
            let mut changed = payload.to_vec();
            changed[index] ^= bit;
            let Ok(model) = decode(&changed, limits) else {
                continue;
            };
            let written = model.encoded();
            let again = decode(&written, limits).unwrap();
            assert_eq!(again.encoded(), written, "{index} {bit}");
        }
    }
}

#[test]
fn plain_meshes_stand_every_length_and_byte_change() {
    stands_every_length_and_byte_change(&meshes(2, 3));
}

#[test]
fn skinned_animated_and_morph_payloads_stand_every_length_and_byte_change() {
    let kinds = [
        (true, false, false),
        (false, true, false),
        (false, false, true),
        (true, true, true),
    ];
    for (skinned, clip, morphs) in kinds {
        let payload = posed(skinned, clip, morphs);
        let model = decode(&payload, Limits::UNTRUSTED);
        let model = model.unwrap_or_else(|error| panic!("{skinned} {clip} {morphs} {error:?}"));
        assert_eq!(model.meshes()[0].joint_indices.is_empty(), !skinned);
        assert_eq!(model.clips().len(), usize::from(clip));
        assert_eq!(model.morph_clips().len(), usize::from(morphs));
        stands_every_length_and_byte_change(&payload);
    }
}

#[test]
fn a_material_with_maps_and_glow_stands_every_length_and_byte_change() {
    let payload = lit();
    let model = decode(&payload, Limits::UNTRUSTED).unwrap();
    let material = &model.materials()[0];
    assert_eq!((material.normal, material.finish), (Some((0, 1.)), Some(0)));
    let surface = material.surface;
    assert_eq!((surface.coverage, surface.cutoff), (1, 0.5));
    assert_eq!(
        (surface.emission, surface.emission_texture),
        ([1., 0.5, 0.], 0)
    );
    stands_every_length_and_byte_change(&payload);
}

#[test]
fn a_content_fault_is_judged_before_the_morph_budget() {
    let mut payload = posed(false, false, true);
    payload[48..52].copy_from_slice(&f32::NAN.to_le_bytes());
    let tight = Limits {
        total_keys: 1,
        ..Limits::UNTRUSTED
    };
    assert_eq!(decode(&payload, tight).err(), Some(Error::Malformed));
    assert_eq!(
        decode(&payload, Limits::UNTRUSTED).err(),
        Some(Error::Malformed)
    );
    let sound = posed(false, false, true);
    assert_eq!(decode(&sound, tight).err(), Some(Error::LimitExceeded));
}

#[test]
fn a_count_beyond_the_end_is_refused() {
    let whole = meshes(1, 20_000);
    assert!(decode(&whole, Limits::STANDARD).is_ok());
    let shorter = decode(&whole[..whole.len() - 4], Limits::STANDARD);
    assert_eq!(shorter.err(), Some(Error::Malformed));
}

#[test]
fn every_coverage_with_maps_glow_and_vertex_colors_keeps_its_bytes() {
    for coverage in 0u32..3 {
        let mut payload = lit();
        payload[68..72].copy_from_slice(&coverage.to_le_bytes());
        if coverage != 1 {
            payload[72..76].copy_from_slice(&[0; 4]);
        }
        let end = payload.len() - 12;
        payload[end - 44..end - 40].copy_from_slice(&32u32.to_le_bytes());
        let colors = [255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 188, 128];
        payload.splice(end..end, colors);
        let model = decode(&payload, Limits::STANDARD).unwrap();
        assert_eq!(model.encoded(), payload);
        assert_eq!(model.meshes()[0].colors, colors);
        assert_eq!(model.materials()[0].normal, Some((0, 1.)));
        assert_eq!(model.materials()[0].finish, Some(0));
        payload.remove(end);
        assert_eq!(
            decode(&payload, Limits::STANDARD).err(),
            Some(Error::Malformed)
        );
    }
}

#[test]
fn maps_outside_the_textures_and_a_scale_that_is_not_finite_are_refused() {
    let wrong = [
        (68, 3),
        (92, 1),
        (100, 1),
        (104, f32::NAN.to_bits()),
        (104, f32::INFINITY.to_bits()),
        (108, 1),
    ];
    for (place, value) in wrong {
        let mut payload = lit();
        payload[place..place + 4].copy_from_slice(&value.to_le_bytes());
        assert_eq!(
            decode(&payload, Limits::STANDARD).err(),
            Some(Error::Malformed),
            "{place} {value}"
        );
    }
}
