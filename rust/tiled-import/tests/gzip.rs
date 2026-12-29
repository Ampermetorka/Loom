#![forbid(unsafe_code)]

use loom_tiled_import::parse;
use loom_wire_bytes::decode_base64;

const BASIC: &str = "H4sIAAAAAAAC/2NgYGBgBGImBoYHzEAaAHZoWg8QAAAA";
const EXTENDED: &str = "H4sIHwAAAAAC/wQAVEVTVGF0bGFzAG5vdGUAWlZjYGBgYARiJgaGB8xAGgB2aFoPEAAAAA==";
const OVERSIZED: &str = "H4sIAAAAAAAC/+3BAQEAAACAkP6v7ggKAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAauuOl9cQAAAA";

fn encode_base64(bytes: &[u8]) -> String {
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let bits = chunk
            .iter()
            .enumerate()
            .fold(0u32, |sum, (i, &b)| sum | (u32::from(b) << (16 - 8 * i)));
        for i in 0..4 {
            out.push(if i <= chunk.len() {
                alphabet[((bits >> (18 - 6 * i)) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
    out
}

fn cells(bytes: &[u8], width: usize) -> Result<Vec<u32>, String> {
    let json = format!(
        r#"{{"width":{width},"height":1,"tilewidth":8,"tileheight":8,"layers":[{{"type":"tilelayer","encoding":"base64","compression":"gzip","data":"{}"}}]}}"#,
        encode_base64(bytes)
    );
    Ok(parse(json.as_bytes())?.layers.remove(0).gids)
}

#[test]
fn python_gzip_and_optional_fields_preserve_flip_bits() {
    for fixture in [BASIC, EXTENDED] {
        let bytes = decode_base64(fixture.as_bytes()).unwrap();
        assert_eq!(cells(&bytes, 4).unwrap(), [0, 1, 0xe000_0002, 3]);
    }
}

#[test]
fn truncation_and_member_boundaries() {
    let basic = decode_base64(BASIC.as_bytes()).unwrap();
    let extended = decode_base64(EXTENDED.as_bytes()).unwrap();
    for length in 0..extended.len() {
        assert!(cells(&extended[..length], 4).is_err(), "length {length}");
    }
    assert!(cells(&[basic.as_slice(), basic.as_slice()].concat(), 8).is_err());
    let mut trailing = basic.clone();
    trailing.push(0);
    assert!(cells(&trailing, 4).is_err());
    let mut extra = basic;
    let insert_at = extra.len() - 8;
    extra.insert(insert_at, 0);
    assert!(cells(&extra, 4).is_err());
}

#[test]
fn header_fields_and_trailer_checks() {
    let basic = decode_base64(BASIC.as_bytes()).unwrap();
    let extended = decode_base64(EXTENDED.as_bytes()).unwrap();
    for i in [0, 1, 2, 3, 10, 11, 12, 21, 26, 27, 28, 29]
        .into_iter()
        .chain(extended.len() - 8..extended.len())
    {
        let mut bytes = extended.clone();
        bytes[i] ^= 0x80;
        assert!(cells(&bytes, 4).is_err(), "offset {i}");
    }
    for flag in [8u8, 16] {
        let mut missing_terminator = basic.clone();
        missing_terminator[3] = flag;
        let end = basic.len() - 8;
        missing_terminator.splice(10..end, [1, 2, 3]);
        assert!(cells(&missing_terminator, 4).is_err(), "flag {flag}");
    }
}

#[test]
fn forged_output_sizes_do_not_control_allocation() {
    let basic = decode_base64(BASIC.as_bytes()).unwrap();
    for width in [3usize, 5] {
        let mut bytes = basic.clone();
        let at = bytes.len() - 4;
        bytes[at] = (width * 4) as u8;
        assert!(cells(&bytes, width).is_err(), "width {width}");
    }
    let oversized = decode_base64(OVERSIZED.as_bytes()).unwrap();
    assert!(cells(&oversized, 4).is_err());
}
