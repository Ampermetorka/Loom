mod file;
mod parallel;
mod synthesis;
mod tables;
use crate::{
    Error, Limits, Payload, Sound,
    bits::Bits,
    sound::{Reader, slices},
};
use file::{File, Header};
use std::sync::LazyLock;
use synthesis::Synth;

struct Book {
    quick: [u16; 512],
    starts: Vec<usize>,
    entries: Vec<u16>,
}
static BOOKS: LazyLock<[Book; 16]> = LazyLock::new(|| {
    tables::CODES.map(|text| {
        let mut quick = [0; 512];
        let mut starts = Vec::new();
        let mut entries = Vec::new();
        let mut next = 0;
        for code in text.as_bytes().chunks_exact(3) {
            let hex = |b: u8| if b < b'a' { b - b'0' } else { b - 87 };
            let len = usize::from(code[0] - b'a');
            let value = (u16::from((hex(code[1]) << 4) | hex(code[2])) << 5) | len as u16;
            if len <= 9 {
                let at = next >> 10;
                quick[at..at + (1 << (9 - len))].fill(value);
            }
            starts.push(next);
            entries.push(value);
            next += 1 << (19 - len);
        }
        Book {
            quick,
            starts,
            entries,
        }
    })
});
impl Book {
    fn read(&self, b: &mut Bits<'_>) -> usize {
        let w = b.window();
        let mut entry = self.quick[(w >> 55) as usize];
        if entry == 0 {
            let i = self
                .starts
                .partition_point(|&n| n <= (w >> 45) as usize)
                .saturating_sub(1);
            entry = self.entries[i];
        }
        b.skip((entry & 31) as usize);
        (entry >> 5) as usize
    }
}
#[derive(Clone, Copy, Default)]
struct Granule {
    length: usize,
    pairs: usize,
    gain: i32,
    code: usize,
    kind: usize,
    mixed: bool,
    books: [usize; 3],
    softer: [usize; 3],
    ends: [usize; 2],
    raised: bool,
    step: i32,
    quads: bool,
}
impl Granule {
    fn new(b: &mut Bits<'_>, h: Header, offsets: &[usize]) -> Self {
        let mut g = Self {
            length: b.read(12) as usize,
            pairs: (b.read(9) as usize).min(288),
            gain: b.read(8) as i32,
            code: b.read(if h.version == 0 { 4 } else { 9 }) as usize,
            ..Self::default()
        };
        if b.read(1) != 0 {
            g.kind = b.read(2) as usize;
            g.mixed = b.read(1) != 0;
            g.books[0] = b.read(5) as usize;
            g.books[1] = b.read(5) as usize;
            g.softer = std::array::from_fn(|_| b.read(3) as usize);
            g.ends = [
                (if g.kind == 2 || h.version == 0 {
                    36
                } else {
                    54
                }) * (if h.place() == 8 { 2 } else { 1 }),
                576,
            ];
        } else {
            g.books = std::array::from_fn(|_| b.read(5) as usize);
            let first = b.read(4) as usize + 1;
            let second = first + b.read(3) as usize + 1;
            g.ends = [offsets[first.min(22)], offsets[second.min(22)]];
        }
        g.raised = h.version == 0 && b.read(1) != 0;
        g.step = if b.read(1) != 0 { 4 } else { 2 };
        g.quads = b.read(1) != 0;
        g
    }
    fn shape(self) -> usize {
        if self.kind != 2 {
            0
        } else if self.mixed {
            2
        } else {
            1
        }
    }
}
#[derive(Clone, Copy)]
struct Band {
    start: usize,
    width: usize,
    window: Option<usize>,
    factor: usize,
    position: usize,
}
fn layout(place: usize, shape: usize) -> Vec<Band> {
    let count = match shape {
        0 => 22,
        1 => 0,
        _ if place < 3 => 8,
        _ => 6,
    };
    let mut bands = Vec::new();
    let mut start = 0;
    for i in 0..count {
        let width = tables::LONG[place][i];
        bands.push(Band {
            start,
            width,
            window: None,
            factor: i,
            position: start,
        });
        start += width;
    }
    if shape > 0 {
        for i in if shape == 2 { 3..13 } else { 0..13 } {
            let pos = start;
            let width = tables::SHORT[place][i];
            for w in 0..3 {
                bands.push(Band {
                    start,
                    width,
                    window: Some(w),
                    factor: bands.len(),
                    position: pos + w,
                });
                start += width;
            }
        }
    }
    bands
}
fn parts(code: usize, intensity: bool, shape: usize) -> [(usize, usize); 4] {
    let adjusted = if intensity { (code >> 1) + 512 } else { code };
    let (table, w) = match adjusted {
        0..400 => (
            0,
            [(code >> 4) / 5, (code >> 4) % 5, (code >> 2) & 3, code & 3],
        ),
        400..500 => {
            let x = (code - 400) >> 2;
            (1, [x / 5, x % 5, code & 3, 0])
        }
        500..512 => (2, [(code - 500) / 3, (code - 500) % 3, 0, 0]),
        512..692 => {
            let x = code >> 1;
            (3, [x / 36, (x % 36) / 6, x % 6, 0])
        }
        692..756 => {
            let x = (code >> 1) - 180;
            (4, [x >> 4, (x >> 2) & 3, x & 3, 0])
        }
        _ => {
            let x = (code >> 1) - 244;
            (5, [x / 3, x % 3, 0, 0])
        }
    };
    std::array::from_fn(|i| (tables::COUNTS[table][shape][i], w[i]))
}
static POWERS: LazyLock<Vec<f32>> = LazyLock::new(|| {
    (0..8207)
        .map(|n| (n as f64).powf(4.0 / 3.0) as f32)
        .collect()
});
static GAINS: LazyLock<[f32; 446]> =
    LazyLock::new(|| std::array::from_fn(|i| 2.0f64.powf((i as f64 - 400.0) / 4.0) as f32));
static TURNS: LazyLock<[(f32, f32); 8]> = LazyLock::new(|| {
    [
        -0.6f64, -0.535, -0.33, -0.185, -0.095, -0.041, -0.0142, -0.0037,
    ]
    .map(|v| {
        let l = (1.0 + v * v).sqrt();
        ((1.0 / l) as f32, (v / l) as f32)
    })
});
struct Channel {
    factors: [usize; 39],
    limits: [usize; 39],
    values: [i32; 576],
    spectrum: [f32; 576],
    used: usize,
    tail_granules: u8,
    synth: Synth,
}
impl Default for Channel {
    fn default() -> Self {
        Self {
            factors: [0; 39],
            limits: [0; 39],
            values: [0; 576],
            spectrum: [0.0; 576],
            used: 0,
            tail_granules: 0,
            synth: Synth::default(),
        }
    }
}
impl Channel {
    fn read(
        &mut self,
        b: &mut Bits<'_>,
        g: Granule,
        end: usize,
        frame: Header,
        kept: usize,
        intensity: bool,
        bands: &[Band],
    ) -> Result<(), Error> {
        let books = &*BOOKS;
        let gains = &*GAINS;
        let powers = &*POWERS;
        if frame.version == 0 {
            let (f, s) = tables::LENGTHS[g.code];
            if g.kind == 2 {
                let border = if g.mixed { 17 } else { 18 };
                for i in 0..border + 18 {
                    self.factors[i] = b.read((if i < border { f } else { s }) as u32) as usize;
                }
                self.factors[border + 18..].fill(0);
            } else {
                for (k, range, w) in [(3, 0..6, f), (2, 6..11, f), (1, 11..16, s), (0, 16..21, s)] {
                    if (kept >> k) & 1 == 0 {
                        for i in range {
                            self.factors[i] = b.read(w as u32) as usize;
                        }
                    }
                }
                self.factors[21] = 0;
            }
            self.limits.fill(7);
        } else {
            let mut band = 0;
            for (count, w) in parts(g.code, intensity, g.shape()) {
                let limit = if w > 0 { (1 << w) - 1 } else { 64 };
                for _ in 0..count {
                    self.factors[band] = b.read(w as u32) as usize;
                    self.limits[band] = limit;
                    band += 1;
                }
            }
            self.factors[band..].fill(0);
            self.limits[band..].fill(64);
        }
        let mut line = 0;
        for reg in 0..3 {
            let stop = g.ends.get(reg).copied().unwrap_or(576).min(g.pairs * 2);
            let name = g.books[reg];
            let book = if name < 16 {
                [0, 1, 2, 3, 0, 4, 5, 6, 7, 8, 9, 10, 11, 12, 0, 13][name]
            } else if name < 24 {
                14
            } else {
                15
            };
            if book == 0 {
                while line < stop {
                    self.values[line] = 0;
                    line += 1;
                }
                continue;
            }
            let extra = if name < 16 {
                0
            } else {
                [1, 2, 3, 4, 6, 8, 10, 13, 4, 5, 6, 7, 8, 9, 11, 13][name - 16]
            };
            while line < stop && b.position < end {
                let n = books[book].read(b);
                for v in [n >> 4, n & 15] {
                    let v = if v == 15 {
                        v + b.read(extra) as usize
                    } else {
                        v
                    } as i32;
                    self.values[line] = if v != 0 && b.read(1) != 0 { -v } else { v };
                    line += 1;
                }
            }
        }
        while line <= 572 && b.position < end {
            let n = if g.quads {
                15 - b.read(4) as usize
            } else {
                books[0].read(b)
            };
            for i in 0..4 {
                self.values[line + i] = if n >> (3 - i) & 1 == 0 {
                    0
                } else if b.read(1) != 0 {
                    -1
                } else {
                    1
                };
            }
            if b.position > end {
                break;
            }
            line += 4;
        }
        self.used = line;
        self.spectrum.fill(0.0);
        for band in bands.iter().filter(|v| v.start < line) {
            let mut gain = g.gain - 210 - g.step * self.factors[band.factor] as i32;
            if let Some(w) = band.window {
                gain -= 8 * g.softer[w] as i32;
            } else if if frame.version == 0 {
                g.raised
            } else {
                g.code >= 500 && !intensity
            } {
                gain -= g.step * tables::RAISED[band.factor] as i32;
            }
            let scale = *gains.get((gain + 400) as usize).ok_or(Error::BadFormat)?;
            for i in band.start..(band.start + band.width).min(line) {
                let v = self.values[i];
                if v != 0 {
                    let power = powers[v.unsigned_abs() as usize];
                    self.spectrum[i] = (if v < 0 { -power } else { power }) * scale;
                }
            }
        }
        Ok(())
    }
    fn render(&mut self, g: Granule, bands: &[Band], out: &mut Vec<f32>) {
        if self.used != 0 {
            self.tail_granules = 2;
        } else if self.tail_granules != 0 {
            self.tail_granules -= 1;
        } else {
            out.resize(out.len() + 576, 0.0);
            return;
        }
        let mut ordered = [0.0; 576];
        if g.kind == 2 {
            for band in bands.iter().filter(|b| b.start < self.used) {
                for i in 0..band.width {
                    let place = if band.window.is_some() {
                        band.position + 3 * i
                    } else {
                        band.start + i
                    };
                    ordered[place] = self.spectrum[band.start + i];
                }
            }
        } else {
            ordered.copy_from_slice(&self.spectrum);
        }
        let last = if g.kind != 2 {
            31.min(self.used / 18 + 1)
        } else if g.mixed {
            1
        } else {
            0
        };
        for border in 1..=last {
            for (i, &(near, far)) in TURNS.iter().enumerate() {
                let a = 18 * border - 1 - i;
                let b = 18 * border + i;
                let lo = ordered[a];
                let hi = ordered[b];
                ordered[a] = lo * near - hi * far;
                ordered[b] = hi * near + lo * far;
            }
        }
        self.synth.render(&ordered, g.kind, g.mixed, out);
    }
}
struct Decoder {
    header: Header,
    offsets: Vec<usize>,
    layouts: [Vec<Band>; 3],
    channels: Vec<Channel>,
    store: Vec<u8>,
    next: usize,
    start: usize,
    lost: bool,
}
impl Decoder {
    fn new(h: Header, n: usize) -> Self {
        let mut offsets = vec![0];
        for w in tables::LONG[h.place()] {
            offsets.push(offsets.last().copied().unwrap_or(0) + w);
        }
        Self {
            header: h,
            offsets,
            layouts: std::array::from_fn(|i| layout(h.place(), i)),
            channels: (0..n).map(|_| Channel::default()).collect(),
            store: Vec::new(),
            next: 0,
            start: 0,
            lost: false,
        }
    }
    fn join(&mut self, g: Granule, mode: usize) {
        if mode == 0 {
            return;
        }
        let [l, r] = self.channels.as_mut_slice() else {
            return;
        };
        let bands = &self.layouts[g.shape()];
        let back = if g.kind == 2 { 3 } else { 1 };
        let used = l.used.max(r.used);
        let mut busy = [mode & 1 == 0; 3];
        for (i, band) in bands
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, b)| b.start < used)
        {
            let w = band.window.unwrap_or(0);
            let range = band.start..band.start + band.width;
            if band.window.is_none() && busy.iter().any(|&v| v) {
                busy[0] = true;
            }
            if !busy[w] && r.spectrum[range.clone()].iter().any(|&x| x != 0.0) {
                busy[w] = true;
            }
            let mut pos = r.factors[band.factor];
            let mut legal = pos < r.limits[band.factor];
            if i >= bands.len() - back {
                let last = bands[i - back];
                let empty = r.spectrum[last.start..last.start + last.width]
                    .iter()
                    .all(|&v| v == 0.0);
                pos = if empty {
                    r.factors[last.factor]
                } else if self.header.version == 0 {
                    3
                } else {
                    0
                };
                legal = !empty || pos < r.limits[last.factor];
            }
            if !busy[w] && legal {
                let (left, right) = if self.header.version == 0 {
                    let angle = pos as f64 * std::f64::consts::PI / 12.0;
                    let (s, c) = (angle.sin(), angle.cos());
                    ((s / (s + c)) as f32, (c / (s + c)) as f32)
                } else {
                    let gain = 2.0f64
                        .powf(-(((pos + 1) / 2) as f64) / if g.code & 1 != 0 { 2.0 } else { 4.0 })
                        as f32;
                    if pos % 2 == 0 {
                        (1.0, gain)
                    } else {
                        (gain, 1.0)
                    }
                };
                for i in range {
                    let v = l.spectrum[i];
                    l.spectrum[i] = v * left;
                    r.spectrum[i] = v * right;
                }
            } else if mode & 2 != 0 {
                for i in range {
                    let mid = l.spectrum[i] * 0.5f32.sqrt();
                    let side = r.spectrum[i] * 0.5f32.sqrt();
                    l.spectrum[i] = mid + side;
                    r.spectrum[i] = mid - side;
                }
            }
        }
        l.used = used;
        r.used = used;
    }
    fn open(&mut self, packet: &[u8], offset: usize) -> Option<(Header, usize, usize)> {
        let frame = Header::new(packet, 0)?;
        if self.next != offset {
            self.store.clear();
            self.start = 0;
        }
        self.next = offset + packet.len();
        let start: usize = if frame.crc { 6 } else { 4 };
        Some((frame, start, (start + frame.side()).min(packet.len())))
    }
    fn close(&mut self) {
        self.start = self.start.max(self.store.len().saturating_sub(511));
        if self.start >= 2048 {
            self.store.drain(..self.start);
            self.start = 0;
        }
    }
    fn pass(&mut self, packet: &[u8], offset: usize) {
        if let Some((_, _, body)) = self.open(packet, offset) {
            self.store.extend_from_slice(&packet[body..]);
            self.close();
        }
    }
    fn decode(&mut self, packet: &[u8], offset: usize, out: &mut [Vec<f32>]) -> Result<(), Error> {
        let Some((frame, start, body)) = self.open(packet, offset) else {
            return Ok(());
        };
        let mut b = Bits::new(&packet[start.min(body)..body])?;
        let reach = b.read(if self.header.version == 0 { 9 } else { 8 }) as i64;
        b.skip(if self.header.version == 0 {
            if frame.channels == 1 { 5 } else { 3 }
        } else {
            frame.channels
        });
        let mut kept = [0; 2];
        if self.header.version == 0 {
            for k in &mut kept[..frame.channels] {
                *k = b.read(4) as usize;
            }
        }
        let mut granules = [[Granule::default(); 2]; 2];
        for row in &mut granules[..self.header.granules()] {
            for g in &mut row[..frame.channels] {
                *g = Granule::new(&mut b, self.header, &self.offsets);
            }
        }
        let whole = b.require(0).is_ok();
        let mut place = (self.store.len() as i64 - reach) * 8;
        self.store.extend_from_slice(&packet[body..]);
        let mut lost = [false; 2];
        for (n, row) in granules[..self.header.granules()].iter().enumerate() {
            for (i, &g) in row[..frame.channels].iter().enumerate() {
                let end = place + g.length as i64;
                if !whole
                    || lost[i] && kept[i] != 0
                    || place < (self.start * 8) as i64
                    || end > (self.store.len() * 8) as i64
                {
                    self.channels[i].spectrum.fill(0.0);
                    self.channels[i].used = 0;
                    lost[i] = true;
                    self.lost = true;
                } else {
                    let mut bits = Bits::new(&self.store)?;
                    bits.skip(place as usize);
                    self.channels[i].read(
                        &mut bits,
                        g,
                        end as usize,
                        frame,
                        if n == 1 { kept[i] } else { 0 },
                        i == 1 && frame.stereo & 1 != 0,
                        &self.layouts[g.shape()],
                    )?;
                }
                place = end;
            }
            if frame.channels == 2 && whole {
                self.join(row[1], frame.stereo);
            }
            if frame.channels == 1 && self.channels.len() > 1 {
                self.channels[1].spectrum = self.channels[0].spectrum;
                self.channels[1].used = self.channels[0].used;
            }
            for (i, c) in self.channels.iter_mut().enumerate() {
                let g = row[i.min(frame.channels - 1)];
                out[i].try_reserve(576).map_err(|_| Error::LimitExceeded)?;
                c.render(g, &self.layouts[g.shape()], &mut out[i]);
            }
        }
        self.close();
        Ok(())
    }
}
pub(crate) use file::starts;
pub(crate) fn open(input: &[u8], limits: Limits) -> Result<Sound, Error> {
    if !i64::try_from(input.len()).is_ok_and(|n| n <= limits.max_file_bytes) {
        return Err(Error::LimitExceeded);
    }
    if !starts(input) {
        return Err(Error::BadMagic);
    }
    let file = File::new(input)?;
    let (rate, channels) = (file.header.rate().into(), file.channels);
    let frames = file.plan(input, limits);
    let track = Track { file, limits };
    match frames {
        Some(frames) => Ok(Sound::new(rate, channels, frames, track)),
        None => track.whole(input).map(Sound::ready),
    }
}

struct Track {
    file: File,
    limits: Limits,
}

impl Reader for Track {
    fn fill(&self, input: &[u8], samples: &mut [f32]) -> Option<()> {
        self.file.fill(input, samples)
    }

    fn whole(&self, input: &[u8]) -> Result<Payload, Error> {
        let f = &self.file;
        let mut d = Decoder::new(f.header, f.channels);
        let mut at = f.packets.iter();
        crate::track::decode(
            f.header.rate(),
            f.channels,
            slices(input, &f.packets).ok_or(Error::BadFormat)?,
            f.header.granules() * 576,
            f.skipped,
            f.end,
            input.len(),
            self.limits,
            |p, planes| {
                let offset = at.next().ok_or(Error::BadFormat)?.start;
                d.decode(p, offset, planes)
            },
        )
    }
}

#[cfg(test)]
mod equivalence;
