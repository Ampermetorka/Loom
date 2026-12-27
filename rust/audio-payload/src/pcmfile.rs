use crate::{Error, Limits, Payload, Sound, sound::place, track::peak};
use std::ops::Range;

static A_LAW: [f32; 256] = {
    let mut samples = [0.0; 256];
    let mut word = 0;
    while word < 256 {
        let value = word as i32 ^ 0x55;
        let low = (value & 15) << 4;
        let magnitude = match (value >> 4) & 7 {
            0 => low + 8,
            segment => (low + 264) << (segment - 1),
        };
        let sign = if value & 128 != 0 { 1 } else { -1 };
        samples[word] = (sign * magnitude) as f32 / 32768.0;
        word += 1;
    }
    samples
};

static MU_LAW: [f32; 256] = {
    let mut samples = [0.0; 256];
    let mut word = 0;
    while word < 256 {
        let value = 255 - word as i32;
        let magnitude = ((((value & 15) << 3) + 132) << ((value >> 4) & 7)) - 132;
        let sign = if value & 128 != 0 { -1 } else { 1 };
        samples[word] = (sign * magnitude) as f32 / 32768.0;
        word += 1;
    }
    samples
};

#[derive(Clone, Copy)]
pub(crate) enum Encoding {
    Integer { width: usize, little: bool },
    Float { width: usize, little: bool },
    Unsigned,
    ALaw,
    MuLaw,
}

impl Encoding {
    pub(crate) fn width(self) -> usize {
        match self {
            Self::Integer { width, .. } | Self::Float { width, .. } => width,
            _ => 1,
        }
    }
}

impl Encoding {
    pub(crate) fn open(
        self,
        input: &[u8],
        audio: &[u8],
        frames: usize,
        channels: usize,
        rate: i64,
        limits: Limits,
    ) -> Result<Sound, Error> {
        let count = (limits.payload_size(rate, channels, frames)? - 16) / 4;
        let bytes = count
            .checked_mul(self.width())
            .and_then(|length| audio.get(..length))
            .ok_or(Error::BadFormat)?;
        let raw = Raw {
            encoding: self,
            audio: place(input, bytes)?,
        };
        Ok(Sound::plain(rate, channels, frames, raw))
    }

    fn convert(self, bytes: &[u8], channels: usize, samples: &mut impl Room) -> bool {
        match self {
            Self::Integer { width, little } => match (width, little) {
                (1, _) => planes(bytes, channels, samples, |[b]: [u8; 1]| {
                    (b as i8) as f32 / 128.0
                }),
                (2, false) => planes(bytes, channels, samples, |w| {
                    i16::from_be_bytes(w) as f32 / 32768.0
                }),
                (2, true) => planes(bytes, channels, samples, |w| {
                    i16::from_le_bytes(w) as f32 / 32768.0
                }),
                (3, false) => planes(bytes, channels, samples, |[a, b, c]| {
                    i32::from_be_bytes([a, b, c, 0]) as f32 / 2_147_483_648.0
                }),
                (3, true) => planes(bytes, channels, samples, |[a, b, c]| {
                    i32::from_le_bytes([0, a, b, c]) as f32 / 2_147_483_648.0
                }),
                (4, false) => planes(bytes, channels, samples, |w| {
                    i32::from_be_bytes(w) as f32 / 2_147_483_648.0
                }),
                (4, true) => planes(bytes, channels, samples, |w| {
                    i32::from_le_bytes(w) as f32 / 2_147_483_648.0
                }),
                _ => return false,
            },
            Self::Float { width, little } => match (width, little) {
                (4, false) => planes(bytes, channels, samples, f32::from_be_bytes),
                (4, true) => planes(bytes, channels, samples, f32::from_le_bytes),
                (_, false) => planes(bytes, channels, samples, |w| narrow(f64::from_be_bytes(w))),
                (_, true) => planes(bytes, channels, samples, |w| narrow(f64::from_le_bytes(w))),
            },
            Self::Unsigned => planes(bytes, channels, samples, |[word]| {
                (f32::from(word) - 128.0) / 128.0
            }),
            Self::ALaw => planes(bytes, channels, samples, |[word]| A_LAW[usize::from(word)]),
            Self::MuLaw => planes(bytes, channels, samples, |[word]| MU_LAW[usize::from(word)]),
        }
        true
    }

    fn is_loud(self, samples: &[f32]) -> bool {
        matches!(self, Self::Float { .. }) && peak(samples) > 4.0f32.to_bits()
    }
}

pub(crate) struct Raw {
    encoding: Encoding,
    audio: Range<usize>,
}

impl Raw {
    pub(crate) fn read(
        &self,
        input: &[u8],
        channels: usize,
        samples: &mut [f32],
    ) -> Result<(), Error> {
        let bytes = input.get(self.audio.clone()).ok_or(Error::BadFormat)?;
        if !self.encoding.convert(bytes, channels, &mut &mut *samples) {
            return Err(Error::BadFormat);
        }
        if self.encoding.is_loud(samples) {
            return Err(Error::BadSamples);
        }
        Ok(())
    }

    pub(crate) fn whole(
        &self,
        input: &[u8],
        rate: i64,
        channels: usize,
        frames: usize,
    ) -> Result<Payload, Error> {
        let bytes = input.get(self.audio.clone()).ok_or(Error::BadFormat)?;
        let mut samples = Vec::new();
        samples
            .try_reserve_exact(frames * channels)
            .map_err(|_| Error::LimitExceeded)?;
        if !self.encoding.convert(bytes, channels, &mut samples) {
            return Err(Error::BadFormat);
        }
        if self.encoding.is_loud(&samples) {
            return Err(Error::BadSamples);
        }
        Ok(Payload {
            rate,
            channels: channels as i64,
            frames: frames as i64,
            samples,
        })
    }
}

trait Room {
    fn put(&mut self, sound: impl ExactSizeIterator<Item = f32>);
}

impl Room for Vec<f32> {
    fn put(&mut self, sound: impl ExactSizeIterator<Item = f32>) {
        self.extend(sound);
    }
}

impl Room for &mut [f32] {
    fn put(&mut self, sound: impl ExactSizeIterator<Item = f32>) {
        let count = sound.len().min(self.len());
        let (own, rest) = std::mem::take(self).split_at_mut(count);
        for (to, sample) in own.iter_mut().zip(sound) {
            *to = sample;
        }
        *self = rest;
    }
}

fn narrow(value: f64) -> f32 {
    if value.abs() <= 4.0 {
        value as f32
    } else {
        f32::NAN
    }
}

fn planes<const WIDTH: usize>(
    bytes: &[u8],
    channels: usize,
    samples: &mut impl Room,
    convert: impl Fn([u8; WIDTH]) -> f32,
) {
    let words = bytes.as_chunks::<WIDTH>().0;
    match channels {
        1 => samples.put(words.iter().copied().map(convert)),
        2 => {
            let stereo = words.as_chunks::<2>().0;
            samples.put(stereo.iter().map(|pair| convert(pair[0])));
            samples.put(stereo.iter().map(|pair| convert(pair[1])));
        }
        _ => {
            for channel in 0..channels {
                samples.put(
                    words
                        .iter()
                        .skip(channel)
                        .step_by(channels)
                        .map(|w| convert(*w)),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn both_ways(
        encoding: Encoding,
        bytes: &[u8],
        frames: usize,
        channels: usize,
    ) -> Result<Payload, Error> {
        let sound = encoding.open(bytes, bytes, frames, channels, 8000, Limits::STANDARD)?;
        let mut samples = vec![7.0; frames * channels];
        let done = sound.read(bytes, &mut samples);
        let whole = sound.payload(bytes);
        assert_eq!(done, whole.as_ref().map(|_| frames).map_err(|&error| error));
        assert!(whole.as_ref().is_ok_and(|whole| whole.samples == samples) || done.is_err());
        whole
    }

    fn law(word: u8, is_a: bool) -> f32 {
        let word = if is_a { word ^ 0x55 } else { !word };
        let segment = i32::from(word >> 4 & 7);
        let low = i32::from(word & 15);
        let magnitude = match (is_a, segment) {
            (true, 0) => low * 16 + 8,
            (true, _) => (low * 16 + 264) << (segment - 1),
            _ => ((low * 8 + 132) << segment) - 132,
        };
        let sign = if (word & 128 != 0) == is_a { 1 } else { -1 };
        (sign * magnitude) as f32 / 32768.0
    }

    #[test]
    fn every_byte_of_the_two_laws_follows_the_formula() {
        let bytes: Vec<u8> = (0..=255).collect();
        for (encoding, is_a) in [(Encoding::ALaw, true), (Encoding::MuLaw, false)] {
            for channels in [1, 2] {
                let sound = both_ways(encoding, &bytes, 256 / channels, channels);
                let expected: Vec<_> = (0..channels)
                    .flat_map(|channel| bytes.iter().skip(channel).step_by(channels))
                    .map(|&word| law(word, is_a).to_bits())
                    .collect();
                let found = sound.unwrap().samples;
                assert_eq!(
                    found.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                    expected
                );
            }
        }
    }

    #[test]
    fn plain_reads_check_the_range_and_the_current_samples_each_time() {
        let format = Encoding::Float {
            width: 4,
            little: true,
        };
        let mut bytes = vec![0; 7];
        for value in [1.0f32, 2.0, 3.0, 4.0] {
            bytes.extend(value.to_le_bytes());
        }
        let sound = format
            .open(&bytes, &bytes[7..], 2, 2, 8000, Limits::STANDARD)
            .unwrap();
        let mut out = [7.0; 4];
        assert_eq!(sound.read(&bytes[..22], &mut out), Err(Error::BadFormat));
        assert_eq!(sound.read(&bytes, &mut out[..3]), Err(Error::BadFormat));
        assert_eq!(out, [7.0; 4]);
        bytes[19..].copy_from_slice(&5.0f32.to_le_bytes());
        assert_eq!(sound.read(&bytes, &mut out), Err(Error::BadSamples));
        bytes[19..].copy_from_slice(&(-4.0f32).to_le_bytes());
        assert_eq!(sound.read(&bytes, &mut out), Ok(2));
        assert_eq!(out, [1.0, 3.0, 2.0, -4.0]);
        assert_eq!(sound.payload(&bytes).unwrap().samples, out);
    }

    #[test]
    fn one_float_that_is_too_loud_refuses_the_file_at_every_place() {
        let above = f64::from_bits(4f64.to_bits() + 1);
        let quiet = [0.0, -0.0, 4.0, -4.0, 1e-310, 0.1];
        let loud = [above, -above, f64::NAN, f64::INFINITY, f64::NEG_INFINITY];
        for (width, little) in [(4, false), (4, true), (8, false), (8, true)] {
            let bytes = |values: &[f64]| -> Vec<u8> {
                let word = |&value: &f64| {
                    let mut word = if width == 8 {
                        value.to_be_bytes().to_vec()
                    } else if value.abs() == above {
                        (4f32.to_bits() + 1).to_be_bytes().to_vec()
                    } else {
                        (value as f32).to_be_bytes().to_vec()
                    };
                    if little {
                        word.reverse();
                    }
                    word
                };
                values.iter().flat_map(word).collect()
            };
            let read = |values: &[f64]| {
                let frames = values.len() / 2;
                let encoding = Encoding::Float { width, little };
                both_ways(encoding, &bytes(values), frames, 2)
            };
            let values: Vec<_> = (0..38).map(|at| quiet[at % 6]).collect();
            let expected = [0, 1].map(|channel| values.iter().skip(channel).step_by(2));
            let expected = expected
                .into_iter()
                .flatten()
                .map(|&v| (v as f32).to_bits());
            let found = read(&values).unwrap().samples;
            assert!(found.iter().map(|v| v.to_bits()).eq(expected));
            for place in 0..values.len() {
                for value in loud {
                    let mut values = values.clone();
                    values[place] = value;
                    assert_eq!(read(&values), Err(Error::BadSamples));
                }
            }
        }
    }
}
