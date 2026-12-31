#![forbid(unsafe_code)]

use crate::{LoomBridgeAnswer, bytes};
use loom_audio_payload::{Error, Limits, decode_file};

pub fn decode(input: &[u8], room: usize) -> LoomBridgeAnswer {
    let room = i64::try_from(room).unwrap_or(i64::MAX);
    let limits = Limits {
        max_payload_bytes: Limits::STANDARD.max_payload_bytes.min(room),
        ..Limits::STANDARD
    };
    bytes(|| {
        let decoded = decode_file(input, limits).and_then(|payload| payload.encode());
        Some(decoded.unwrap_or_else(|error| name(error).into()))
    })
}

fn name(error: Error) -> &'static str {
    match error {
        Error::Truncated => "truncated",
        Error::BadMagic => "badMagic",
        Error::UnsupportedVersion => "unsupportedVersion",
        Error::BadFormat => "badFormat",
        Error::LimitExceeded => "limitExceeded",
        Error::BadSamples => "badSamples",
        Error::TrailingBytes => "trailingBytes",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{find, free};

    #[test]
    fn a_file_becomes_a_payload_that_fits_or_the_name_of_its_error() {
        let mut wave =
            b"RIFF\x2c\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0"
                .to_vec();
        wave.extend(b"data\x08\0\0\0\0\0\0\x40\0\xc0\0\x80");
        let answer = |file: &[u8], room| {
            let id = decode(file, room).id;
            let bytes = find::<Vec<u8>>(id).unwrap();
            free(id);
            bytes.to_vec()
        };
        let mut payload = b"TGA1\x01\0\x01\0\x40\x1f\0\0\x04\0\0\0".to_vec();
        payload.extend([0., 0.5, -0.5, -1f32].iter().flat_map(|v| v.to_le_bytes()));
        assert_eq!(answer(&wave, 32), payload);
        assert_eq!(answer(&wave, usize::MAX), payload);
        assert_eq!(answer(&wave, 31), b"limitExceeded");
        assert_eq!(answer(&wave[..40], 32), b"truncated");
        wave[24..28].copy_from_slice(&96000u32.to_le_bytes());
        assert_eq!(answer(&wave, 32), b"badFormat");
    }
}
