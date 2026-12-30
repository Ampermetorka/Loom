const STRING_BYTES: usize = 1 << 20;

pub fn fill(format: &str, values: &[String]) -> Option<String> {
    if format.len() > STRING_BYTES {
        return None;
    }
    let bytes = format.as_bytes();
    let number = |from: usize| -> Option<(usize, usize)> {
        let mut j = from;
        let mut n = 0;
        while j < bytes.len() && j - from < 3 && bytes[j].is_ascii_digit() {
            n = n * 10 + (bytes[j] - b'0') as usize;
            j += 1;
        }
        if j > from { Some((n, j)) } else { None }
    };
    let conversion = |j: usize| -> Option<usize> {
        let mut end = j;
        while end - j < 2 && bytes.get(end) == Some(&b'l') {
            end += 1;
        }
        match bytes.get(end) {
            Some(b'd') => Some(end + 1),
            Some(b'@') if end == j => Some(end + 1),
            _ => None,
        }
    };
    let mut out = String::new();
    let mut next = 0;
    let mut literal_start = 0;
    let mut i = 0;
    while i < bytes.len() {
        let mut replacement: Option<(&str, usize)> = None;
        if bytes[i] == b'%' && i + 1 < bytes.len() {
            if bytes[i + 1] == b'%' {
                replacement = Some(("%", i + 2));
            } else if let Some(end) = conversion(i + 1)
                && next < values.len()
            {
                replacement = Some((&values[next], end));
                next += 1;
            } else if let Some((n, end)) = number(i + 1)
                && end < bytes.len()
                && bytes[end] == b'$'
                && let Some(after) = conversion(end + 1)
                && n >= 1
                && n <= values.len()
            {
                replacement = Some((&values[n - 1], after));
            }
        } else if bytes[i] == b'{'
            && let Some((n, end)) = number(i + 1)
            && end < bytes.len()
            && bytes[end] == b'}'
            && n < values.len()
        {
            replacement = Some((&values[n], end + 1));
        }
        let Some((text, end)) = replacement else {
            i += 1;
            continue;
        };
        let literal = &format[literal_start..i];
        if out.len() + literal.len() + text.len() > STRING_BYTES {
            return None;
        }
        out.reserve(literal.len() + text.len());
        out.push_str(literal);
        out.push_str(text);
        i = end;
        literal_start = i;
    }
    if literal_start == 0 {
        return Some(format.to_string());
    }
    let tail = &format[literal_start..];
    if out.len() + tail.len() > STRING_BYTES {
        return None;
    }
    out.push_str(tail);
    Some(out)
}
