#![forbid(unsafe_code)]

use loom_model_payload::{Limits, Summary, decode};

fn words(bytes: &mut Vec<u8>, values: &[u32]) {
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes())
    }
}

fn payload(meshes: &[&[[f32; 3]]]) -> Vec<u8> {
    let mut bytes = Vec::new();
    words(&mut bytes, &[0x334d4754, 1, 0, 0, meshes.len() as u32]);
    for points in meshes {
        words(&mut bytes, &[points.len() as u32, 2, 0, u32::MAX]);
        words(
            &mut bytes,
            &points
                .as_flattened()
                .iter()
                .map(|v| v.to_bits())
                .collect::<Vec<_>>(),
        );
        words(&mut bytes, &[0; 6]);
    }
    bytes
}

#[test]
fn a_summary_adds_the_meshes_and_spans_all_their_positions() {
    let first = [[-1.0, 2.0, 3.0], [4.0, -5.0, 6.0]];
    let second = [[0.5, 9.0, -7.0], [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]];
    let bytes = payload(&[&first, &second]);
    let summary = decode(&bytes, Limits::UNTRUSTED).unwrap().summary();
    let expected = Summary {
        clips: 0,
        meshes: 2,
        vertices: 5,
        triangles: 4,
        lower: [-1.0, -5.0, -7.0],
        upper: [4.0, 9.0, 6.0],
    };
    assert_eq!(summary, expected);
}

#[test]
fn a_summary_of_one_point_has_equal_bounds() {
    let bytes = payload(&[&[[-3.0, 1e30, 0.25]]]);
    let summary = decode(&bytes, Limits::UNTRUSTED).unwrap().summary();
    assert_eq!((summary.vertices, summary.triangles), (1, 2));
    assert_eq!(summary.lower, [-3.0, 1e30, 0.25]);
    assert_eq!(summary.upper, summary.lower);
}
