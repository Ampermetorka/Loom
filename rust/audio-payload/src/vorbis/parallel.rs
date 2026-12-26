use super::{Bits, Decoder};
use crate::Error;

const SHORTEST: usize = 32768;

impl Decoder {
    fn copy_packets(
        &mut self,
        packets: &[&[u8]],
        mut skip: usize,
        output: &mut [&mut [f32]],
    ) -> Result<(), Error> {
        let mut planes = vec![Vec::new(); output.len()];
        let mut written = 0;
        for packet in packets {
            for plane in &mut planes {
                plane.clear();
            }
            self.decode(packet, &mut planes)?;
            let n = planes[0].len();
            let silent = skip.min(n);
            skip -= silent;
            let count = (n - silent).min(output[0].len() - written);
            for (to, from) in output.iter_mut().zip(&planes) {
                to[written..written + count].copy_from_slice(&from[silent..silent + count]);
            }
            written += count;
            if written == output[0].len() {
                return Ok(());
            }
        }
        Err(Error::BadFormat)
    }

    fn places(&self, packets: &[&[u8]], skipped: usize, end: usize) -> Option<Vec<(usize, usize)>> {
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
        let count = cores.min((end - skipped) / SHORTEST).max(1);
        let mut places = vec![(0, 0)];
        let mut previous = 0;
        let mut position = 0usize;
        for (index, packet) in packets.iter().enumerate() {
            if places.len() == count {
                break;
            }
            let (long, _) = self.mode(&mut Bits::new(packet).ok()?).ok()?;
            let size = self.setup.sizes[usize::from(long)];
            if index > 0 {
                position = position.checked_add((previous + size) / 4)?;
            }
            let next = skipped + (end - skipped) / count * places.len();
            if (next..end).contains(&position) {
                places.push((index, position - skipped));
            }
            previous = size;
        }
        Some(places)
    }

    pub(super) fn decode_parallel(
        &self,
        packets: &[&[u8]],
        skipped: usize,
        end: usize,
    ) -> Option<Result<Vec<f32>, Error>> {
        let frames = end - skipped;
        let channels = self.spectra.len();
        let count = frames.checked_mul(channels)?;
        let bytes: usize = packets.iter().map(|packet| packet.len()).sum();
        if packets.len() < 64 || count > 1 << 22 && count / 256 > bytes {
            return None;
        }
        let places = self.places(packets, skipped, end)?;
        let mut samples = Vec::new();
        samples.try_reserve_exact(count).ok()?;
        samples.resize(count, 0.0);
        let mut parts = places.iter().map(|_| Vec::new()).collect::<Vec<_>>();
        for mut plane in samples.chunks_exact_mut(frames) {
            for (index, (part, &(_, start))) in parts.iter_mut().zip(&places).enumerate() {
                let next = places.get(index + 1).map_or(frames, |place| place.1);
                let (own, rest) = plane.split_at_mut(next - start);
                part.push(own);
                plane = rest;
            }
        }
        let read = |index: usize, mut output: Vec<&mut [f32]>| {
            let last = places
                .get(index + 1)
                .map_or(packets.len(), |place| place.0 + 1);
            let mut decoder = Decoder::from_setup(self.setup.clone(), channels)?;
            let skip = if index == 0 { skipped } else { 0 };
            decoder.copy_packets(&packets[places[index].0..last], skip, &mut output)
        };
        let done = std::thread::scope(|scope| {
            let mut parts = parts.into_iter().enumerate();
            let (_, first) = parts.next()?;
            let read = &read;
            let others: Vec<_> = parts
                .map(|(index, part)| {
                    std::thread::Builder::new().spawn_scoped(scope, move || read(index, part))
                })
                .collect();
            let mut done = read(0, first);
            for other in others {
                done = done.and(other.ok()?.join().ok()?);
            }
            Some(done)
        })?;
        Some(
            done.and_then(|()| crate::track::clip(&mut samples))
                .map(|()| samples),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_read_at_once_give_what_one_pass_gives() {
        let bytes = include_bytes!("../../tests/fixtures/joint.ogg");
        let file = crate::vorbis::ogg::File::parse(bytes).unwrap();
        let packet = |i: usize| &file.bytes[file.packets[i].clone()];
        let mut header = Bits::new(&packet(0)[28..29]).unwrap();
        let sizes = [1 << header.read(4), 1 << header.read(4)];
        let decoder = Decoder::new(2, sizes, packet(2)).unwrap();
        let mut seed = 1u32;
        let mut next = |count: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as usize % count
        };
        let packets: Vec<_> = (0..900)
            .map(|index| {
                let packet = packet(3 + next(file.packets.len() - 3));
                let length = if index % 9 == 0 {
                    1 + next(packet.len())
                } else {
                    packet.len()
                };
                &packet[..length]
            })
            .collect();
        let mut planes = vec![Vec::new(); 2];
        let mut reader = Decoder::from_setup(decoder.setup.clone(), 2).unwrap();
        for packet in &packets {
            reader.decode(packet, &mut planes).unwrap();
        }
        let count = planes[0].len();
        assert!(count > 4 * SHORTEST);
        for (skipped, end) in [(0, count), (700, count - 90), (90_000, count), (5, 9000)] {
            let expected = [&planes[0][skipped..end], &planes[1][skipped..end]].concat();
            let found = decoder.decode_parallel(&packets, skipped, end);
            assert!(found == Some(Ok(expected)), "{skipped} {end}");
        }
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
        assert_eq!(decoder.places(&packets, 0, count).unwrap().len(), cores);
        for place in [0, 300, 899] {
            let mut damaged = packets.clone();
            damaged[place] = &[1];
            let found = decoder.decode_parallel(&damaged, 0, count);
            assert!(!matches!(found, Some(Ok(_))));
        }
    }
}
