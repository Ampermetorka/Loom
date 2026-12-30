use super::locale;
use crate::binary::Constants;
use crate::model::Value::{self, Bool, Double, Int, Null, String};
use crate::values::{Arena, Error, Result, STRING_BYTES, Values};

pub(crate) fn degrees(celsius: f64, fahrenheit: bool) -> f64 {
    (if fahrenheit {
        celsius * 9.0 / 5.0 + 32.0
    } else {
        celsius
    })
    .round_ties_even()
        + 0.0
}

pub(crate) fn temperature(
    c: &Constants<'_>,
    arena: &mut Arena,
    celsius: f64,
    facts: &[Value],
) -> Result<Value> {
    let [Bool(fahrenheit), Double(observed), String(id)] = facts else {
        return Err(Error::InvalidReference);
    };
    if degrees(celsius, *fahrenheit).to_bits() != observed.to_bits() {
        return Err(Error::InvalidReference);
    }
    let v = Values {
        constants: c,
        arena,
    };
    let number = v.string(*id)?;
    if number.len() > STRING_BYTES - 3 {
        return Ok(Null);
    }
    let mut output = std::string::String::with_capacity(number.len() + 3);
    output.push_str(number);
    output.push_str(if *fahrenheit { "°F" } else { "°C" });
    arena.string(output)
}

pub(crate) fn file_size(bytes: f64) -> (f64, usize) {
    let powers = [1.0, 1e3, 1e6, 1e9, 1e12, 1e15];
    let mut index = if bytes < 1.0 {
        0
    } else {
        (bytes.log10() / 3.0).min(5.0) as usize
    };
    if index < 5 && (bytes / powers[index] * 10.0).round_ties_even() >= 10000.0 {
        index += 1;
    }
    (bytes / powers[index], index)
}
pub(crate) fn duration(seconds: f64) -> [i64; 2] {
    let mut whole = seconds as i64;
    if whole >= 3600 && whole % 3600 >= 60 {
        whole = (whole + 30) / 60 * 60;
    }
    let hours = whole / 3600 * 3600;
    if hours > 0 {
        [hours, whole - hours]
    } else {
        [whole / 60 * 60, whole % 60]
    }
}

pub(crate) fn finish(
    c: &Constants<'_>,
    arena: &mut Arena,
    op: u8,
    args: &[Value],
    facts: &[Value],
) -> Result<Value> {
    let v = Values {
        constants: c,
        arena,
    };
    let first = args.first().copied().unwrap_or(Null);
    let string = |item| match item {
        String(id) => v.string(id),
        _ => Err(Error::InvalidReference),
    };
    match (op, facts) {
        (13 | 61, _) => localized(c, arena, op, args, facts),
        (106, [value @ Bool(_)]) => Ok(*value),
        (107, [Double(w), Double(h)]) => {
            if ![w, h].iter().all(|n| n.is_finite() && **n >= 0.0) {
                return Ok(Null);
            }
            let dimension = |n: f64| {
                if n.fract() == 0.0 && n < 1e9 {
                    Int(n as i64)
                } else {
                    Double(n)
                }
            };
            arena.list(&[dimension(*w), dimension(*h)])
        }
        (
            75,
            [
                Double(l),
                Double(m),
                Double(s),
                Double(x),
                Double(y),
                Double(z),
            ],
        ) => {
            let input = super::color::cube_root_inputs(v, first)?;
            let roots = [*x, *y, *z];
            if input.map(f64::to_bits) != [*l, *m, *s].map(f64::to_bits)
                || !roots.iter().all(|r| (0.0..=1.01).contains(r))
            {
                return Err(Error::InvalidReference);
            }
            arena.list(&super::color::oklch(roots).map(Double))
        }
        (59, [Double(count), Int(exponent), label @ String(_)]) => {
            let (scaled, unit) = file_size(v.double(first).ok_or(Error::InvalidReference)?);
            if unit as i64 != *exponent || scaled.to_bits() != count.to_bits() {
                return Err(Error::InvalidReference);
            }
            string(*label)?;
            Ok(*label)
        }
        (60, [Int(total), label]) => {
            let parts = duration(v.double(first).ok_or(Error::InvalidReference)?);
            if *total != parts[0] + parts[1] {
                return Err(Error::InvalidReference);
            }
            if *label != Null {
                string(*label)?;
            }
            Ok(*label)
        }
        (60, [Int(x), Int(y), left, separator, right]) => {
            if duration(v.double(first).ok_or(Error::InvalidReference)?) != [*x, *y] {
                return Err(Error::InvalidReference);
            }
            if *left == Null || *right == Null {
                return Ok(Null);
            }
            let Some(label) = super::join(v, &[*left, *right], string(*separator)?)? else {
                return Ok(Null);
            };
            arena.string(label)
        }
        (81, [_, _, _, _, _, _, _, _, _]) => calendar_fields(c, arena, facts, true),
        (81, [Int(offset)]) => {
            let Some(seconds) = v.double(first) else {
                return Ok(Null);
            };
            let offset = i32::try_from(*offset)
                .ok()
                .filter(|n| n.unsigned_abs() <= 86400)
                .ok_or(Error::InvalidReference)?;
            locale::date_parts(c, arena, seconds, offset, true)
        }
        (83, [pattern @ String(_)]) => {
            let mut quoted = false;
            for b in string(*pattern)?.bytes() {
                if b == b'\'' {
                    quoted = !quoted;
                } else if !quoted && matches!(b, b'a' | b'h' | b'K') {
                    return Ok(Bool(true));
                }
            }
            Ok(Bool(false))
        }
        (86, [local, english]) => {
            let code = string(first)?.to_ascii_uppercase();
            if let String(id) = local {
                let name = v.string(*id)?;
                let trimmed = name.trim_matches(|c: char| c.is_whitespace() || c == '\u{200b}');
                if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case(&code) {
                    if trimmed.len() == name.len() {
                        return Ok(*local);
                    }
                    return arena.string(trimmed.to_owned());
                }
            }
            match english {
                Null => arena.string(code),
                String(_) => Ok(*english),
                _ => Err(Error::InvalidReference),
            }
        }
        (87, [decimal, group]) => {
            let mut normalized = [Null; 6];
            let n = args.len().min(6);
            normalized[..n].copy_from_slice(&args[..n]);
            if normalized[4] == Null {
                normalized[4] = *decimal;
            }
            if normalized[5] == Null {
                normalized[5] = *group;
            }
            locale::call(c, arena, 87, &normalized)
        }
        (102, [separator @ String(_)]) => {
            let separator = string(*separator)?;
            let mut n = match first {
                Int(i) => i,
                Double(d) if d.fract() == 0.0 && d.abs() < 9.2e18 => d as i64,
                _ => return Ok(Null),
            };
            if n.unsigned_abs() < 1000 {
                return arena.string(n.to_string());
            }
            for suffix in ["K", "M", "B", "T"] {
                let scaled = (n / 100) as f64 / 10.0;
                if scaled.abs() >= 1000.0 {
                    n = scaled as i64;
                    continue;
                }
                let raw = crate::number::double_text(scaled * 10.0 / 10.0);
                if raw.len() + separator.len() + 1 > STRING_BYTES {
                    return Ok(Null);
                }
                let s = raw.replace('.', separator) + suffix;
                return arena.string(s);
            }
            Ok(Null)
        }
        (67, [Double(start), Double(end)]) => {
            if !start.is_finite() || !end.is_finite() || start > end {
                return Err(Error::InvalidReference);
            }
            if *start < -62_135_596_800.0 || *end > 253_402_300_799.999 {
                return Ok(Null);
            }
            let lo = locale::record(c, arena, &[("seconds", Double(*start))])?;
            let hi = locale::record(c, arena, &[("seconds", Double(*end))])?;
            arena.list(&[lo, hi])
        }
        (55..=60 | 66 | 82 | 84 | 85 | 103, [s @ String(_)]) => {
            string(*s)?;
            Ok(*s)
        }
        (_, [Null]) => Ok(Null),
        _ => Err(Error::InvalidReference),
    }
}

fn localized(
    c: &Constants<'_>,
    arena: &mut Arena,
    op: u8,
    args: &[Value],
    facts: &[Value],
) -> Result<Value> {
    let v = Values {
        constants: c,
        arena,
    };
    let first = args.first().copied().unwrap_or(Null);
    let count = if op == 61 {
        let (String(_), Some(n)) = (first, args.get(1).and_then(|&a| v.integer(a))) else {
            return Ok(Null);
        };
        Some(n)
    } else {
        None
    };
    let mut key = v.text(first)?;
    if count.is_some() && !key.ends_with("_other") {
        key.push_str("_other");
    }
    let mut reads = facts.chunks_exact(2);
    if !reads.remainder().is_empty() {
        return Err(Error::InvalidReference);
    }
    let mut read = |name: &str| -> Result<Value> {
        let Some([String(id), value]) = reads.next() else {
            return Err(Error::InvalidReference);
        };
        if v.string(*id)? != name || !matches!(value, String(_) | Null) {
            return Err(Error::InvalidReference);
        }
        Ok(*value)
    };
    if args.len() > 1 {
        let result = read(&key)?;
        if result != Null {
            if reads.len() != 0 {
                return Err(Error::InvalidReference);
            }
            return Ok(result);
        }
    }
    let pattern = if count.is_some_and(|n| n.unsigned_abs() == 1) {
        let one = key
            .strip_suffix("_other")
            .ok_or(Error::InvalidReference)?
            .to_owned()
            + "_one";
        let singular = read(&one)?;
        if v.text(singular)? == one {
            read(&key)?
        } else {
            singular
        }
    } else {
        read(&key)?
    };
    if !matches!(pattern, String(_)) || reads.len() != 0 {
        return Err(Error::InvalidReference);
    }
    if op == 13 && args.len() == 1 {
        return Ok(pattern);
    }
    let mut values = Vec::with_capacity(args.len());
    let mut remaining = crate::values::STATE_BYTES;
    for (i, &item) in args.iter().enumerate().skip(1) {
        let text = if i == 1
            && let Some(n) = count
        {
            n.to_string()
        } else {
            v.text(item)?
        };
        remaining = remaining
            .checked_sub(text.len())
            .ok_or(Error::Limit("format arguments"))?;
        values.push(text);
    }
    match crate::format::fill(&v.text(pattern)?, &values) {
        Some(result) => arena.string(result),
        None => Ok(Null),
    }
}

pub(super) fn calendar_fields(
    c: &Constants<'_>,
    arena: &mut Arena,
    facts: &[Value],
    include_ordinal: bool,
) -> Result<Value> {
    let [
        Int(offset),
        Int(year),
        Int(month),
        Int(day),
        Int(ordinal),
        Int(weekday),
        Int(hour),
        Int(minute),
        Int(second),
    ] = facts
    else {
        return Err(Error::InvalidReference);
    };
    if offset.unsigned_abs() > 86400
        || !(1..=12).contains(month)
        || !(1..=31).contains(day)
        || !(1..=7).contains(weekday)
        || !(1..=366).contains(ordinal)
        || !(0..24).contains(hour)
        || !(0..60).contains(minute)
        || !(0..60).contains(second)
    {
        return Err(Error::InvalidReference);
    }

    let fields = &[
        ("year", Int(*year)),
        ("month", Int(*month)),
        ("day", Int(*day)),
        ("weekday", Int(*weekday)),
        ("hour", Int(*hour)),
        ("minute", Int(*minute)),
        ("second", Int(*second)),
        ("tzOffset", Int(*offset)),
        ("dayOfYear", Int(*ordinal)),
    ];
    locale::record(c, arena, &fields[..8 + usize::from(include_ordinal)])
}
