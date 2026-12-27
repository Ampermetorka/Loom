use super::{books, tables};
use crate::{Error, bits::Bits};
use std::ops::Range;

#[derive(Clone, Default)]
pub(super) struct Windows {
    pub sequence: usize,
    pub shape: usize,
    pub bands: usize,
    groups: usize,
    pub offsets: &'static [usize],
    layout: [[Band; 15]; 8],
}
#[derive(Clone, Copy, Default)]
pub(super) struct Band {
    first: u16,
    count: u8,
    width: u16,
}
impl Band {
    pub fn ranges(self) -> impl Iterator<Item = Range<usize>> {
        (0..self.count).map(move |i| {
            let start = usize::from(self.first) + usize::from(i) * 128;
            start..start + usize::from(self.width)
        })
    }
}
impl Windows {
    pub fn layout(&self) -> &[Band] {
        &self.layout.as_flattened()[..self.bands * self.groups]
    }

    pub fn read(bits: &mut Bits<'_>, rate: usize) -> Result<Self, Error> {
        if bits.read(1) != 0 {
            return Err(Error::BadFormat);
        }
        let sequence = bits.read(2) as usize;
        let shape = bits.read(1) as usize;
        let mut groups = 1;
        let mut lengths = [1u8; 8];
        let (bands, offsets) = if sequence == 2 {
            let count = bits.read(4) as usize;
            for _ in 1..8 {
                if bits.read(1) != 0 {
                    lengths[groups - 1] += 1;
                } else {
                    groups += 1;
                }
            }
            (count, tables::SHORT[tables::SHORT_TABLES[rate]])
        } else {
            let count = bits.read(6) as usize;
            if bits.read(1) != 0 {
                return Err(Error::BadFormat);
            }
            (count, tables::LONG[tables::LONG_TABLES[rate]])
        };
        if bands >= offsets.len() {
            return Err(Error::BadFormat);
        }
        let mut layout = [[Band::default(); 15]; 8];
        let mut start = 0;
        let mut slots = layout.as_flattened_mut().iter_mut();
        for &count in &lengths[..groups] {
            for pair in offsets.windows(2).take(bands) {
                *slots.next().ok_or(Error::BadFormat)? = Band {
                    first: (start + pair[0]) as u16,
                    count,
                    width: (pair[1] - pair[0]) as u16,
                };
            }
            start += usize::from(count) * 128;
        }
        Ok(Self {
            sequence,
            shape,
            bands,
            groups,
            offsets,
            layout,
        })
    }
}

const MAX_FILTER_ORDER: usize = 12;

struct Filter {
    window: usize,
    bands: Range<usize>,
    reversed: bool,
    order: usize,
    weights: [f32; MAX_FILTER_ORDER],
}

#[derive(Default)]
pub(super) struct Channel {
    pub windows: Windows,
    pub books: Vec<usize>,
    pub factors: Vec<i32>,
    pub previous_shape: usize,
    filters: Vec<Filter>,
}

impl Channel {
    pub fn read(
        &mut self,
        bits: &mut Bits<'_>,
        rate: usize,
        shared: Option<&Windows>,
        spectrum: &mut [f32],
    ) -> Result<(), Error> {
        let gain = bits.read(8) as i32;
        self.windows = match shared {
            Some(w) => w.clone(),
            None => Windows::read(bits, rate)?,
        };
        self.read_books(bits)?;
        self.read_factors(bits, gain)?;
        let pulsed = bits.read(1) != 0;
        let pulses = if pulsed {
            self.pulses(bits)?
        } else {
            Vec::new()
        };
        self.filters.clear();
        if bits.read(1) != 0 {
            self.read_filters(bits)?;
        }
        if bits.read(1) != 0 {
            return Err(Error::BadFormat);
        }
        spectrum.fill(0.0);
        for (i, band) in self.windows.layout().iter().enumerate() {
            let book = self.books[i];
            if !(1..=11).contains(&book) {
                continue;
            }
            let decode_lines = books::decode_lines(book);
            let scale = if pulsed {
                1.0
            } else {
                books::SCALES[self.factors[i] as usize]
            };
            for range in band.ranges() {
                for values in spectrum[range].chunks_exact_mut(4) {
                    let decoded = decode_lines(bits)?;
                    for lane in 0..4 {
                        values[lane] = decoded[lane] * scale;
                    }
                }
                bits.require(0)?;
            }
        }
        for (line, amount) in pulses {
            if let Some(i) = self
                .windows
                .layout()
                .iter()
                .position(|b| line < usize::from(b.first + b.width))
            {
                if (1..=11).contains(&self.books[i]) {
                    let value = spectrum[line];
                    let size =
                        (f64::from(value.abs()).powf(0.75).round() as usize + amount).min(8191);
                    let power = books::POWERS[size];
                    spectrum[line] = if value > 0.0 { power } else { 0.0 - power };
                }
            }
        }
        if pulsed {
            for (i, band) in self.windows.layout().iter().enumerate() {
                if (1..=11).contains(&self.books[i]) {
                    for range in band.ranges() {
                        for sample in &mut spectrum[range] {
                            *sample *= books::SCALES[self.factors[i] as usize];
                        }
                    }
                }
            }
        }
        bits.require(0)
    }

    fn read_books(&mut self, bits: &mut Bits<'_>) -> Result<(), Error> {
        self.books.clear();
        let bands = self.windows.bands;
        let width = if self.windows.sequence == 2 { 3 } else { 5 };
        let escape = (1 << width) - 1;
        for _ in 0..self.windows.groups {
            let mut left = bands;
            while left > 0 {
                let book = bits.read(4) as usize;
                let mut length = 0usize;
                loop {
                    let step = bits.read(width) as usize;
                    length = length.checked_add(step).ok_or(Error::BadFormat)?;
                    bits.require(0)?;
                    if step != escape {
                        break;
                    }
                }
                if book == 12 || length > left {
                    return Err(Error::BadFormat);
                }
                self.books.resize(self.books.len() + length, book);
                left -= length;
            }
        }
        Ok(())
    }

    fn read_factors(&mut self, bits: &mut Bits<'_>, mut gain: i32) -> Result<(), Error> {
        self.factors.clear();
        let mut noise = gain - 90;
        let mut position = 0i32;
        let mut first = true;
        for book in &self.books {
            let factor = match book {
                0 => 0,
                13 => {
                    noise += if first {
                        bits.read(9) as i32 - 256
                    } else {
                        books::factor(bits)
                    };
                    first = false;
                    if noise.abs() >= 512 {
                        return Err(Error::BadFormat);
                    }
                    noise
                }
                14 | 15 => {
                    position += books::factor(bits);
                    if position.abs() >= 512 {
                        return Err(Error::BadFormat);
                    }
                    position
                }
                _ => {
                    gain += books::factor(bits);
                    if !(0..=255).contains(&gain) {
                        return Err(Error::BadFormat);
                    }
                    gain
                }
            };
            self.factors.push(factor);
        }
        Ok(())
    }

    fn pulses(&self, bits: &mut Bits<'_>) -> Result<Vec<(usize, usize)>, Error> {
        if self.windows.sequence == 2 {
            return Err(Error::BadFormat);
        }
        let count = bits.read(2) + 1;
        let mut line = *self
            .windows
            .offsets
            .get(bits.read(6) as usize)
            .ok_or(Error::BadFormat)?;
        let mut pulses = Vec::with_capacity(count as usize);
        for _ in 0..count {
            line += bits.read(5) as usize;
            if line >= 1024 {
                return Err(Error::BadFormat);
            }
            pulses.push((line, bits.read(4) as usize));
        }
        Ok(pulses)
    }

    fn read_filters(&mut self, bits: &mut Bits<'_>) -> Result<(), Error> {
        let short = self.windows.sequence == 2;
        for window in 0..if short { 8 } else { 1 } {
            let filters = bits.read(if short { 1 } else { 2 });
            if filters == 0 {
                continue;
            }
            let precision = bits.read(1) as u32 + 3;
            let mut top = self.windows.offsets.len() - 1;
            for _ in 0..filters {
                let bottom = top.saturating_sub(bits.read(if short { 4 } else { 6 }) as usize);
                let order = bits.read(if short { 3 } else { 5 }) as usize;
                if order > if short { 7 } else { MAX_FILTER_ORDER } {
                    return Err(Error::BadFormat);
                }
                if order > 0 {
                    let reversed = bits.read(1) != 0;
                    let width = precision - bits.read(1) as u32;
                    let mut weights = [0.0; MAX_FILTER_ORDER];
                    for step in 0..order {
                        let code = bits.signed(width);
                        let steps =
                            f64::from(1 << (precision - 1)) + if code >= 0 { -0.5 } else { 0.5 };
                        let reflection =
                            (f64::from(code) * std::f64::consts::PI / 2.0 / steps).sin() as f32;
                        let previous = weights;
                        for (i, weight) in weights[..step].iter_mut().enumerate() {
                            *weight = previous[i] + reflection * previous[step - 1 - i];
                        }
                        weights[step] = reflection;
                    }
                    self.filters.push(Filter {
                        window,
                        bands: bottom..top,
                        reversed,
                        order,
                        weights,
                    });
                }
                top = bottom;
            }
        }
        Ok(())
    }

    pub fn shape_noise(&self, rate: usize, spectrum: &mut [f32]) {
        let limit = self.windows.bands.min(if self.windows.sequence == 2 {
            tables::SHORT_FILTERS[rate]
        } else {
            tables::LONG_FILTERS[rate]
        });
        for filter in &self.filters {
            let low = self.windows.offsets[limit.min(filter.bands.start)];
            let high = self.windows.offsets[limit.min(filter.bands.end)];
            let start = filter.window * 128;
            let lines = &mut spectrum[start + low..start + high];
            if filter.reversed {
                lines.reverse();
            }
            for i in 0..lines.len() {
                let mut x = lines[i];
                for k in 0..i.min(filter.order) {
                    x -= lines[i - 1 - k] * filter.weights[k];
                }
                lines[i] = x;
            }
            if filter.reversed {
                lines.reverse();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adjacent_filters_keep_their_own_order_and_coefficients() {
        let mut channel = Channel::default();
        channel.windows.offsets = tables::LONG[tables::LONG_TABLES[4]];
        let mut bytes = [162, 48, 18, 240, 0, 0, 0, 0, 12, 57];
        let mut bits = Bits::new(&bytes).unwrap();
        channel.read_filters(&mut bits).unwrap();
        assert_eq!(bits.position, 80);
        let [first, second] = channel.filters.as_slice() else {
            panic!()
        };
        assert_eq!((first.order, second.order), (12, 1));
        let coefficient =
            |code: f64, scale: f64| (code * std::f64::consts::PI / scale).sin() as f32;
        let a = coefficient(1.0, 15.0);
        let b = coefficient(2.0, 15.0);
        let c = coefficient(-1.0, 17.0);
        let pair = a + b * a;
        assert_eq!(first.weights[..3], [pair + c * b, b + c * pair, c]);
        assert_eq!(second.weights[0], coefficient(1.0, 15.0));
        assert!(second.reversed);
        bytes[1] |= 4;
        assert_eq!(
            channel.read_filters(&mut Bits::new(&bytes).unwrap()),
            Err(Error::BadFormat)
        );
    }
}
