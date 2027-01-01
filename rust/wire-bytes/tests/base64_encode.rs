use loom_wire_bytes::{decode_base64, encode_base64};

#[test]
fn encode_round_trips_with_decode() {
    let all: Vec<u8> = (0..=255u8).collect();
    let cases: &[&[u8]] = &[
        b"",
        b"f",
        b"fo",
        b"foo",
        b"foob",
        b"fooba",
        b"foobar",
        &[0u8, 0, 0],
        &[255u8, 255, 255],
        &all,
    ];
    for data in cases {
        let encoded = encode_base64(data);
        assert_eq!(
            decode_base64(encoded.as_bytes()).unwrap().as_slice(),
            *data,
            "len {}",
            data.len()
        );
    }
}

#[test]
fn encode_matches_the_standard() {
    assert_eq!(encode_base64(b""), "");
    assert_eq!(encode_base64(b"f"), "Zg==");
    assert_eq!(encode_base64(b"fo"), "Zm8=");
    assert_eq!(encode_base64(b"foo"), "Zm9v");
    assert_eq!(encode_base64(b"foob"), "Zm9vYg==");
    assert_eq!(encode_base64(b"fooba"), "Zm9vYmE=");
    assert_eq!(encode_base64(b"foobar"), "Zm9vYmFy");
}