#![forbid(unsafe_code)]

use loom_signatures::{Algorithm, record, verify};
use std::path::Path;

mod json;
use json::Value;

fn fixture(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Tests/Fixtures")
        .join(name);
    Value::parse(&std::fs::read_to_string(path).unwrap())
}

fn mutate_cms(bytes: &[u8], seed: &mut u64) -> Vec<u8> {
    let mut next = |bound: usize| -> usize {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        ((*seed >> 33) as usize) % bound
    };
    let mut result = bytes.to_vec();
    match next(4) {
        0 => {
            let at = next(result.len());
            let bit = next(8) as u8;
            result[at] ^= 1u8 << bit;
        }
        1 => {
            let byte = next(256) as u8;
            let at = next(result.len());
            result.insert(at, byte);
        }
        2 => {
            let at = next(result.len());
            result.remove(at);
        }
        _ => {
            let len = next(result.len());
            result.truncate(len);
        }
    }
    result
}

#[test]
fn damaged_messages_are_refused() {
    let root = fixture("cms-signatures.json");
    let content = root["digest"].base64();
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    for name in ["good-p256", "good-plain-rsa2048", "good-chunks", "good-keyid"] {
        let entry = &root["messages"][name];
        assert!(entry["valid"].flag(), "{name}");
        let message = entry["message"].base64();
        let certificate = root["certificates"][entry["certificate"].text()].base64();
        let original = record(&message).unwrap();
        for _ in 0..200 {
            let damaged = mutate_cms(&message, &mut seed);
            if verify(&damaged, &content, &certificate) {
                assert_eq!(record(&damaged).as_ref(), Some(&original), "{name}");
            }
        }
    }
}

#[test]
fn extractor_reads_definite_noattr_and_indefinite_signed_data() {
    let root = fixture("cms-signatures.json");
    for (name, algorithm, expected_len, has_attributes) in [
        ("good-openssl-rsa", Algorithm::RsaSha256, Some(256), true),
        ("good-openssl-rsa-plain", Algorithm::RsaSha256, Some(256), false),
        ("good-openssl-stream", Algorithm::EcdsaSha256, None, true),
        ("good-rsa2048", Algorithm::RsaSha256, Some(256), true),
        ("good-plain-rsa2048", Algorithm::RsaSha256, Some(256), false),
        ("good-chunks", Algorithm::RsaSha256, Some(256), true),
    ] {
        let entry = &root["messages"][name];
        assert!(entry["valid"].flag(), "{name}");
        let message = entry["message"].base64();
        let extracted = record(&message).expect(name);
        assert_eq!(extracted.algorithm, algorithm, "{name}");
        if let Some(len) = expected_len {
            assert_eq!(extracted.signature.len(), len, "{name}");
        } else {
            assert!(!extracted.signature.is_empty(), "{name}");
        }
        assert_eq!(extracted.signed_attributes.is_some(), has_attributes, "{name}");
        if has_attributes {
            assert_eq!(
                extracted.signed_attributes.as_deref().and_then(|bytes| bytes.first().copied()),
                Some(0x31),
                "{name}"
            );
        }
        let encoded = extracted.encoded();
        let attr_len = extracted.signed_attributes.as_ref().map_or(0, Vec::len);
        assert_eq!(&encoded[..4], b"CMS1", "{name}");
        assert_eq!(encoded[4], algorithm as u8, "{name}");
        assert_eq!(encoded.len(), 9 + extracted.signature.len() + attr_len, "{name}");
    }
}

#[test]
fn extractor_survives_mutations_and_deep_indefinite_sequences() {
    let root = fixture("cms-signatures.json");
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = || -> usize {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed & 0x7fff_ffff) as usize
    };
    for name in ["good-openssl-rsa", "good-openssl-rsa-plain", "good-openssl-stream"] {
        let signature = root["messages"][name]["message"].base64();
        for iteration in 0..1500 {
            let mut bytes = signature.clone();
            match iteration % 3 {
                0 => {
                    let len = next() % bytes.len();
                    bytes.truncate(len);
                }
                1 => {
                    let at = next() % bytes.len();
                    bytes[at] = next() as u8;
                }
                _ => {
                    let at = next() % bytes.len();
                    bytes[at] ^= 0x80;
                    let byte = next() as u8;
                    let insert_at = next() % bytes.len();
                    bytes.insert(insert_at, byte);
                }
            }
            let _ = record(&bytes);
        }
    }
    let mut deep = vec![0x30u8, 0x80];
    deep.extend(std::iter::repeat_n(0x30, 64));
    deep.push(0x80);
    assert_eq!(record(&deep), None);
    assert_eq!(record(&vec![0x30; 4096]), None);
}
