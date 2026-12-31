pub(crate) fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r')
}

pub(crate) const POWERS: [f64; 32] = [
    1.0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16,
    1e17, 1e18, 1e19, 1e20, 1e21, 1e22, 1e23, 1e24, 1e25, 1e26, 1e27, 1e28, 1e29, 1e30, 1e31,
];

pub(crate) fn read(bytes: &[u8], index: &mut usize, limit: usize) -> Option<f64> {
    let data = &bytes[..limit.min(bytes.len())];
    let begin = *index;
    let mut k = begin;
    let at = |k: usize| data.get(k).copied().unwrap_or(0);
    let negative = at(k) == b'-';
    if negative || at(k) == b'+' {
        k += 1;
    }
    let mut significand = 0u64;
    let integer = k;
    while let Some(&byte) = data.get(k)
        && byte.is_ascii_digit()
    {
        significand = significand
            .wrapping_mul(10)
            .wrapping_add(u64::from(byte - b'0'));
        k += 1;
    }
    let mut digits = k - integer;
    let mut fraction = 0usize;
    if at(k) == b'.' {
        k += 1;
        let first = k;
        while let Some(&byte) = data.get(k)
            && byte.is_ascii_digit()
        {
            significand = significand
                .wrapping_mul(10)
                .wrapping_add(u64::from(byte - b'0'));
            k += 1;
        }
        fraction = k - first;
        digits += fraction;
    }
    if digits == 0 {
        return None;
    }
    let end = k;
    if at(k) | 0x20 == b'e' {
        let mut exponent = k + 1;
        if matches!(at(exponent), b'+' | b'-') {
            exponent += 1;
        }
        if at(exponent).is_ascii_digit() {
            k = exponent + 1;
            while at(k).is_ascii_digit() {
                k += 1;
            }
        }
    }
    *index = k;
    if k == end && digits <= 19 && significand <= 1 << 53 {
        let value = if fraction == 0 {
            significand as i64 as f64
        } else {
            significand as i64 as f64 / POWERS[fraction]
        };
        return Some(if negative { -value } else { value });
    }
    long(&bytes[begin..k])
}

#[cold]
#[inline(never)]
fn long(text: &[u8]) -> Option<f64> {
    std::str::from_utf8(text)
        .ok()?
        .parse()
        .ok()
        .filter(|value: &f64| value.is_finite())
}

pub(crate) struct Scanner<'a> {
    pub bytes: &'a [u8],
    pub at: usize,
}

impl<'a> Scanner<'a> {
    pub fn new(text: &'a str) -> Self {
        Self {
            bytes: text.as_bytes(),
            at: 0,
        }
    }

    pub fn at_end(&self) -> bool {
        self.at >= self.bytes.len()
    }

    pub fn current(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    pub fn consume(&mut self, byte: u8) -> bool {
        let found = self.current() == Some(byte);
        self.at += usize::from(found);
        found
    }

    pub fn skip_space(&mut self) {
        while self.current().is_some_and(is_space) {
            self.at += 1;
        }
    }

    pub fn number(&mut self) -> Option<f64> {
        while self.current().is_some_and(|b| is_space(b) || b == b',') {
            self.at += 1;
        }
        self.number_here()
    }

    pub fn number_here(&mut self) -> Option<f64> {
        read(self.bytes, &mut self.at, self.bytes.len())
    }

    pub fn unit(&mut self, units: &[(&str, f64)]) -> f64 {
        if !self.current().is_some_and(|b| b.is_ascii_alphabetic()) {
            return 1.0;
        }
        for &(name, scale) in units {
            let end = self.at + name.len();
            if self
                .bytes
                .get(self.at..end)
                .is_some_and(|found| found.eq_ignore_ascii_case(name.as_bytes()))
            {
                self.at = end;
                return scale;
            }
        }
        1.0
    }
}

pub(crate) fn list(text: &str) -> Vec<f64> {
    let mut scanner = Scanner::new(text);
    std::iter::from_fn(|| scanner.number()).collect()
}

#[cfg(test)]
mod tests {
    use super::Scanner;
    use crate::transform::{ANGLE_UNITS, LENGTH_UNITS};

    #[test]
    fn unit_consumes_only_a_matching_suffix_in_any_ascii_case() {
        let mut length = Scanner::new("1rEm,2");
        assert_eq!(length.number(), Some(1.0));
        assert_eq!(length.unit(&LENGTH_UNITS), 16.0);
        assert_eq!(length.current(), Some(b','));

        let mut angle = Scanner::new("TuRn)");
        assert_eq!(angle.unit(&ANGLE_UNITS), 360.0);
        assert_eq!(angle.current(), Some(b')'));

        for suffix in ["tu", "xyz", "°", ""] {
            let mut other = Scanner::new(suffix);
            assert_eq!(other.unit(&ANGLE_UNITS), 1.0);
            assert_eq!(other.at, 0);
        }
    }
}
