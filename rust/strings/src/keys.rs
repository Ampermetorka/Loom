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

fn number(text: &[u8]) -> (u64, usize) {
    let mut value = 0u64;
    let mut length = 0;
    for &digit in text {
        if !digit.is_ascii_digit() {
            break;
        }
        value = value.wrapping_mul(10).wrapping_add(u64::from(digit - b'0'));
        length += 1;
    }
    (value, length)
}

pub fn key_order(a: &str, b: &str) -> Ordering {
    let (x, y) = (a.as_bytes(), b.as_bytes());
    let mut common = 0;
    if x.len().min(y.len()) >= 8 && !x[0].is_ascii_digit() && x[..4] == y[..4] {
        common = crate::difference(a, b).unwrap_or(x.len().min(y.len()));
        if x.get(common).is_some_and(u8::is_ascii_digit) || y.get(common).is_some_and(u8::is_ascii_digit) {
            while common > 0 && x[common - 1].is_ascii_digit() {
                common -= 1;
            }
        }
    }
    let (mut i, mut j) = (common, common);
    let mut tie = Ordering::Equal;
    while i < x.len() && j < y.len() {
        if x[i].is_ascii_digit() && y[j].is_ascii_digit() {
            let ((left, m), (right, n)) = (number(&x[i..]), number(&y[j..]));
            let order = left.cmp(&right);
            if order.is_ne() {
                return order;
            }
            tie = tie.then(m.cmp(&n));
            i += m;
            j += n;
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
