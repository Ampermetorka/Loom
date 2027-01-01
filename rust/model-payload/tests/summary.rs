#![forbid(unsafe_code)]

use loom_model_payload::{Error, Limits, Summary, decode};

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

#[test]
fn a_summary_reads_a_slice_and_names_each_refusal() {
    let mut bytes = Vec::new();
    words(
        &mut bytes,
        &[
            0x334d4754,
            1,
            0,
            0,
            1,
            3,
            1,
            0,
            u32::MAX,
            0xc0000000,
            0,
            0,
            0x3f800000,
            0,
            0,
            0,
            0x3f800000,
            0,
            0,
            1,
            2,
        ],
    );
    let mut framed = vec![7, 8, 9];
    framed.extend_from_slice(&bytes);
    framed.push(10);
    let slice = &framed[3..framed.len() - 1];
    let summary = decode(slice, Limits::PLUGIN).unwrap().summary();
    assert_eq!(
        summary,
        Summary {
            clips: 0,
            meshes: 1,
            vertices: 3,
            triangles: 1,
            lower: [-2.0, 0.0, 0.0],
            upper: [1.0, 1.0, 0.0],
        }
    );
    for length in 0..bytes.len() {
        assert_eq!(decode(&bytes[..length], Limits::PLUGIN).unwrap_err(), Error::Malformed, "{length}");
    }
    let mut longer = bytes.clone();
    longer.push(0);
    assert_eq!(decode(&longer, Limits::PLUGIN).unwrap_err(), Error::Malformed);
    let mut small = Limits::PLUGIN;
    small.vertices = 2;
    assert_eq!(decode(&bytes, small).unwrap_err(), Error::LimitExceeded);
    let mut tight = Limits::PLUGIN;
    tight.payload_bytes = bytes.len() - 1;
    assert_eq!(decode(&bytes, tight).unwrap_err(), Error::LimitExceeded);
    let mut empty = bytes[..20].to_vec();
    empty[16] = 0;
    assert_eq!(decode(&empty, Limits::PLUGIN).unwrap_err(), Error::Empty);
}
