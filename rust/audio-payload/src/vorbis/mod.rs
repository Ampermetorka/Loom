mod book;
mod floor;
mod ogg;
mod parallel;
use std::sync::Arc;
mod residue;
use crate::{
    Error, Limits, Payload, Sound,
    sound::{Reader, slices},
    transform::Transform,
};
use book::{Bits, Book, width};
use floor::{Floor, Shape};
use residue::Residue;

fn open(packet: &[u8], kind: u8) -> Result<Bits<'_>, Error> {
    if packet.len() < 7 || packet[0] != kind || &packet[1..7] != b"vorbis" {
        return Err(Error::BadFormat);
    }
    Bits::new(&packet[7..])
}
struct Mapping {
    couples: Vec<(usize, usize)>,
    floors: Vec<usize>,
    groups: Vec<(Vec<usize>, usize)>,
}
impl Mapping {
    fn new(
        b: &mut Bits<'_>,
        channels: usize,
        floors: usize,
        residues: usize,
    ) -> Result<Self, Error> {
        if b.read(16) != 0 {
            return Err(Error::BadFormat);
        }
        let groups = if b.flag() { b.read(4) + 1 } else { 1 };
        let count = if b.flag() { b.read(8) + 1 } else { 0 };
        let w = width(channels - 1);
        let couples: Vec<_> = (0..count).map(|_| (b.read(w), b.read(w))).collect();
        if count > 8
            || couples
                .iter()
                .any(|&(a, c)| a == c || a >= channels || c >= channels)
            || b.read(2) != 0
        {
            return Err(Error::BadFormat);
        }
        let owners: Vec<_> = (0..channels)
            .map(|_| if groups > 1 { b.read(4) } else { 0 })
            .collect();
        let parts: Vec<_> = (0..groups)
            .map(|_| {
                b.skip(8);
                (b.read(8), b.read(8))
            })
            .collect();
        if owners.iter().any(|&o| o >= groups)
            || parts.iter().any(|&(f, r)| f >= floors || r >= residues)
            || !b.has(0)
        {
            return Err(Error::BadFormat);
        }
        Ok(Self {
            couples,
            floors: owners.iter().map(|&i| parts[i].0).collect(),
            groups: parts
                .iter()
                .enumerate()
                .map(|(i, p)| ((0..channels).filter(|&c| owners[c] == i).collect(), p.1))
                .collect(),
        })
    }
}
struct Setup {
    sizes: [usize; 2],
    books: Vec<Book>,
    floors: Vec<Floor>,
    residues: Vec<Residue>,
    mappings: Vec<Mapping>,
    modes: Vec<(bool, usize)>,
    windows: [Vec<f32>; 2],
}
struct Decoder {
    setup: Arc<Setup>,
    transforms: [Transform; 2],
    spectra: Vec<Vec<f32>>,
    tails: Vec<Vec<f32>>,
    wave: Vec<f32>,
    shapes: Vec<Option<Shape>>,
    heard: Vec<bool>,
    residue_scratch: residue::Scratch,
}
impl Decoder {
    fn new(channels: usize, sizes: [usize; 2], setup: &[u8]) -> Result<Self, Error> {
        let mut b = open(setup, 5)?;
        let mut room = (1 << 20, 1 << 22);
        let books = (0..b.read(8) + 1)
            .map(|_| Book::new(&mut b, &mut room))
            .collect::<Result<Vec<_>, _>>()?;
        for _ in 0..b.read(6) + 1 {
            if b.read(16) != 0 {
                return Err(Error::BadFormat);
            }
        }
        let floors = (0..b.read(6) + 1)
            .map(|_| Floor::new(&mut b, &books, sizes))
            .collect::<Result<Vec<_>, _>>()?;
        let residues = (0..b.read(6) + 1)
            .map(|_| Residue::new(&mut b, &books))
            .collect::<Result<Vec<_>, _>>()?;
        let mappings = (0..b.read(6) + 1)
            .map(|_| Mapping::new(&mut b, channels, floors.len(), residues.len()))
            .collect::<Result<Vec<_>, _>>()?;
        let modes = (0..b.read(6) + 1)
            .map(|_| {
                let long = b.flag();
                let plain = b.read(32) == 0;
                let map = b.read(8);
                if !plain || map >= mappings.len() {
                    return Err(Error::BadFormat);
                }
                Ok((long, map))
            })
            .collect::<Result<Vec<_>, _>>()?;
        if !b.flag() || !b.has(0) {
            return Err(Error::BadFormat);
        }
        let windows = sizes.map(|size| {
            (0..size / 2)
                .map(|i| {
                    let turn = (std::f64::consts::PI * (i as f64 + 0.5) / size as f64).sin();
                    (std::f64::consts::PI / 2.0 * turn * turn).sin() as f32
                })
                .collect()
        });
        Self::from_setup(
            Arc::new(Setup {
                sizes,
                books,
                floors,
                residues,
                mappings,
                modes,
                windows,
            }),
            channels,
        )
    }
    fn from_setup(setup: Arc<Setup>, channels: usize) -> Result<Self, Error> {
        let sizes = setup.sizes;
        let transforms = [
            Transform::new(sizes[0] / 2, 1.0).ok_or(Error::BadFormat)?,
            Transform::new(sizes[1] / 2, 1.0).ok_or(Error::BadFormat)?,
        ];
        Ok(Self {
            setup,
            transforms,
            spectra: vec![vec![0.0; sizes[1] / 2]; channels],
            tails: vec![Vec::new(); channels],
            wave: vec![0.0; sizes[1]],
            shapes: (0..channels).map(|_| None).collect(),
            heard: vec![false; channels],
            residue_scratch: residue::Scratch::default(),
        })
    }
    fn mode(&self, b: &mut Bits<'_>) -> Result<(bool, usize), Error> {
        let audio = !b.flag();
        let index = b.read(width(self.setup.modes.len() - 1));
        if !audio || !b.has(0) {
            return Err(Error::BadFormat);
        }
        self.setup.modes.get(index).copied().ok_or(Error::BadFormat)
    }
    fn decode(&mut self, p: &[u8], planes: &mut [Vec<f32>]) -> Result<(), Error> {
        let mut b = Bits::new(p)?;
        let (long, map) = self.mode(&mut b)?;
        let kind = usize::from(long);
        let count = self.setup.sizes[kind] / 2;
        if long {
            b.skip(2);
        }
        let map = &self.setup.mappings[map];
        let heard = &mut self.heard;
        let mut silent_pair = true;
        for (i, &f) in map.floors.iter().enumerate() {
            let previous = self.shapes[i].take();
            silent_pair &= previous.is_none();
            self.shapes[i] = self.setup.floors[f].decode(&mut b, &self.setup.books, previous);
            heard[i] = self.shapes[i].is_some();
            silent_pair &= !heard[i];
        }
        if silent_pair {
            for (tail, plane) in self.tails.iter_mut().zip(planes) {
                if !tail.is_empty() {
                    let frames = (tail.len() + count) / 2;
                    plane
                        .try_reserve(frames)
                        .map_err(|_| Error::LimitExceeded)?;
                    plane.resize(plane.len() + frames, 0.0);
                }
                tail.resize(count, 0.0);
            }
            return Ok(());
        }
        for &(a, c) in &map.couples {
            if heard[a] || heard[c] {
                heard[a] = true;
                heard[c] = true;
            }
        }
        for (s, &h) in self.spectra.iter_mut().zip(heard.iter()) {
            if h {
                s[..count].fill(0.0);
            }
        }
        for (chs, r) in &map.groups {
            self.setup.residues[*r].decode(
                &mut b,
                &self.setup.books,
                &mut self.spectra,
                chs,
                heard,
                count,
                &mut self.residue_scratch,
            );
        }
        for &(a, c) in map.couples.iter().rev() {
            if heard[a] || heard[c] {
                let pair = self.spectra.get_disjoint_mut([a, c]);
                let [first, second] = pair.map_err(|_| Error::BadFormat)?;
                for (first, second) in first[..count].iter_mut().zip(&mut second[..count]) {
                    let (x, y) = (*first, *second);
                    let other = if (x > 0.0) == (y > 0.0) { x - y } else { x + y };
                    (*first, *second) = if y > 0.0 { (x, other) } else { (other, x) };
                }
            }
        }
        for (i, plane) in planes.iter_mut().enumerate() {
            if let Some(shape) = &self.shapes[i] {
                self.setup.floors[map.floors[i]].apply(shape, &mut self.spectra[i][..count]);
                self.transforms[kind]
                    .inverse(&self.spectra[i], &mut self.wave)
                    .ok_or(Error::BadFormat)?;
            } else {
                self.wave[..2 * count].fill(0.0);
            }
            let tail = &mut self.tails[i];
            let last = tail.len();
            if last > 0 {
                let shared = count.min(last);
                let before = (last - shared) / 2;
                let skipped = (count - shared) / 2;
                let rise = &self.setup.windows[usize::from(shared != self.setup.sizes[0] / 2)];
                plane
                    .try_reserve((last + count) / 2)
                    .map_err(|_| Error::LimitExceeded)?;
                plane.extend_from_slice(&tail[..before]);
                plane.extend(
                    tail[before..before + shared]
                        .iter()
                        .zip(rise.iter().rev())
                        .zip(self.wave[skipped..skipped + shared].iter().zip(rise))
                        .map(|((&old, &fall), (&new, &gain))| old * fall + new * gain),
                );
                plane.extend_from_slice(&self.wave[skipped + shared..count]);
            }
            tail.clear();
            tail.extend_from_slice(&self.wave[count..2 * count]);
        }
        Ok(())
    }
}
pub fn decode_ogg(input: &[u8], limits: Limits) -> Result<Payload, Error> {
    open_ogg(input, limits)?.payload(input)
}

pub(crate) fn open_ogg(input: &[u8], limits: Limits) -> Result<Sound, Error> {
    if !i64::try_from(input.len()).is_ok_and(|n| n <= limits.max_file_bytes) {
        return Err(Error::LimitExceeded);
    }
    if !input.starts_with(b"OggS") {
        return Err(Error::BadMagic);
    }
    let file = ogg::File::parse(input)?;
    if file.packets.len() <= 3 {
        return Err(Error::Truncated);
    }
    let packet = |i: usize| &file.bytes[file.packets[i].clone()];
    let mut header = open(packet(0), 1)?;
    if header.read(32) != 0 {
        return Err(Error::UnsupportedVersion);
    }
    let channels = header.read(8);
    let rate = header.read(32) as u32;
    header.skip(96);
    let sizes = [1 << header.read(4), 1 << header.read(4)];
    if channels == 0
        || rate == 0
        || sizes[0] < 64
        || sizes[0] > sizes[1]
        || sizes[1] > 8192
        || !header.flag()
    {
        return Err(Error::BadFormat);
    }
    open(packet(1), 3)?;
    let decoder = Decoder::new(channels, sizes, packet(2))?;
    let longest = limits.max_frames(i64::from(rate));
    let mut marks = file.marks.iter().filter(|m| m.packets > 3);
    let first = marks.next();
    let final_mark = marks.last().or(first);
    let (mut last, mut count, mut start) = (0i64, 0i64, 0i64);
    for i in 3..file.packets.len() {
        let (long, _) = decoder.mode(&mut Bits::new(packet(i))?)?;
        let size = sizes[usize::from(long)] as i64;
        if last != 0 {
            count = count
                .checked_add((last + size) / 4)
                .ok_or(Error::LimitExceeded)?;
        }
        last = size;
        if count / 2 > longest {
            return Err(Error::LimitExceeded);
        }
        if let Some(m) = first.filter(|m| m.packets == i + 1 && !m.last) {
            start = m.granule - count;
        }
    }
    let mut skipped = 0;
    let mut end = count;
    if let Some(m) = final_mark.filter(|m| m.granule < 1 << 48) {
        skipped = (-start).max(0);
        if m.last {
            end = count.min(skipped + m.granule - start.max(0));
        }
    }
    if !limits.allows_format(i64::from(rate), channels) || end <= skipped {
        return Err(Error::BadFormat);
    }
    let longest = longest
        .max(0)
        .min(limits.max_payload_bytes.saturating_sub(16).max(0) / 4 / channels as i64);
    if end - skipped > longest {
        return Err(Error::LimitExceeded);
    }
    if skipped > longest {
        return Err(Error::LimitExceeded);
    }
    let frames = usize::try_from(end - skipped).map_err(|_| Error::LimitExceeded)?;
    let track = Track {
        file,
        decoder,
        rate,
        skipped: skipped as usize,
        end: end as usize,
        limits,
    };
    if track.is_likely(frames) {
        Ok(Sound::new(rate.into(), channels, frames, track))
    } else {
        track.whole(input).map(Sound::ready)
    }
}

struct Track {
    file: ogg::File,
    decoder: Decoder,
    rate: u32,
    skipped: usize,
    end: usize,
    limits: Limits,
}

impl Track {
    fn is_likely(&self, frames: usize) -> bool {
        let count = frames.saturating_mul(self.decoder.spectra.len());
        let bytes: usize = self.file.packets[3..].iter().map(|place| place.len()).sum();
        count <= 1 << 22 || count / 256 <= bytes
    }
}

impl Reader for Track {
    fn fill(&self, _: &[u8], samples: &mut [f32]) -> Option<()> {
        let packets = slices(&self.file.bytes, &self.file.packets[3..])?;
        self.decoder.fill(&packets, self.skipped, self.end, samples)
    }

    fn whole(&self, _: &[u8]) -> Result<Payload, Error> {
        let channels = self.decoder.spectra.len();
        let mut decoder = Decoder::from_setup(self.decoder.setup.clone(), channels)?;
        crate::track::decode(
            self.rate,
            channels,
            slices(&self.file.bytes, &self.file.packets[3..]).ok_or(Error::BadFormat)?,
            self.decoder.setup.sizes[1] / 2,
            self.skipped,
            self.end,
            self.file.bytes.len(),
            self.limits,
            |p, planes| decoder.decode(p, planes),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silent_floors_keep_the_overlap_and_the_previous_block_size() {
        let bytes = include_bytes!("../../tests/fixtures/joint.ogg");
        let file = ogg::File::parse(bytes).unwrap();
        let packet = |i: usize| &file.bytes[file.packets[i].clone()];
        let mut header = Bits::new(&packet(0)[28..29]).unwrap();
        let sizes = [1 << header.read(4), 1 << header.read(4)];
        let mut reader = Decoder::new(2, sizes, packet(2)).unwrap();
        let mut planes = vec![Vec::new(); 2];
        reader.decode(packet(3), &mut planes).unwrap();
        assert!(planes.iter().all(Vec::is_empty));
        reader.decode(&[0], &mut planes).unwrap();
        let overlap = sizes[0] / 2;
        assert!(planes.iter().all(|p| p.len() == overlap));
        assert!(planes.iter().flatten().any(|&v| v != 0.0));
        reader.decode(&[2], &mut planes).unwrap();
        reader.decode(&[0], &mut planes).unwrap();
        let end = overlap + (sizes[0] + sizes[1]) / 2;
        for plane in &planes {
            assert_eq!(plane.len(), end);
            assert!(plane[overlap..].iter().all(|v| v.to_bits() == 0));
        }
        reader.decode(packet(3), &mut planes).unwrap();
        assert!(planes.iter().any(|p| p[end..].iter().any(|&v| v != 0.0)));
    }
}
