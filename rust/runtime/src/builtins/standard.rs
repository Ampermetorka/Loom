use crate::binary::Constants;
use crate::model::Value::{self, *};
use crate::values::{Arena, Error, Result, Values};
use std::string::String as Text;

fn currency(amount: i64, name: &str, trim: bool) -> Text {
    let mut code = [0u8; 3];
    if name.len() == 3 && name.is_ascii() {
        code.copy_from_slice(name.as_bytes());
        code.make_ascii_uppercase();
    } else if name.len() <= 12
        && name.bytes().any(|b| b.is_ascii_lowercase())
        && let Ok(bytes) = name.to_uppercase().as_bytes().try_into()
    {
        code = bytes;
    }
    let code = &code;
    let (prefix, suffix, group, decimal, places) = include!("currency_data.rs");
    let magnitude = amount.unsigned_abs();
    let mut digits = [b'0'; 20];
    let mut start = digits.len();
    let mut n = magnitude;
    loop {
        start -= 1;
        digits[start] += (n % 10) as u8;
        n /= 10;
        if n == 0 && start < digits.len() - places {
            break;
        }
    }
    let end = digits.len() - places;
    let mut last = digits.len();
    if trim {
        while last > end && digits[last - 1] == b'0' {
            last -= 1;
        }
    }
    let mut result = Text::with_capacity(40);
    if amount < 0 {
        result.push('-');
    }
    result.push_str(prefix);
    for (i, &digit) in digits.iter().enumerate().take(end).skip(start) {
        if i > start && (end - i).is_multiple_of(3) {
            result.push_str(group);
        }
        result.push(char::from(digit));
    }
    if last > end {
        result.push_str(decimal);
        for &digit in &digits[end..last] {
            result.push(char::from(digit));
        }
    }
    result.push_str(suffix);
    result
}

fn bytes(n: f64) -> Text {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut value = n.max(0.0);
    let mut i = 0;
    while value >= 1024.0 && i + 1 < units.len() {
        value /= 1024.0;
        i += 1;
    }
    if i == 0 {
        return format!("{} B", value as u64);
    }
    let scaled = (value * 10.0).round();
    if scaled < 9007199254740992.0 {
        let n = scaled as u64;
        return if n.is_multiple_of(10) {
            format!("{} {}", n / 10, units[i])
        } else {
            format!("{}.{} {}", n / 10, n % 10, units[i])
        };
    }
    let shown = scaled / 10.0;
    if shown.trunc() == shown {
        format!("{shown:.0} {}", units[i])
    } else {
        format!("{shown:.1} {}", units[i])
    }
}

fn duration(seconds: f64) -> Text {
    let n = seconds.clamp(0.0, 1e9) as u64;
    let (h, m, s) = (n / 3600, n / 60 % 60, n % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

pub(crate) fn call(c: &Constants<'_>, a: &mut Arena, name: &str, args: &[Value]) -> Result<Value> {
    resolve(c, a, name, args, &[])
}

fn string_reply(v: Values<'_>, facts: &[Value]) -> Result<Value> {
    match facts {
        [Null] => Ok(Null),
        [s @ String(id)] => {
            v.string(*id)?;
            Ok(*s)
        }
        [] => Err(Error::Unsupported("Foundation formatter")),
        _ => Err(Error::InvalidReference),
    }
}

fn named_day(c: &Constants<'_>, a: &mut Arena, seconds: f64, facts: &[Value]) -> Result<Value> {
    let v = Values {
        constants: c,
        arena: a,
    };
    let [
        original @ String(full),
        now,
        Int(offset),
        Int(current),
        String(name),
        Bool(numeric),
        Int(start),
        Int(end),
    ] = facts
    else {
        return string_reply(v, facts);
    };
    let text = v.string(*full)?;
    let name = v.string(*name)?;
    let now = v
        .double(*now)
        .filter(|n| n.abs() < 1e12)
        .ok_or(Error::InvalidReference)?;
    if offset.unsigned_abs() > 64800 || current.unsigned_abs() > 64800 {
        return Err(Error::InvalidReference);
    }
    let day = |s: f64, offset: i64| {
        let instant = (s - super::locale::EPOCH).floor() as i64;
        (instant + offset).div_euclid(86400)
    };
    if *numeric
        || (*start, *end) == (-1, -1)
        || day(seconds, *offset).abs_diff(day(now, *current)) > 2
    {
        return Ok(*original);
    }
    let first = usize::try_from(*start).map_err(|_| Error::InvalidReference)?;
    let last = usize::try_from(*end).map_err(|_| Error::InvalidReference)?;
    let written = text
        .get(first..last)
        .filter(|s| !s.is_empty())
        .ok_or(Error::InvalidReference)?;
    if written == name {
        return Ok(*original);
    }
    let length = text.len() - written.len() + name.len();
    if length > crate::values::STRING_BYTES {
        return Ok(Null);
    }
    let mut result = Text::with_capacity(length);
    result.push_str(&text[..first]);
    result.push_str(name);
    result.push_str(&text[last..]);
    a.string(result)
}

enum MatchResult {
    Missing,
    Original,
    Index(i64),
    Replaced(Text),
}
fn ranges(
    v: Values<'_>,
    facts: &[Value],
    source: &str,
    replacement: Option<&str>,
) -> Result<MatchResult> {
    let [List(id)] = facts else {
        return Err(Error::Unsupported("Foundation string ranges"));
    };
    let parts = v.list(*id)?;
    if parts.len() % 2 != 0 || parts.len() > 131072 {
        return Err(Error::InvalidReference);
    }
    if parts.is_empty() {
        return Ok(if replacement.is_none() {
            MatchResult::Missing
        } else {
            MatchResult::Original
        });
    }
    let mut output = Text::new();
    let replacement_units = replacement.map_or(0, |text| text.encode_utf16().count());
    let mut cursor = 0usize;
    let mut length = 0;
    for pair in parts.chunks_exact(2) {
        let [Int(lo), Int(hi)] = pair else {
            return Err(Error::InvalidReference);
        };
        let (lo, hi) = (
            usize::try_from(*lo).map_err(|_| Error::InvalidReference)?,
            usize::try_from(*hi).map_err(|_| Error::InvalidReference)?,
        );
        let slice = source.get(cursor..lo).ok_or(Error::InvalidReference)?;
        if hi <= lo || !source.is_char_boundary(hi) {
            return Err(Error::InvalidReference);
        }
        let Some(replacement) = replacement else {
            return Ok(MatchResult::Index(slice.encode_utf16().count() as i64));
        };
        length += slice.encode_utf16().count() + replacement_units;
        if length > 65536 {
            return Ok(MatchResult::Missing);
        }
        output.push_str(slice);
        output.push_str(replacement);
        cursor = hi;
    }
    let tail = &source[cursor..];
    if length + tail.encode_utf16().count() > 65536 {
        return Ok(MatchResult::Missing);
    }
    output.push_str(tail);
    Ok(MatchResult::Replaced(output))
}

fn trimmed<'s>(v: Values<'_>, s: &'s str, facts: &[Value]) -> Result<&'s str> {
    if s.is_ascii() {
        return Ok(s.trim_matches(char::is_whitespace));
    }
    let [String(id)] = facts else {
        return Err(Error::Unsupported(
            "Foundation whitespace and character boundaries",
        ));
    };
    let mut flags = v.string(*id)?.bytes();
    let mut start = 0;
    let mut end = 0;
    let mut trailing = false;
    for (i, ch) in s.char_indices() {
        let Some(flag @ b'A'..=b'D') = flags.next() else {
            return Err(Error::InvalidReference);
        };
        if i == 0 && flag & 1 != 0 {
            return Err(Error::InvalidReference);
        }
        let next = i + ch.len_utf8();
        if start == i && flag >= b'C' {
            start = next;
            end = start;
            continue;
        }
        if flag & 1 == 0 {
            trailing = false;
        }
        trailing |= flag >= b'C';
        if !trailing {
            end = next;
        }
    }
    if flags.next().is_some() {
        return Err(Error::InvalidReference);
    }
    Ok(&s[start..end])
}

pub(crate) fn resolve(
    c: &Constants<'_>,
    a: &mut Arena,
    name: &str,
    args: &[Value],
    facts: &[Value],
) -> Result<Value> {
    let v = Values {
        constants: c,
        arena: a,
    };
    let first = args.first().copied().unwrap_or(Null);
    let second = args.get(1).copied().unwrap_or(Null);
    let text = match name {
        "format.languageName" | "format.regionName" | "format.scriptName" => {
            if args.len() > 2
                || !matches!(first,String(id) if (1..=32).contains(&v.string(id)?.len()))
                || second != Null
                    && !matches!(second,String(id) if (1..=64).contains(&v.string(id)?.len()))
            {
                return Ok(Null);
            }
            let value = string_reply(v, facts)?;
            if matches!(value,String(id) if v.string(id)?.is_empty()) {
                return Ok(Null);
            }
            return Ok(value);
        }
        "text.glyphCount" => {
            let source = super::text::text(v, first)?;
            return Ok(match super::emoji::glyph_count(&source) {
                Some(count) => Int(count as i64),
                None => Null,
            });
        }
        "text.rightToLeft" => {
            let source = super::text::text(v, first)?;
            return Ok(Bool(super::text::is_right_to_left(&source)));
        }
        "text.withoutEmoji" => {
            let source = super::text::text(v, first)?;
            if source.is_ascii() {
                return if matches!(first, String(_)) {
                    Ok(first)
                } else {
                    a.string(source.into_owned())
                };
            }
            let [String(id)] = facts else {
                return Err(Error::Unsupported("Unicode emoji properties"));
            };
            match super::emoji::without(&source, v.string(*id)?.as_bytes())? {
                Some(s) => s,
                None if matches!(first, String(_)) => return Ok(first),
                None => source.into_owned(),
            }
        }
        "time.dayStart" => return super::locale::day_start(v, args, facts),
        "time.tzOffset" | "time.dateParts" => {
            let n = v.double(first).filter(|n| n.abs() < 1e12);
            if name == "time.dateParts" && n.is_none() {
                return Ok(Null);
            }
            let utc = name == "time.dateParts" && v.truth(second)?;
            if name == "time.dateParts" && facts.len() == 9 {
                return super::format_host::calendar_fields(c, a, facts, false);
            }
            let offset = if utc {
                0
            } else {
                let [Int(offset)] = facts else {
                    return Err(Error::Unsupported("system timezone"));
                };
                if offset.unsigned_abs() > 86400 {
                    return Err(Error::InvalidReference);
                }
                *offset
            };
            if name == "time.tzOffset" {
                return Ok(Int(offset));
            }
            return super::locale::date_parts(
                c,
                a,
                n.ok_or(Error::InvalidReference)?,
                offset as i32,
                false,
            );
        }
        "text.double" => {
            let [String(id)] = args else { return Ok(Null) };
            let input = v.string(*id)?;
            if input.len() > 1024 {
                return Ok(Null);
            }
            return Ok(super::numeric::parse_double(input)
                .filter(|n| n.is_finite())
                .map_or(Null, Double));
        }
        "text.number" | "text.digits" => {
            let s = super::text::text(v, first)?;
            let properties = if s.is_ascii() {
                s.as_ref()
            } else {
                let [String(id)] = facts else {
                    return Err(Error::Unsupported("Unicode decimal digit values"));
                };
                let props = v.string(*id)?;
                if props.len() > s.len() || !props.bytes().all(|b| b == b'-' || b.is_ascii_digit())
                {
                    return Err(Error::InvalidReference);
                }
                props
            };
            let digits = properties.bytes().filter(u8::is_ascii_digit);
            if name == "text.number" {
                let mut n = None;
                for digit in digits.take(18) {
                    n = Some(n.unwrap_or(0i64) * 10 + i64::from(digit - b'0'));
                }
                return Ok(n.map_or(Null, Int));
            }
            if matches!(first, String(_)) && s.bytes().all(|b| b.is_ascii_digit()) {
                return Ok(first);
            }
            digits.map(char::from).collect()
        }
        "text.find" | "text.replacing" | "text.trimCharacters" => {
            let arity = match name {
                "text.find" => 2,
                "text.replacing" => 3,
                _ => 1,
            };
            if args.len() != arity {
                return Ok(Null);
            }
            let mut texts = [""; 3];
            for (dest, &value) in texts.iter_mut().zip(args) {
                let String(id) = value else { return Ok(Null) };
                *dest = v.string(id)?;
                if dest.encode_utf16().count() > 65536 {
                    return Ok(Null);
                }
            }
            let [s, needle, replacement] = texts;
            if name == "text.find" && needle.is_empty() {
                return Ok(Null);
            }
            if name == "text.replacing" && needle.is_empty() {
                return Ok(first);
            }
            if name == "text.trimCharacters" {
                let trimmed = trimmed(v, s, facts)?;
                if !trimmed.contains('\u{2028}') {
                    if trimmed.len() == s.len() {
                        return Ok(first);
                    }
                    return a.string(trimmed.to_owned());
                }
                return a.string(trimmed.replace('\u{2028}', "\n"));
            }
            if !s.is_ascii() || !needle.is_ascii() || s.contains("\r\n") {
                let find = name == "text.find";
                let value = ranges(v, facts, s, (!find).then_some(replacement))?;
                return match value {
                    MatchResult::Missing => Ok(Null),
                    MatchResult::Original => Ok(first),
                    MatchResult::Index(n) => Ok(Int(n)),
                    MatchResult::Replaced(t) => a.string(t),
                };
            }
            if name == "text.find" {
                return Ok(s.find(needle).map_or(Null, |i| Int(i as i64)));
            }
            {
                let count = s.matches(needle).count();
                if count == 0 || needle == replacement {
                    return Ok(first);
                }
                if s.len() - count * needle.len() + count * replacement.encode_utf16().count()
                    > 65536
                {
                    return Ok(Null);
                }
                s.replace(needle, replacement)
            }
        }
        "format.currency" => {
            let Some(amount) = v.integer(first).filter(|_| (2..=3).contains(&args.len())) else {
                return Ok(Null);
            };
            currency(
                amount,
                &super::text::text(v, second)?,
                args.len() == 3 && v.truth(args[2])?,
            )
        }
        "format.bytes" | "format.duration" | "format.double" | "format.number"
        | "format.percent" | "format.time" | "format.dateTime" => {
            let Some(n) = v.double(first).filter(|n| n.is_finite()) else {
                return Ok(Null);
            };
            match name {
                "format.bytes" => bytes(n),
                "format.duration" => duration(n),
                "format.double" if args.len() == 1 => crate::number::description(n),
                "format.percent" => {
                    let digits = v.integer(second).unwrap_or(0).clamp(0, 4) as usize;
                    format!("{:.digits$}%", n * 100.0)
                }
                "format.number" => {
                    let Some(integer) =
                        super::locale_integer::LocaleInteger::library_number(v, first)
                    else {
                        return Ok(Null);
                    };
                    let [Int(observed), rest @ ..] = facts else {
                        return Err(Error::Unsupported("locale grouping"));
                    };
                    if integer != *observed {
                        return Err(Error::InvalidReference);
                    }
                    return string_reply(v, rest);
                }
                "format.time" if n.abs() < 1e12 => return string_reply(v, facts),
                "format.dateTime" if n.abs() < 1e12 => return named_day(c, a, n, facts),
                _ => return Ok(Null),
            }
        }
        _ if name.starts_with("motion.") => return super::motion::call(c, a, name, args),
        _ => return Err(Error::Unsupported("standard library function")),
    };
    a.string(text)
}

#[cfg(test)]
mod tests {
    use super::call;
    use crate::binary::Constants;
    use crate::model::Value::{Bool, Int, Null};
    use crate::values::Arena;

    #[test]
    fn text_right_to_left_coerces_non_strings_to_false() {
        let constants = Constants::default();
        let mut arena = Arena::default();
        for value in [Null, Int(0), Int(42), Bool(false), Bool(true)] {
            assert_eq!(
                call(&constants, &mut arena, "text.rightToLeft", &[value]),
                Ok(Bool(false))
            );
        }
    }

    #[test]
    fn text_glyph_count_coerces_non_strings() {
        let constants = Constants::default();
        let mut arena = Arena::default();
        for (value, expected) in [
            (Null, Int(0)),
            (Int(42), Int(2)),
            (Bool(true), Int(4)),
        ] {
            assert_eq!(
                call(&constants, &mut arena, "text.glyphCount", &[value]),
                Ok(expected)
            );
        }
    }
}
