use crate::{Error, bits::Bits};

#[derive(Clone)]
pub(crate) struct Alac {
    pub(crate) rate: u32,
    pub(crate) channels: usize,
    pub(crate) frame_length: usize,
    depth: u32,
    multiplier: u64,
    history: u64,
    rice_limit: u32,
    planes: Vec<Vec<i32>>,
    residuals: Vec<i32>,
    low: Vec<i32>,
}

impl Alac {
    pub(crate) fn new(cookie: &[u8]) -> Result<Self, Error> {
        let header = cookie.first_chunk::<24>().ok_or(Error::BadFormat)?;
        let frame_length =
            u32::from_be_bytes(header[..4].try_into().map_err(|_| Error::BadFormat)?) as usize;
        let depth = u32::from(header[5]);
        let channels = usize::from(header[9]);
        let rice_limit = u32::from(header[8]);
        if header[4] != 0
            || !(1..=16384).contains(&frame_length)
            || !matches!(depth, 16 | 20 | 24 | 32)
            || !(1..=2).contains(&channels)
            || rice_limit > 16
        {
            return Err(Error::BadFormat);
        }
        Ok(Self {
            rate: u32::from_be_bytes(header[20..].try_into().map_err(|_| Error::BadFormat)?),
            channels,
            frame_length,
            depth,
            multiplier: header[6].into(),
            history: header[7].into(),
            rice_limit,
            planes: vec![vec![0; frame_length]; channels],
            residuals: vec![0; frame_length],
            low: vec![0; frame_length * channels],
        })
    }

    pub(crate) fn decode(&mut self, packet: &[u8], output: &mut [Vec<f32>]) -> Result<(), Error> {
        let frames = self.packet(packet)?;
        for (dest, plane) in output.iter_mut().zip(&self.planes) {
            dest.try_reserve(frames).map_err(|_| Error::LimitExceeded)?;
            dest.extend(plane[..frames].iter().map(|&v| self.sound(v)));
        }
        Ok(())
    }

    fn sound(&self, sample: i32) -> f32 {
        (sample << (32 - self.depth)) as f32 / 2_147_483_648.0
    }

    fn fill(&mut self, packets: &[&[u8]], output: &mut [&mut [f32]]) -> Option<()> {
        for (index, packet) in packets.iter().enumerate() {
            let frames = self.packet(packet).ok()?;
            for (dest, plane) in output.iter_mut().zip(&self.planes) {
                let dest = dest.get_mut(index * self.frame_length..)?;
                let count = dest.len().min(self.frame_length);
                for (to, &from) in dest.iter_mut().zip(plane.get(..frames)?.get(..count)?) {
                    *to = self.sound(from);
                }
            }
        }
        Some(())
    }

    pub(crate) fn split(
        &self,
        packets: &[&[u8]],
        end: usize,
        longest: usize,
    ) -> Option<(usize, Vec<f32>)> {
        let needed = end.div_ceil(self.frame_length).min(packets.len());
        let (last, before) = packets[..needed].split_last()?;
        let length = self.clone().packet(last).ok()?;
        let frames = end.min(before.len() * self.frame_length + length);
        if frames > longest || frames < end && needed < packets.len() {
            return None;
        }
        let packets = &packets[..needed];
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
        let share = packets.len().div_ceil(cores).max(8);
        let mut samples = Vec::new();
        samples
            .try_reserve_exact(frames.checked_mul(self.channels)?)
            .ok()?;
        samples.resize(frames * self.channels, 0.0);
        let mut parts: Vec<_> = packets.chunks(share).map(|own| (own, Vec::new())).collect();
        for plane in samples.chunks_exact_mut(frames) {
            for (part, own) in parts
                .iter_mut()
                .zip(plane.chunks_mut(share * self.frame_length))
            {
                part.1.push(own);
            }
        }
        let mut parts = parts.into_iter();
        let (packets, mut own) = parts.next()?;
        std::thread::scope(|scope| {
            let others: Vec<_> = parts
                .map(|(packets, mut own)| {
                    let read = move || self.clone().fill(packets, &mut own);
                    std::thread::Builder::new().spawn_scoped(scope, read)
                })
                .collect();
            self.clone().fill(packets, &mut own)?;
            others
                .into_iter()
                .try_for_each(|other| other.ok()?.join().ok()?)
        })?;
        Some((frames, samples))
    }

    fn packet(&mut self, packet: &[u8]) -> Result<usize, Error> {
        let mut bits = Bits::new(packet)?;
        let mut channel = 0;
        let mut frames = None;
        loop {
            let element = bits.read(3);
            bits.require(0)?;
            match element {
                0 | 1 => {
                    let count = element as usize + 1;
                    if channel + count > self.channels {
                        return Err(Error::BadFormat);
                    }
                    let decoded = self.element(&mut bits, channel, count)?;
                    if frames.is_some_and(|n| n != decoded) {
                        return Err(Error::BadFormat);
                    }
                    frames = Some(decoded);
                    channel += count;
                }
                4 => {
                    bits.skip(4);
                    let align = bits.read(1) != 0;
                    let mut bytes = bits.read(8) as usize;
                    if bytes == 255 {
                        bytes += bits.read(8) as usize;
                    }
                    if align {
                        bits.skip(bits.position.wrapping_neg() & 7);
                    }
                    bits.skip(bytes * 8);
                }
                6 => {
                    let mut bytes = bits.read(4) as usize;
                    if bytes == 15 {
                        bytes = 14 + bits.read(8) as usize;
                    }
                    bits.skip(bytes * 8);
                }
                7 => {
                    let n = frames.ok_or(Error::BadFormat)?;
                    if channel != self.channels {
                        return Err(Error::BadFormat);
                    }
                    return Ok(n);
                }
                _ => return Err(Error::BadFormat),
            }
        }
    }

    fn element(
        &mut self,
        bits: &mut Bits<'_>,
        channel: usize,
        count: usize,
    ) -> Result<usize, Error> {
        bits.skip(4);
        if bits.read(12) != 0 {
            return Err(Error::BadFormat);
        }
        let partial = bits.read(1) != 0;
        let shift = bits.read(2) as u32 * 8;
        let raw = bits.read(1) != 0;
        let frames = if partial {
            bits.read(32) as usize
        } else {
            self.frame_length
        };
        let width = if raw {
            self.depth
        } else {
            (self.depth + count as u32 - 1)
                .checked_sub(shift)
                .ok_or(Error::BadFormat)?
        };
        if !(1..=self.frame_length).contains(&frames) || shift >= 24 || !(1..=32).contains(&width) {
            return Err(Error::BadFormat);
        }
        if raw {
            bits.require(frames * count * width as usize)?;
            for frame in 0..frames {
                for plane in &mut self.planes[channel..channel + count] {
                    plane[frame] = bits.signed(width);
                }
            }
            return Ok(frames);
        }
        let mix_shift = bits.read(8) as u32;
        let mix_weight = bits.signed(8);
        if mix_shift >= 32 {
            return Err(Error::BadFormat);
        }
        let predictors: Vec<_> = (0..count).map(|_| Predictor::read(bits)).collect();
        if shift > 0 {
            bits.require(frames * count * shift as usize)?;
            for low in &mut self.low[..frames * count] {
                *low = bits.read(shift) as i32;
            }
        }
        for (index, predictor) in predictors.into_iter().enumerate() {
            residuals(
                bits,
                &mut self.residuals[..frames],
                width,
                self.multiplier * predictor.scale / 4,
                self.history,
                self.rice_limit,
            )?;
            predictor.restore(
                &mut self.residuals[..frames],
                &mut self.planes[channel + index][..frames],
                width,
            );
        }
        if count == 2 && mix_weight != 0 {
            let (left, right) = self.planes.split_at_mut(channel + 1);
            for (a, b) in left[channel][..frames].iter_mut().zip(&mut right[0]) {
                let sum = a
                    .wrapping_add(*b)
                    .wrapping_sub(mix_weight.wrapping_mul(*b) >> mix_shift);
                (*a, *b) = (sum, sum.wrapping_sub(*b));
            }
        }
        if shift > 0 {
            for (index, plane) in self.planes[channel..channel + count].iter_mut().enumerate() {
                for (sample, low) in plane[..frames]
                    .iter_mut()
                    .zip(self.low.iter().skip(index).step_by(count))
                {
                    *sample = (*sample << shift) | low;
                }
            }
        }
        Ok(frames)
    }
}

fn rice(bits: &mut Bits<'_>, order: u32, scale: u64, width: u32) -> u64 {
    let window = bits.window();
    let ones = window.leading_ones();
    if ones >= 9 {
        bits.skip((9 + width) as usize);
        return (window << 9) >> (64 - width);
    }
    let tail = (window << (ones + 1)).checked_shr(64 - order).unwrap_or(0);
    bits.skip((ones + if tail < 2 { order.max(1) } else { order + 1 }) as usize);
    u64::from(ones) * scale + tail.saturating_sub(1)
}

fn residuals(
    bits: &mut Bits<'_>,
    output: &mut [i32],
    width: u32,
    multiplier: u64,
    mut history: u64,
    limit: u32,
) -> Result<(), Error> {
    let mut index = 0;
    let mut was_zero = 0;
    while index < output.len() {
        bits.require(0)?;
        let order = ((history >> 9) + 3).ilog2().min(limit);
        let value = rice(bits, order, (1 << order) - 1, width);
        let folded = value + was_zero;
        output[index] = (folded >> 1) as i32 ^ -(folded as i32 & 1);
        index += 1;
        history = if value > 65535 {
            65535
        } else {
            multiplier * folded + history - ((multiplier * history) >> 9)
        };
        was_zero = 0;
        if history < 128 && index < output.len() {
            let order = history.leading_zeros() - 56 + ((history + 16) >> 6) as u32;
            let run = rice(bits, order, ((1 << order) - 1) & ((1 << limit) - 1), 16) as usize;
            if run > output.len() - index {
                return Err(Error::BadFormat);
            }
            output[index..index + run].fill(0);
            index += run;
            was_zero = u64::from(run < 65535);
            history = 0;
        }
    }
    bits.require(0)
}

struct Predictor {
    mode: u64,
    shift: u32,
    scale: u64,
    taps: Vec<i32>,
}

impl Predictor {
    fn read(bits: &mut Bits<'_>) -> Self {
        let mode = bits.read(4);
        let shift = bits.read(4) as u32;
        let scale = bits.read(3);
        let count = bits.read(5);
        let taps = (0..count).map(|_| bits.signed(16)).collect();
        Self {
            mode,
            shift,
            scale,
            taps,
        }
    }
    fn sum(values: &mut [i32], spare: u32) {
        for i in 1..values.len() {
            values[i] = (values[i].wrapping_add(values[i - 1]) << spare) >> spare;
        }
    }
    fn restore(mut self, residuals: &mut [i32], output: &mut [i32], width: u32) {
        let spare = 32 - width;
        if self.mode != 0 {
            Self::sum(residuals, spare);
        }
        let count = self.taps.len();
        if count == 0 || count == 31 {
            output.copy_from_slice(residuals);
            if count == 31 {
                Self::sum(output, spare);
            }
            return;
        }
        output[0] = residuals[0];
        for i in 1..(count + 1).min(output.len()) {
            output[i] = (residuals[i].wrapping_add(output[i - 1]) << spare) >> spare;
        }
        self.taps.reverse();
        match count {
            4 => self.follow::<4>(residuals, output, spare),
            5 => self.follow::<5>(residuals, output, spare),
            6 => self.follow::<6>(residuals, output, spare),
            8 => self.follow::<8>(residuals, output, spare),
            _ => self.follow::<0>(residuals, output, spare),
        }
    }

    fn follow<const N: usize>(&mut self, residuals: &[i32], output: &mut [i32], spare: u32) {
        let count = self.taps.len();
        let mut known = self.taps.first_chunk::<N>().copied().unwrap_or([0; N]);
        let taps = if N == count {
            &mut known[..]
        } else {
            &mut self.taps[..]
        };
        let half = (1i32 << self.shift) / 2;
        for i in count + 1..output.len().min(residuals.len()) {
            let (before, after) = output.split_at_mut(i);
            let Some((&base, recent)) = before[i - count - 1..].split_first() else {
                return;
            };
            let sum = taps.iter().zip(recent).fold(half, |sum, (tap, sample)| {
                sum.wrapping_add(tap.wrapping_mul(sample.wrapping_sub(base)))
            });
            let mut error = residuals[i];
            let value = error.wrapping_add(base).wrapping_add(sum >> self.shift);
            after[0] = (value << spare) >> spare;
            if error == 0 {
                continue;
            }
            let sign = error >> 31;
            let turn = |value: i32| (value ^ sign).wrapping_sub(sign);
            for ((tap, sample), place) in taps.iter_mut().zip(recent).zip(1i32..) {
                let delta = turn(base.wrapping_sub(*sample));
                *tap = i32::from(tap.wrapping_sub(delta.signum()) as i16);
                let size = turn(delta.wrapping_abs()) >> self.shift;
                error = error.wrapping_sub(place.wrapping_mul(size));
                if turn(error) <= 0 {
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn next(seed: &mut u64) -> u64 {
        *seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        *seed >> 33
    }

    fn plain(predictor: &mut Predictor, residuals: &[i32], output: &mut [i32], spare: u32) {
        let count = predictor.taps.len();
        output[0] = residuals[0];
        for i in 1..=count {
            output[i] = (residuals[i].wrapping_add(output[i - 1]) << spare) >> spare;
        }
        for i in count + 1..output.len() {
            let base = output[i - count - 1];
            let mut sum = (1i32 << predictor.shift) / 2;
            for (k, tap) in predictor.taps.iter().enumerate() {
                sum = sum.wrapping_add(tap.wrapping_mul(output[i - 1 - k].wrapping_sub(base)));
            }
            let mut error = residuals[i];
            let value = error
                .wrapping_add(base)
                .wrapping_add(sum >> predictor.shift);
            output[i] = (value << spare) >> spare;
            let sign = error.signum();
            for k in (0..count).rev() {
                if error.wrapping_mul(sign) <= 0 {
                    break;
                }
                let delta = base.wrapping_sub(output[i - 1 - k]);
                let step = delta.signum() * sign;
                predictor.taps[k] = i32::from(predictor.taps[k].wrapping_sub(step) as i16);
                let size = step.wrapping_mul(delta) >> predictor.shift;
                error = error.wrapping_sub(((count - k) as i32).wrapping_mul(size));
            }
        }
    }

    #[test]
    fn every_order_predicts_like_the_plain_loop() {
        let mut seed = 3;
        for round in 0..1200 {
            let count = 1 + round % 30;
            let width = [16, 17, 25, 32][round / 30 % 4];
            let small = next(&mut seed) as u32 % 28;
            let mut residuals: Vec<_> = (0..300)
                .map(|_| ((next(&mut seed) << 1) as i32) >> (32 - width).max(small))
                .collect();
            let taps: Vec<_> = (0..count).map(|_| next(&mut seed) as i32 >> 19).collect();
            let shift = next(&mut seed) as u32 % 16;
            let predictor = || Predictor {
                mode: 0,
                shift,
                scale: 0,
                taps: taps.clone(),
            };
            let (mut quick, mut slow) = (vec![0; 300], vec![0; 300]);
            plain(&mut predictor(), &residuals, &mut slow, 32 - width);
            predictor().restore(&mut residuals, &mut quick, width);
            assert_eq!(quick, slow, "{count} taps, width {width}, shift {shift}");
        }
    }

    fn packet(frames: usize, seed: &mut u64) -> Vec<u8> {
        let mut bits = Vec::new();
        let mut put = |value: u64, count: u32| {
            bits.extend((0..count).rev().map(|bit| (value >> bit & 1) as u8));
        };
        put(1, 3);
        put(0, 16);
        put(1, 1);
        put(0, 2);
        put(1, 1);
        put(frames as u64, 32);
        for _ in 0..frames * 2 {
            put(next(seed), 16);
        }
        put(7, 3);
        let byte = |bits: &[u8]| {
            bits.iter()
                .enumerate()
                .fold(0, |sum, (i, b)| sum | b << (7 - i))
        };
        bits.chunks(8).map(byte).collect()
    }

    #[test]
    fn packets_read_at_once_give_what_one_pass_gives() {
        let mut seed = 5;
        let mut cookie = [0; 24];
        cookie[2] = 1;
        (cookie[5], cookie[8], cookie[9]) = (16, 14, 2);
        let alac = Alac::new(&cookie).unwrap();
        let sizes = |short: usize| (0..60).map(move |at| if at == short { 100 } else { 256 });
        for (short, end, whole) in [
            (60, 60 * 256, true),
            (60, 60 * 256 - 90, true),
            (59, 60 * 256, true),
            (59, usize::MAX, true),
            (60, 41 * 256 + 3, true),
            (59, 1, true),
            (30, 60 * 256, false),
            (40, 41 * 256, false),
        ] {
            let packets: Vec<_> = sizes(short).map(|n| packet(n, &mut seed)).collect();
            let packets: Vec<_> = packets.iter().map(Vec::as_slice).collect();
            let mut planes = vec![Vec::new(); 2];
            let mut reader = alac.clone();
            for packet in &packets {
                reader.decode(packet, &mut planes).unwrap();
            }
            let frames = planes[0].len().min(end);
            let expected = [&planes[0][..frames], &planes[1][..frames]].concat();
            let found = alac.split(&packets, end, 1 << 20);
            assert_eq!(found.is_some(), whole, "{short} {end}");
            assert!(found.is_none_or(|found| found == (frames, expected)));
            assert_eq!(alac.split(&packets, end, frames - 1), None);
            let mut damaged = packets.clone();
            damaged[0] = &packets[0][..90];
            assert_eq!(alac.split(&damaged, end, 1 << 20), None);
        }
    }
}
