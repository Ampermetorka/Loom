use crate::{
    Error, Limits, Payload,
    aac::{Aac, Config},
    alac::Alac,
};
use std::{sync::OnceLock, thread::available_parallelism};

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
    pub(crate) fn track(
        self,
        packets: Vec<&[u8]>,
        skipped: usize,
        end: usize,
        file_size: usize,
        limits: Limits,
    ) -> Result<Payload, Error> {
        let (rate, channels) = self.format();
        match self {
            Self::Aac(c) => {
                let longest = admit(rate, channels, &packets, skipped, end, file_size, limits)?;
                if let Some((frames, samples)) = c.split(&packets, skipped, end, longest) {
                    return Ok(Payload {
                        rate: rate.into(),
                        channels: channels as i64,
                        frames: frames as i64,
                        samples,
                    });
                }
                let mut d = Aac::new(c)?;
                decode(
                    rate,
                    channels,
                    packets,
                    1024,
                    skipped,
                    end,
                    file_size,
                    limits,
                    |p, v| d.decode(p, v),
                )
            }
            Self::Alac(mut d) => {
                let longest = admit(rate, channels, &packets, skipped, end, file_size, limits)?;
                if skipped == 0
                    && let Some((frames, samples)) = d.split(&packets, end, longest)
                {
                    return Ok(Payload {
                        rate: rate.into(),
                        channels: channels as i64,
                        frames: frames as i64,
                        samples,
                    });
                }
                decode(
                    rate,
                    channels,
                    packets,
                    d.frame_length,
                    skipped,
                    end,
                    file_size,
                    limits,
                    |p, v| d.decode(p, v),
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
