use super::{
    color::cube_root_inputs,
    format_batch::FormatBatch,
    format_host::{duration, file_size},
    locale::midnight,
    locale_integer::LocaleInteger,
};
use crate::{
    environment::Query,
    host::LibraryCall,
    model::Value,
    session::Input::{self, Bool, Double, Int, Null, Text},
    values::{Error, Result, Values},
};
use std::{
    borrow::Cow,
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError},
};

const DECIMAL: i64 = 1;
const CURRENCY: i64 = 2;
const PERCENT: i64 = 3;
const TEMPLATE: i64 = 5;

#[derive(Clone, Copy)]
#[repr(u8)]
enum Question {
    Number,
    Date,
    Clock,
    Template,
    Relative,
    Size,
    Duration,
    Separators,
    Name,
    Offset,
    Day,
    DayStart,
    Iso,
    ZoneName,
    Roots,
    Digits,
    Place,
}

#[derive(Default)]
struct Kept {
    texts: HashMap<(i64, [i64; 3]), Option<String>>,
    integers: HashMap<i64, Option<Arc<LocaleInteger>>>,
}

impl Kept {
    fn keep(&mut self, key: (i64, [i64; 3]), text: &Option<String>) {
        if self.texts.len() >= 4096 {
            self.texts.clear();
        }
        self.texts.insert(key, text.clone());
    }
}

fn kept() -> MutexGuard<'static, Kept> {
    static KEPT: LazyLock<Mutex<Kept>> = LazyLock::new(Default::default);
    KEPT.lock().unwrap_or_else(PoisonError::into_inner)
}

fn words(text: &Option<String>) -> Input<'_> {
    text.as_deref().map_or(Null, Text)
}

struct Look<'a> {
    pattern: Option<&'a str>,
    styles: [i64; 2],
    calendar: i64,
}

fn skeleton(source: &str) -> Cow<'_, str> {
    if source.contains('w') { Cow::Borrowed(source) } else { Cow::Owned(source.replace('Y', "y")) }
}

fn styles(name: &str) -> Option<[i64; 2]> {
    Some(match name {
        "short" => [1, 0],
        "medium" => [2, 0],
        "long" => [3, 0],
        "full" => [4, 0],
        "time" => [0, 1],
        "dateTime" => [2, 1],
        "shortDateTime" => [1, 1],
        "longDateTime" => [3, 1],
        "mediumDateTime" | "dateTimeSeconds" => [2, 2],
        _ => return None,
    })
}

pub trait SystemHost {
    fn ask(&self, question: u8, arguments: &[Input<'_>], read: &mut dyn FnMut(&[Input<'_>])) -> Result<()>;
}

#[derive(Clone, Copy)]
struct System<'a>(&'a dyn SystemHost);

fn integer<T: TryFrom<i64>>(value: Input<'_>) -> Option<T> {
    if let Int(n) = value { n.try_into().ok() } else { None }
}

impl System<'_> {
    fn ask<R>(
        self,
        question: Question,
        arguments: &[Input<'_>],
        read: impl FnOnce(&[Input<'_>]) -> Option<R>,
    ) -> Result<R> {
        let (mut read, mut answer) = (Some(read), None);
        self.0.ask(question as u8, arguments, &mut |reply| answer = read.take().and_then(|read| read(reply)))?;
        answer.ok_or(Error::InvalidReference)
    }

    fn text(self, question: Question, arguments: &[Input<'_>]) -> Result<Option<String>> {
        self.ask(question, arguments, |reply| match *reply {
            [Text(text)] => Some(Some(text.to_owned())),
            [] | [Null] => Some(None),
            _ => None,
        })
    }

    fn place(self, locale: Input<'_>) -> Result<i64> {
        self.ask(Question::Place, &[locale], |reply| integer(*reply.first()?))
    }

    fn keep(self, place: i64, key: [i64; 3], make: impl FnOnce() -> Result<Option<String>>) -> Result<Option<String>> {
        if let Some(text) = kept().texts.get(&(place, key)) {
            return Ok(text.clone());
        }
        let text = make()?;
        kept().keep((place, key), &text);
        Ok(text)
    }

    fn whole(self, number: i64, locale: Input<'_>) -> Result<Option<String>> {
        let place = self.place(locale)?;
        let known = kept().integers.get(&place).cloned();
        let format = match known {
            Some(format) => format,
            None => {
                let samples: Vec<_> = [locale].into_iter().chain(LocaleInteger::samples().map(Int)).collect();
                let format = self.ask(Question::Digits, &samples, |reply| {
                    let [first, further, Text(separator), texts @ ..] = reply else {
                        return None;
                    };
                    let texts = texts
                        .iter()
                        .map(|&text| if let Text(text) = text { Some(text) } else { None })
                        .collect::<Option<Vec<_>>>()?;
                    Some(LocaleInteger::new(integer(*first)?, integer(*further)?, separator, &texts).map(Arc::new))
                })?;
                let mut kept = kept();
                if kept.integers.len() >= 64 {
                    kept.integers.clear();
                }
                kept.integers.insert(place, format.clone());
                format
            }
        };
        if let Some(text) =
            format.as_ref().and_then(|format| Some(format.text(Value::Int(number), &mut [0; 256])?.to_owned()))
        {
            return Ok(Some(text));
        }
        self.text(Question::Number, &[Int(number), Int(DECIMAL), locale, Null, Null])
    }

    fn duration(self, seconds: f64) -> Result<Option<String>> {
        let system = |seconds: f64| self.text(Question::Duration, &[Double(seconds), Bool(false)]);
        if seconds >= 86_370. {
            return system(seconds);
        }
        let place = self.place(Null)?;
        let piece = |seconds: i64| self.keep(place, [0, seconds, 0], || system(seconds as f64));
        let [large, small] = duration(seconds);
        if large == 0 || small == 0 {
            return piece(large + small);
        }
        let units = [if large >= 3600 { 3600 } else { 60 }, if small >= 60 { 60 } else { 1 }];
        let joiner = self.keep(place, [1, units[0], units[1]], || {
            let (Some(first), Some(last), Some(both)) =
                (piece(units[0])?, piece(units[1])?, piece(units[0] + units[1])?)
            else {
                return Ok(None);
            };
            Ok(both.strip_prefix(&first).and_then(|rest| rest.strip_suffix(&last)).map(str::to_owned))
        })?;
        let Some(joiner) = joiner else {
            return piece(large + small);
        };
        Ok(piece(large)?.zip(piece(small)?).map(|(first, last)| first + &joiner + &last))
    }

    fn size(self, bytes: Input<'_>, count: f64, exponent: usize) -> Result<Option<String>> {
        let system = || {
            self.ask(Question::Size, &[Double(count), Int(exponent as i64), Null, bytes], |reply| match *reply {
                [] | [Null] => Some((None, false)),
                [Text(text)] => Some((Some(text.to_owned()), false)),
                [Text(text), Bool(exact)] => Some((Some(text.to_owned()), exact)),
                _ => None,
            })
        };
        let tenths = count * 10.;
        let nearest = tenths.round();
        if (tenths - nearest).abs() >= 0.499_999 || nearest >= 1e9 {
            return Ok(system()?.0);
        }
        let key = (self.place(Null)?, [2 + exponent as i64, count.round() as i64, nearest as i64]);
        if let Some(text) = kept().texts.get(&key) {
            return Ok(text.clone());
        }
        let (text, exact) = system()?;
        if !exact {
            kept().keep(key, &text);
        }
        Ok(text)
    }

    fn template(self, source: &str, locale: Input<'_>) -> Result<Option<String>> {
        self.text(Question::Template, &[Text(&skeleton(source)), locale])
    }

    fn date(self, seconds: f64, look: Look<'_>, locale: Input<'_>, zone: Input<'_>) -> Result<Option<String>> {
        let ask = |pattern: Option<&str>| {
            let [date, time] = look.styles;
            let arguments =
                [Double(seconds), pattern.map_or(Null, Text), Int(date), Int(time), Int(look.calendar), locale, zone];
            self.ask(Question::Date, &arguments, |reply| match *reply {
                [Null] => Some((None, false)),
                [Text(text)] => Some((Some(text.to_owned()), false)),
                [Text(text), Bool(moved)] => Some((Some(text.to_owned()), moved)),
                _ => None,
            })
        };
        let (text, moved) = ask(look.pattern)?;
        let Some(pattern) = look.pattern.filter(|pattern| moved && pattern.contains(['z', 'v', 'V'])) else {
            return Ok(text);
        };
        if look.styles[0] == TEMPLATE {
            let Some(pattern) = self.template(pattern, locale)? else {
                return Ok(None);
            };
            return self.date(seconds, Look { pattern: Some(&pattern), styles: [0, 0], ..look }, locale, zone);
        }
        let named = replacing(pattern, |field| {
            let field = zone_field(field)?;
            self.text(Question::ZoneName, &[Int(field), Double(seconds), locale, zone]).ok()?
        });
        Ok(ask(Some(&named))?.0)
    }

    fn offset(self, seconds: Option<f64>, zone: Input<'_>) -> Result<Option<i64>> {
        self.ask(Question::Offset, &[seconds.map_or(Null, Double), zone], |reply| match *reply {
            [Int(offset)] => Some(Some(offset)),
            [Null] => Some(None),
            _ => None,
        })
    }

    fn row(self, values: Values<'_>, query: &Query<'_>, batch: &mut FormatBatch) -> Result<()> {
        let argument = |i: usize| query.arguments.get(i).copied().unwrap_or(Value::Null);
        let name = |i: usize| match argument(i) {
            Value::String(id) => values.string(id).ok(),
            _ => None,
        };
        let number = |i: usize| values.double(argument(i)).ok_or(Error::InvalidReference);
        let locale = |i: usize| name(i).map_or(Null, |name| Text(if is_plain(name) { name } else { "und" }));
        let zone = |i: usize| name(i).map_or(Null, Text);
        let fraction_digits = || values.integer(argument(1)).map_or(Null, |digits| Int(digits.clamp(0, 12)));
        let instant = || {
            let seconds = values.lookup(argument(0), "seconds")?;
            values.double(seconds).ok_or(Error::InvalidReference)
        };
        let exact = || Ok(if let Value::Int(number) = argument(0) { Int(number) } else { Double(number(0)?) });
        let text = match query.opcode {
            55 => match (argument(0), fraction_digits()) {
                (Value::Int(number), Null) => self.whole(number, Null)?,
                (_, digits) => self.text(Question::Number, &[exact()?, Int(DECIMAL), Null, Null, digits])?,
            },
            56 => self.text(Question::Number, &[exact()?, Int(CURRENCY), Null, zone(1), Null])?,
            85 => {
                self.text(Question::Number, &[Double(number(0)?), Int(PERCENT), locale(2), Null, fraction_digits()])?
            }
            57 => {
                let mut look = Look { pattern: None, styles: [2, 0], calendar: 0 };
                let made;
                match argument(1) {
                    Value::Null => {}
                    Value::String(id) => {
                        let source = values.string(id)?;
                        if let Some(styles) = styles(source) {
                            look.styles = styles;
                        } else {
                            made = skeleton(source);
                            look = Look { pattern: Some(&made), styles: [TEMPLATE, 0], ..look };
                        }
                    }
                    option => {
                        let field = |name: &str| match values.lookup(option, name) {
                            Ok(Value::String(id)) => values.string(id).ok(),
                            _ => None,
                        };
                        look.pattern = field("pattern");
                        look.styles = field("style").and_then(styles).unwrap_or(look.styles);
                        look.calendar = i64::from(field("calendar").is_some());
                    }
                }
                self.date(number(0)?, look, locale(2), zone(3))?
            }
            58 => self.text(Question::Relative, &[Double(number(0)?), Double(number(1)?)])?,
            59 => {
                let (count, exponent) = file_size(number(0)?);
                let Some(label) = self.size(exact()?, count, exponent)? else {
                    return batch.push(&[Null]);
                };
                return batch.push(&[Double(count), Int(exponent as i64), Text(&label)]);
            }
            60 if name(1) == Some("full") => self.text(Question::Duration, &[Double(number(0)?), Bool(true)])?,
            60 => self.duration(number(0)?)?,
            66 => self.text(Question::Iso, &[Double(instant()?), Text(name(1).unwrap_or("UTC"))])?,
            67 => {
                let day = [Double(instant()?), Text(name(1).unwrap_or("UTC"))];
                return self.ask(Question::Day, &day, |reply| Some(batch.push(reply)))?;
            }
            75 => {
                let [l, m, s] = cube_root_inputs(values, argument(0))?.map(Double);
                return self.ask(Question::Roots, &[l, m, s], |reply| {
                    let &[x, y, z] = reply else { return None };
                    Some(batch.push(&[l, m, s, x, y, z]))
                })?;
            }
            81 => return batch.push(&[self.offset(Some(number(0)?), zone(1))?.map_or(Null, Int)]),
            82 => {
                let look = Look { pattern: None, styles: [0, 1], calendar: 0 };
                self.date(number(0)? * 3600. + number(1)? * 60., look, locale(2), Text("UTC"))?
            }
            83 => self.template("j", locale(0))?,
            84 => self.template(name(0).ok_or(Error::InvalidReference)?, locale(1))?,
            86 => {
                let code = name(0).ok_or(Error::InvalidReference)?.to_ascii_uppercase();
                let named = |locale| {
                    self.ask(Question::Name, &[Int(0), Text(&code), locale], |reply| match *reply {
                        [] => Some(None),
                        [Null] => Some(Some(None)),
                        [Text(text)] => Some(Some(Some(text.to_owned()))),
                        _ => None,
                    })
                };
                let Some(own) = named(locale(1))? else {
                    return batch.push(&[Null]);
                };
                return batch.push(&[words(&own), words(&named(Text("en"))?.flatten())]);
            }
            87 | 102 => {
                return self.ask(
                    Question::Separators,
                    &[if query.opcode == 87 { Null } else { locale(1) }],
                    |reply| {
                        let &[short, decimal, grouping] = reply else { return Some(batch.push(&[Null])) };
                        Some(if query.opcode == 87 { batch.push(&[decimal, grouping]) } else { batch.push(&[short]) })
                    },
                )?;
            }
            103 => {
                let calendar = if name(4) == Some("current") { 2 } else { 0 };
                self.date(number(0)?, Look { pattern: name(1), styles: [0, 0], calendar }, locale(2), zone(3))?
            }
            _ => return Err(Error::Unsupported("missing native formatter")),
        };
        batch.push(&[words(&text)])
    }

    fn library(self, name: &str, args: &[Value], call: &mut LibraryCall<'_, '_>) -> Result<()> {
        let values = call.values();
        let first = args.first().copied().unwrap_or(Value::Null);
        let seconds = values.double(first).filter(|seconds| seconds.abs() < 1e12);
        match name {
            "format.time" | "format.dateTime" => {
                let seconds = seconds.ok_or(Error::InvalidReference)?;
                let text = self.text(Question::Clock, &[Double(seconds), Bool(name == "format.dateTime")])?;
                call.finish(name, args, &[words(&text)])
            }
            "format.number" => {
                let number = LocaleInteger::library_number(values, first).ok_or(Error::InvalidReference)?;
                let text = self.whole(number, Bool(true))?;
                call.finish(name, args, &[Int(number), words(&text)])
            }
            "format.languageName" | "format.regionName" | "format.scriptName" => {
                let kind = if name == "format.languageName" {
                    1
                } else if name == "format.regionName" {
                    2
                } else {
                    3
                };
                let given = match args.get(1) {
                    Some(&given @ Value::String(_)) => Some(values.text(given)?),
                    _ => None,
                };
                let locale = given.as_deref().map_or(Bool(false), Text);
                let text = self.text(Question::Name, &[Int(kind), Text(&values.text(first)?), locale])?;
                call.finish(name, args, &[words(&text)])
            }
            "time.tzOffset" | "time.dateParts" => {
                let offset = self.offset(seconds, Bool(true))?.ok_or(Error::InvalidReference)?;
                call.finish(name, args, &[Int(offset)])
            }
            "time.dayStart" => {
                let fields: Vec<_> = args.iter().filter_map(|&field| values.integer(field)).collect();
                let &[year, month, day] = &fields[..] else {
                    return Err(Error::InvalidReference);
                };
                if let Some(midnight) = midnight(year, month, day) {
                    let offset =
                        |seconds: i64| self.offset(Some(seconds as f64), Bool(true))?.ok_or(Error::InvalidReference);
                    let (before, after) = (offset(midnight - 86400)?, offset(midnight + 86400)?);
                    if before == after {
                        return call.finish(name, args, &[Int(before), Int(after)]);
                    }
                }
                self.ask(Question::DayStart, &[Int(year), Int(month), Int(day)], |reply| {
                    Some(call.finish(name, args, reply))
                })?
            }
            _ => Ok(()),
        }
    }
}

pub fn system_fields(
    host: &dyn SystemHost,
    values: Values<'_>,
    query: &Query<'_>,
    batch: &mut FormatBatch,
) -> Result<()> {
    System(host).row(values, query, batch)
}

pub fn system_library(host: &dyn SystemHost, name: &str, args: &[Value], call: &mut LibraryCall<'_, '_>) -> Result<()> {
    System(host).library(name, args, call)
}

fn is_plain(name: &str) -> bool {
    if cfg!(target_vendor = "apple") {
        return true;
    }
    let plain = |tag: &str| tag.len() <= 8 && !tag.contains(['=', '.', '@']);
    let (base, keyword) = name.split_once('@').map_or((name, None), |(s, k)| (s, Some(k)));
    let (name_part, encoding) = base.split_once('.').map_or((base, None), |(s, e)| (s, Some(e)));
    let mut tags = name_part.split(['-', '_']);
    if tags.next().is_none_or(|s| s.len() < 2 || !plain(s)) || !tags.all(plain) {
        return false;
    }
    if let Some(encoding) = encoding {
        let mut parts = encoding.split('-');
        if encoding.contains('_') || parts.clone().count() > 2 || !parts.all(|s| !s.is_empty() && plain(s)) {
            return false;
        }
    }
    keyword.is_none_or(|keyword| {
        let mut pair = keyword.split('=');
        pair.clone().count() == 2 && pair.all(|s| !s.is_empty() && !s.contains(['@', '.']))
    })
}

fn zone_field(field: &str) -> Option<i64> {
    Some(match field {
        "z" | "zz" | "zzz" => 1,
        "v" => 2,
        "vvvv" => 3,
        "V" => 4,
        "VV" => 5,
        "VVV" => 6,
        "VVVV" => 7,
        _ if field.starts_with('z') => 8,
        _ => return None,
    })
}

fn replacing(source: &str, mut replace: impl FnMut(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut literal = String::new();
    let mut quoted = false;
    let flush = |out: &mut String, literal: &mut String| {
        let quotes = !literal.bytes().all(|b| b == b'\'');
        if quotes {
            out.push('\'');
        }
        out.push_str(literal);
        if quotes {
            out.push('\'');
        }
        literal.clear();
    };
    let mut iter = source.char_indices().peekable();
    while let Some((start, c)) = iter.next() {
        if c == '\'' {
            if iter.next_if(|&(_, v)| v == '\'').is_some() {
                literal.push_str("''");
            } else {
                quoted = !quoted;
            }
        } else if quoted || !c.is_ascii_alphabetic() {
            literal.push(c);
        } else {
            while iter.next_if(|&(_, v)| v == c).is_some() {}
            let end = iter.peek().map_or(source.len(), |&(i, _)| i);
            let field = &source[start..end];
            if let Some(text) = replace(field) {
                literal.push_str(&text.replace('\'', "''"));
            } else {
                flush(&mut out, &mut literal);
                out.push_str(field);
            }
        }
    }
    flush(&mut out, &mut literal);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

    type Say<'a> = &'a mut dyn FnMut(&[Input<'_>]);

    impl<F: Fn(u8, &[Input<'_>], Say<'_>)> SystemHost for F {
        fn ask(&self, question: u8, arguments: &[Input<'_>], read: Say<'_>) -> Result<()> {
            self(question, arguments, read);
            Ok(())
        }
    }

    #[test]
    fn rounded_file_sizes_share_one_text_and_ties_ask_the_system() {
        static ASKED: AtomicUsize = AtomicUsize::new(0);
        fn host(question: u8, arguments: &[Input<'_>], say: Say<'_>) {
            match question {
                16 => say(&[Int(2001)]),
                5 => say(&[Text(&(ASKED.fetch_add(1, Relaxed) + 1).to_string())]),
                _ => {}
            }
        }
        let text = |count: f64, exponent: usize| System(&host).size(Double(count), count, exponent).unwrap().unwrap();
        for (count, exponent, expected) in [
            (1.31, 2, "1"),
            (1.34, 2, "1"),
            (1.31, 3, "2"),
            (1.25, 2, "3"),
            (1.25, 2, "4"),
            (1.46, 2, "5"),
            (1.54, 2, "6"),
        ] {
            assert_eq!(text(count, exponent), expected, "{count} {exponent}");
        }
        for tenths in 0..600 {
            text(f64::from(tenths) / 10., 2);
        }
        assert_eq!(text(59.9, 2), ASKED.load(Relaxed).to_string());
    }

    #[test]
    fn a_file_size_that_depends_on_every_byte_is_not_shared() {
        fn host(question: u8, arguments: &[Input<'_>], say: Say<'_>) {
            match (question, arguments) {
                (16, _) => say(&[Int(2004)]),
                (5, [_, _, Null, Int(bytes)]) => say(&[Text(&bytes.to_string()), Bool(true)]),
                _ => {}
            }
        }
        for bytes in [1_234, 1_200, i64::MAX, 1_234] {
            let (count, exponent) = file_size(bytes as f64);
            assert_eq!(System(&host).size(Int(bytes), count, exponent).unwrap().unwrap(), bytes.to_string());
        }
    }

    #[test]
    fn whole_numbers_are_written_without_a_question_for_each() {
        static ASKED: AtomicUsize = AtomicUsize::new(0);
        fn host(question: u8, arguments: &[Input<'_>], say: Say<'_>) {
            match (question, arguments) {
                (16, _) => return say(&[Int(2005)]),
                (15, [_, samples @ ..]) => {
                    let texts: Vec<_> =
                        samples.iter().map(|sample| integer::<i64>(*sample).unwrap().to_string()).collect();
                    let fields: Vec<_> =
                        [Int(0), Int(0), Text(",")].into_iter().chain(texts.iter().map(|text| Text(text))).collect();
                    say(&fields);
                }
                _ => {}
            }
            ASKED.fetch_add(1, Relaxed);
        }
        for number in -500..500 {
            assert_eq!(System(&host).whole(number, Null).unwrap().unwrap(), number.to_string());
        }
        assert_eq!(ASKED.load(Relaxed), 1);
    }

    fn spoken(seconds: i64, joiner: &str) -> String {
        let seconds = if seconds >= 3600 && seconds % 3600 >= 60 { (seconds + 30) / 60 * 60 } else { seconds };
        let parts = [(seconds / 3600, "h"), (seconds / 60 % 60, "min"), (seconds % 60, "s")];
        let shown: Vec<_> =
            parts.iter().filter(|part| part.0 > 0).map(|(count, unit)| format!("{count} {unit}")).collect();
        if shown.is_empty() { "0 s".into() } else { shown.join(joiner) }
    }

    #[test]
    fn a_duration_is_joined_from_the_pieces_of_its_language() {
        static ASKED: AtomicUsize = AtomicUsize::new(0);
        fn host(question: u8, arguments: &[Input<'_>], say: Say<'_>) {
            match (question, arguments) {
                (16, _) => say(&[Int(2002)]),
                (6, [Double(seconds), Bool(false)]) => {
                    ASKED.fetch_add(1, Relaxed);
                    say(&[Text(&spoken(*seconds as i64, " und "))]);
                }
                _ => {}
            }
        }
        for seconds in 0..86_370 {
            assert_eq!(
                System(&host).duration(seconds as f64 + 0.9).unwrap().unwrap(),
                spoken(seconds, " und "),
                "{seconds}"
            );
        }
        assert!(ASKED.load(Relaxed) < 200, "{ASKED:?}");
        assert_eq!(System(&host).duration(86_370.).unwrap().unwrap(), "24 h");
    }

    #[test]
    fn a_language_that_changes_its_words_is_asked_for_the_whole_duration() {
        fn host(question: u8, arguments: &[Input<'_>], say: Say<'_>) {
            match (question, arguments) {
                (16, _) => say(&[Int(2003)]),
                (6, [Double(seconds), Bool(false)]) => {
                    let text = spoken(*seconds as i64, " + ");
                    say(&[Text(&if text.contains('+') { text.to_uppercase() } else { text })]);
                }
                _ => {}
            }
        }
        assert_eq!(System(&host).duration(75.).unwrap().unwrap(), "1 MIN + 15 S");
        assert_eq!(System(&host).duration(60.).unwrap().unwrap(), "1 min");
    }

    #[test]
    fn a_zone_the_formatter_does_not_know_is_named_by_the_system() {
        fn host(question: u8, arguments: &[Input<'_>], say: Say<'_>) {
            match (question, arguments) {
                (1, [_, Text(pattern), ..]) => say(&[Text(pattern), Bool(true)]),
                (3, [Text("Hmmz"), Text("en")]) => say(&[Text("HH:mm z")]),
                (13, [Int(1), Double(5.), Text("en"), Text("US/Eastern")]) => say(&[Text("EST")]),
                _ => {}
            }
        }
        let shown = |pattern, style| {
            let look = Look { pattern: Some(pattern), styles: [style, 0], calendar: 0 };
            System(&host).date(5., look, Text("en"), Text("US/Eastern")).unwrap().unwrap()
        };
        assert_eq!(shown("HH:mm z", 0), "HH':'mm' EST'");
        assert_eq!(shown("HH:mm", 0), "HH:mm");
        assert_eq!(shown("Hmmz", TEMPLATE), "HH':'mm' EST'");
        assert_eq!(shown("Hmm", TEMPLATE), "Hmm");
    }

    #[test]
    fn a_pattern_keeps_its_quoted_text_and_its_other_fields() {
        let named = |field: &str| (field.len() < 5 && field.starts_with('z')).then(|| format!("<{field}>"));
        for (pattern, expected) in [
            ("HH:mm z", "HH':'mm' <z>'"),
            ("z", "'<z>'"),
            ("'z' z", "'z <z>'"),
            ("'at'z'o'", "'at<z>o'"),
            ("z''z", "'<z>''<z>'"),
            ("'o''clock' zzzz", "'o''clock <zzzz>'"),
            ("vv O", "vv' 'O"),
            ("d MMM", "d' 'MMM"),
            ("z 'open", "'<z> open'"),
            ("''yy z", "''yy' <z>'"),
            ("HH''mm", "HH''mm"),
            ("HH''''", "HH''''"),
            ("z\u{301}h", "'<z>\u{301}'h"),
            ("'\u{301}'h", "'\u{301}'h"),
            ("HH 'z' zzzzz", "HH' z 'zzzzz"),
        ] {
            assert_eq!(replacing(pattern, named), expected, "{pattern}");
        }
        assert_eq!(replacing("h z", |field| (field == "z").then(|| "o'clock".to_owned())), "h' o''clock'");
    }

    #[test]
    fn only_the_fields_that_name_a_zone_are_asked_for() {
        for (field, code) in [
            ("z", Some(1)),
            ("zz", Some(1)),
            ("zzz", Some(1)),
            ("v", Some(2)),
            ("vvvv", Some(3)),
            ("V", Some(4)),
            ("VV", Some(5)),
            ("VVV", Some(6)),
            ("VVVV", Some(7)),
            ("zzzz", Some(8)),
            ("y", None),
            ("Z", None),
            ("vv", None),
        ] {
            assert_eq!(zone_field(field), code, "{field}");
        }
    }

    #[test]
    #[cfg(not(target_vendor = "apple"))]
    fn a_language_of_a_wrong_shape_is_not_given_to_the_system() {
        for name in [
            "en_US",
            "zh-Hans_CN",
            "sr_Latn_RS",
            "es-419",
            "en_US_POSIX",
            "en-US-u-hc-h23",
            "en-US-u-nu-latn",
            "ru_RU.UTF-8",
            "ar@numbers=arab",
            "de_DE@calendar=buddhist",
        ] {
            assert!(is_plain(name), "{name}");
        }
        for name in ["en@numbers=", "en..utf", "abcdefghijkl", "x-abcdefghijklmnop", "=u-a=", "und_u_nu@x=a=b"] {
            assert!(!is_plain(name), "{name}");
        }
        assert!(super::super::locale::locale_name("en_US.UTF-8"));
        assert!(!super::super::locale::locale_name("en US"));
    }
}
