use super::{Decoder, File};
use crate::{Limits, track::cores};

const SHORTEST: usize = 64;

impl File {
    fn part(
        &self,
        input: &[u8],
        from: usize,
        mut hidden: usize,
        output: &mut [&mut [f32]],
    ) -> Option<()> {
        let packet = |index: usize| {
            Some((
                input.get(self.packets.get(index)?.clone())?,
                self.packets[index].start,
            ))
        };
        let mut decoder = Decoder::new(self.header, self.channels);
        let warm = from.saturating_sub(2);
        let mut first = warm;
        let mut known = 0;
        while first > 0 && known < 512 {
            first -= 1;
            let side = 6 + self.header.side().max(32);
            known += self.packets[first].len().saturating_sub(side);
        }
        for index in first..warm {
            let (bytes, offset) = packet(index)?;
            decoder.pass(bytes, offset);
        }
        let frames = self.header.granules() * 576;
        let count = output.first()?.len();
        let mut planes = vec![Vec::with_capacity(frames); self.channels];
        let mut written = 0;
        let mut index = warm;
        while written < count {
            let (bytes, offset) = packet(index)?;
            for plane in &mut planes {
                plane.clear();
            }
            decoder.decode(bytes, offset, &mut planes).ok()?;
            if planes[0].len() != frames || from > 0 && decoder.lost {
                return None;
            }
            index += 1;
            if index <= from {
                continue;
            }
            let silent = hidden.min(frames);
            hidden -= silent;
            let length = (frames - silent).min(count - written);
            for (to, plane) in output.iter_mut().zip(&planes) {
                let to = &mut to[written..written + length];
                to.copy_from_slice(&plane[silent..silent + length]);
                crate::track::clip(to).ok()?;
            }
            written += length;
        }
        Some(())
    }

    pub(super) fn plan(&self, input: &[u8], limits: Limits) -> Option<usize> {
        let rate = i64::from(self.header.rate());
        let step = self.header.granules() * 576;
        let needed = self.end.div_ceil(step).min(self.packets.len());
        let frames = self.end.min(needed * step).checked_sub(self.skipped)?;
        let count = frames.checked_mul(self.channels)?;
        let longest = limits
            .max_frames(rate)
            .min(limits.max_payload_bytes.saturating_sub(16).max(0) / 4 / self.channels as i64);
        if frames == 0
            || !limits.allows_format(rate, self.channels)
            || self.skipped.max(frames) as i64 > longest
            || count / 256 > input.len()
        {
            return None;
        }
        let share = needed.div_ceil(cores()).max(SHORTEST);
        (self.skipped < share * step).then_some(frames)
    }

    pub(super) fn fill(&self, input: &[u8], samples: &mut [f32]) -> Option<()> {
        let frames = samples.len() / self.channels;
        let step = self.header.granules() * 576;
        let needed = self.skipped.checked_add(frames)?.div_ceil(step);
        let share = needed.div_ceil(cores()).max(SHORTEST);
        let starts: Vec<_> = (0..needed).step_by(share).collect();
        let mut parts: Vec<_> = starts.iter().map(|_| Vec::new()).collect();
        for mut plane in samples.chunks_exact_mut(frames) {
            for (part, start) in parts.iter_mut().zip(&starts) {
                let place = |index: usize| (index * step).saturating_sub(self.skipped);
                let length = place(start + share) - place(*start);
                let (own, rest) = plane.split_at_mut(length.min(plane.len()));
                part.push(own);
                plane = rest;
            }
        }
        std::thread::scope(|scope| {
            let mut parts = starts.into_iter().zip(parts).map(|(from, mut output)| {
                let hidden = self.skipped.saturating_sub(from * step);
                move || self.part(input, from, hidden, &mut output)
            });
            let mut first = parts.next()?;
            let others: Vec<_> = parts
                .map(|part| std::thread::Builder::new().spawn_scoped(scope, part))
                .collect();
            let mut done = first();
            for other in others {
                done = done.and(other.ok()?.join().ok()?);
            }
            done
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_read_at_once_give_what_one_pass_gives() {
        let sound = include_bytes!("../../tests/fixtures/joint.mp3");
        let file = File::new(sound).unwrap();
        let mut seed = 3u32;
        let mut next = |count: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as usize % count
        };
        let mut bytes = Vec::new();
        for _ in 0..270 {
            bytes.extend_from_slice(&sound[file.packets[next(file.packets.len())].clone()]);
        }
        let mut same = 0;
        for round in 0..7 {
            let mut bytes = bytes.clone();
            if round > 0 {
                let place = next(bytes.len() - 900);
                match round % 3 {
                    0 => bytes[place] ^= 1 << next(8),
                    1 => drop(bytes.drain(place..place + 1 + next(800))),
                    _ => bytes.truncate(place + 800),
                }
            }
            let mut file = File::new(&bytes).unwrap();
            file.skipped = next(2000);
            let total = file.packets.len() * file.header.granules() * 576;
            file.end = if round % 2 == 0 {
                usize::MAX
            } else {
                total - next(3000)
            };
            let mut decoder = Decoder::new(file.header, file.channels);
            let mut planes = vec![Vec::new(); file.channels];
            let read = file.packets.iter().try_for_each(|range| {
                decoder.decode(&bytes[range.clone()], range.start, &mut planes)
            });
            let Some(frames) = file.plan(&bytes, Limits::STANDARD) else {
                continue;
            };
            let mut samples = vec![7.0; frames * file.channels];
            if file.fill(&bytes, &mut samples).is_none() {
                continue;
            }
            assert_eq!(read, Ok(()));
            let end = file.end.min(total);
            assert_eq!(frames, end - file.skipped);
            let expected = planes.iter().flat_map(|plane| &plane[file.skipped..end]);
            assert!(samples.iter().eq(expected), "round {round}");
            same += 1;
        }
        assert!(same >= 3, "{same}");
    }
}
