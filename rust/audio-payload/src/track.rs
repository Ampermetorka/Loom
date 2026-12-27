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

pub(crate) fn packet_share(needed: usize, minimum: usize) -> usize {
    if needed <= minimum {
        minimum
    } else {
        needed.div_ceil(cores()).max(minimum)
    }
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
        .min(longest.min(valid).saturating_add(packet_frames))
        .min(1 << 20);
    let mut planes = planes(channels, capacity)?;
    for packet in packets {
        read(packet, &mut planes)?;
        let silent = unheard.min(planes[0].len());
        if silent != 0 {
            for plane in &mut planes {
                plane.drain(..silent);
            }
            unheard -= silent;
        }
        if planes[0].len().min(valid) > longest {
            return Err(Error::LimitExceeded);
        }
        if planes[0].len() >= valid {
            break;
        }
    }
    let frames = planes[0].len().min(valid);
    if frames == 0 {
        return Err(Error::BadFormat);
    }
    let mut iter = planes.into_iter();
    let mut samples = iter.next().ok_or(Error::BadFormat)?;
    samples.truncate(frames);
    samples
        .try_reserve_exact(
            frames
                .checked_mul(channels - 1)
                .ok_or(Error::LimitExceeded)?,
        )
        .map_err(|_| Error::LimitExceeded)?;
    for plane in iter {
        samples.extend_from_slice(&plane[..frames]);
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
