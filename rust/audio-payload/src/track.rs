use crate::{
    Error, Limits, Payload, Sound,
    aac::{Aac, Config},
    alac::Alac,
    sound::{Reader, place, slices},
};
use std::{ops::Range, sync::OnceLock, thread::available_parallelism};

pub(crate) enum Codec {
    Aac(Config),
    Alac(Alac),
}

impl Codec {
    pub(crate) fn format(&self) -> (u32, usize) {
        match self {
            Self::Aac(c) => (c.rate, c.channels),
            Self::Alac(d) => (d.rate, d.channels),
        }
    }
    pub(crate) fn open(
        mut self,
        input: &[u8],
        packets: Vec<&[u8]>,
        skipped: usize,
        end: usize,
        limits: Limits,
    ) -> Result<Sound, Error> {
        let (rate, channels) = self.format();
        let longest = admit(rate, channels, &packets, skipped, end, input.len(), limits)?;
        let frames = match &mut self {
            Self::Aac(config) => config.plan(&packets, skipped, end, longest),
            Self::Alac(decoder) if skipped == 0 => decoder.plan(&packets, end, longest),
            Self::Alac(_) => None,
        };
        let places = packets.iter().map(|packet| place(input, packet));
        let track = Track {
            codec: self,
            packets: places.collect::<Result<_, _>>()?,
            skipped,
            end,
            limits,
        };
        match frames {
            Some(frames) => Ok(Sound::new(rate.into(), channels, frames, track)),
            None => track.whole(input).map(Sound::ready),
        }
    }
}

struct Track {
    codec: Codec,
    packets: Vec<Range<usize>>,
    skipped: usize,
    end: usize,
    limits: Limits,
}

impl Reader for Track {
    fn fill(&self, input: &[u8], samples: &mut [f32]) -> Option<()> {
        let packets = slices(input, &self.packets)?;
        match &self.codec {
            Codec::Aac(config) => config.fill(&packets, self.skipped, samples),
            Codec::Alac(decoder) => decoder.fill(&packets, samples),
        }
    }

    fn whole(&self, input: &[u8]) -> Result<Payload, Error> {
        let packets = slices(input, &self.packets).ok_or(Error::BadFormat)?;
        let (rate, channels) = self.codec.format();
        let (skipped, end, size, limits) = (self.skipped, self.end, input.len(), self.limits);
        match &self.codec {
            Codec::Aac(config) => {
                let mut decoder = Aac::new(config.clone())?;
                decode(
                    rate,
                    channels,
                    packets,
                    1024,
                    skipped,
                    end,
                    size,
                    limits,
                    |packet, planes| decoder.decode(packet, planes),
                )
            }
            Codec::Alac(decoder) => {
                let mut decoder = decoder.clone();
                let length = decoder.frame_length;
                decode(
                    rate,
                    channels,
                    packets,
                    length,
                    skipped,
                    end,
                    size,
                    limits,
                    |packet, planes| decoder.decode(packet, planes),
                )
            }
        }
    }
}

pub(crate) fn cores() -> usize {
    static CORES: OnceLock<usize> = OnceLock::new();
    *CORES.get_or_init(|| available_parallelism().map_or(1, |n| n.get().min(4)))
}

pub(crate) fn planes(channels: usize, capacity: usize) -> Result<Vec<Vec<f32>>, Error> {
    (0..channels)
        .map(|index| {
            let size = if index == 0 {
                capacity.checked_mul(channels).ok_or(Error::LimitExceeded)?
            } else {
                capacity
            };
            let mut plane = Vec::new();
            plane
                .try_reserve_exact(size)
                .map_err(|_| Error::LimitExceeded)?;
            Ok(plane)
        })
        .collect()
}

fn admit(
    rate: u32,
    channels: usize,
    packets: &[&[u8]],
    skipped: usize,
    end: usize,
    file_size: usize,
    limits: Limits,
) -> Result<usize, Error> {
    let rate = i64::from(rate);
    if skipped >= end
        || channels == 0
        || channels as i64 > limits.max_channels
        || rate < limits.min_sample_rate
        || rate > limits.max_sample_rate
    {
        return Err(Error::BadFormat);
    }
    let total = packets
        .iter()
        .try_fold(0usize, |n, packet| n.checked_add(packet.len()))
        .ok_or(Error::BadFormat)?;
    if total > file_size {
        return Err(Error::BadFormat);
    }
    let budget = limits.max_payload_bytes.saturating_sub(16).max(0) / 4 / channels as i64;
    Ok(limits.max_frames(rate).min(budget) as usize)
}

pub(crate) fn decode(
    rate: u32,
    channels: usize,
    packets: Vec<&[u8]>,
    packet_frames: usize,
    skipped: usize,
    end: usize,
    file_size: usize,
    limits: Limits,
    mut read: impl FnMut(&[u8], &mut [Vec<f32>]) -> Result<(), Error>,
) -> Result<Payload, Error> {
    let longest = admit(rate, channels, &packets, skipped, end, file_size, limits)?;
    let rate = i64::from(rate);
    let valid = end - skipped;
    let mut unheard = skipped;
    if unheard > longest {
        return Err(Error::LimitExceeded);
    }
    let capacity = packets
        .len()
        .saturating_mul(packet_frames)
        .min(longest.min(valid))
        .min(1 << 20);
    let mut planes = planes(channels, capacity)?;
    let mut scratch = vec![Vec::new(); channels];
    let mut frames = 0;
    for packet in packets {
        for plane in &mut scratch {
            plane.clear();
        }
        read(packet, &mut scratch)?;
        let count = scratch[0].len();
        if count > packet_frames || scratch.iter().any(|plane| plane.len() != count) {
            return Err(Error::BadFormat);
        }
        let silent = unheard.min(count);
        unheard -= silent;
        let keep = (count - silent).min(valid - frames);
        if keep > longest - frames {
            return Err(Error::LimitExceeded);
        }
        for (plane, part) in planes.iter_mut().zip(&scratch) {
            plane.try_reserve(keep).map_err(|_| Error::LimitExceeded)?;
            plane.extend_from_slice(&part[silent..silent + keep]);
        }
        frames += keep;
        if frames == valid {
            break;
        }
    }
    if frames == 0 {
        return Err(Error::BadFormat);
    }
    let mut iter = planes.into_iter();
    let mut samples = iter.next().ok_or(Error::BadFormat)?;
    samples
        .try_reserve_exact(
            frames
                .checked_mul(channels - 1)
                .ok_or(Error::LimitExceeded)?,
        )
        .map_err(|_| Error::LimitExceeded)?;
    for plane in iter {
        samples.extend_from_slice(&plane);
    }
    clip(&mut samples)?;
    Ok(crate::Payload {
        rate,
        channels: channels as i64,
        frames: frames as i64,
        samples,
    })
}

pub(crate) fn peak(samples: &[f32]) -> u32 {
    samples
        .iter()
        .fold(0, |peak, sample| peak.max(sample.to_bits() & 0x7fff_ffff))
}

pub(crate) fn clip(samples: &mut [f32]) -> Result<(), Error> {
    let peak = peak(samples);
    if peak > 4.0f32.to_bits() {
        if peak >= f32::INFINITY.to_bits() {
            return Err(Error::BadSamples);
        }
        for sample in samples {
            *sample = sample.clamp(-4.0, 4.0);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packets(end: usize, limits: Limits) -> Result<Payload, Error> {
        let mut next = 0;
        let read = |packet: &[u8], out: &mut [Vec<f32>]| {
            assert_eq!(packet[0], next);
            assert!(out.iter().all(Vec::is_empty));
            next += 1;
            let value = f32::from(next);
            out[0].extend([value, value]);
            out[1].extend([-value, -value]);
            Ok(())
        };
        let parts: Vec<&[u8]> = vec![&[0], &[1], &[2], &[3]];
        decode(8000, 2, parts, 2, 3, end, 4, limits, read)
    }

    #[test]
    fn leading_packets_are_decoded_and_only_the_audible_interval_is_kept() {
        let mut limits = Limits::STANDARD;
        limits.max_payload_bytes = 16 + 4 * 8;
        let short = packets(6, limits).unwrap();
        let full = packets(7, limits).unwrap();
        assert_eq!(short.samples, [2., 3., 3., -2., -3., -3.]);
        assert_eq!(full.samples, [2., 3., 3., 4., -2., -3., -3., -4.]);
        assert_eq!(packets(8, limits), Err(Error::LimitExceeded));
        limits.max_payload_bytes -= 1;
        assert_eq!(packets(7, limits), Err(Error::LimitExceeded));
    }

    #[test]
    fn duration_is_checked_on_the_retained_part_of_the_last_packet() {
        let mut limits = Limits::STANDARD;
        limits.max_seconds = 4. / 8000.;
        assert_eq!(packets(7, limits).unwrap().frames, 4);
        assert_eq!(packets(usize::MAX, limits), Err(Error::LimitExceeded));
        assert_eq!(packets(usize::MAX, Limits::STANDARD).unwrap().frames, 5);
    }
}
