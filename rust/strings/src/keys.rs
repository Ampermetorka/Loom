use std::cmp::Ordering;

const PUNCTUATION: &[u8] = b"\t\n\x0b\x0c\r _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";

const WEIGHTS: [u16; 256] = {
    let mut weights = [0; 256];
    let mut i = 0;
    while i < weights.len() {
        weights[i] = match i as u8 {
            c @ ..32 => c as u16,
            127 => 32,
            c => 128 + c.to_ascii_lowercase() as u16,
        };
        i += 1;
    }
    i = 0;
    while i < PUNCTUATION.len() {
        weights[PUNCTUATION[i] as usize] = 33 + i as u16;
        i += 1;
    }
    weights
};

fn digits(text: &str, start: usize) -> &str {
    let rest = &text[start..];
    &rest[..rest.bytes().take_while(u8::is_ascii_digit).count()]
}

fn number(digits: &str) -> u64 {
    digits.bytes().fold(0, |number, c| number.wrapping_mul(10).wrapping_add(u64::from(c - b'0')))
}

pub fn key_order(a: &str, b: &str) -> Ordering {
    let (x, y) = (a.as_bytes(), b.as_bytes());
    let mut start = 0;
    if x.len().min(y.len()) >= 16 && x[..8] == y[..8] {
        start = super::difference(a, b).unwrap_or(x.len().min(y.len()));
        while start > 0 && x[start - 1].is_ascii_digit() {
            start -= 1;
        }
    }
    let (mut i, mut j) = (start, start);
    let mut tie = Ordering::Equal;
    while i < x.len() && j < y.len() {
        if x[i].is_ascii_digit() && y[j].is_ascii_digit() {
            let (m, n) = (digits(a, i), digits(b, j));
            let order = number(m).cmp(&number(n));
            if order.is_ne() {
                return order;
            }
            tie = tie.then(m.len().cmp(&n.len()));
            i += m.len();
            j += n.len();
        } else {
            let order = WEIGHTS[x[i] as usize].cmp(&WEIGHTS[y[j] as usize]);
            if order.is_ne() {
                return order;
            }
            tie = tie.then(y[j].cmp(&x[i]));
            i += 1;
            j += 1;
        }
    }
    (x.len() - i).cmp(&(y.len() - j)).then(tie).then_with(|| a.cmp(b))
}
