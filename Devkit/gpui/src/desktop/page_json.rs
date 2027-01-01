use super::inherited;
use loom_wire_bytes::json::{Number, NumberMode, Scanner, ValueStart};
use std::borrow::Cow;

const DEPTH: usize = 512;

pub struct Json<'a> {
    source: &'a str,
    start: ValueStart<'a>,
}

pub struct Parts<'a>(Vec<(Cow<'a, str>, Json<'a>)>);

fn value<'a>(scanner: &mut Scanner<'a>, text: &'a str, depth: usize) -> Option<Json<'a>> {
    let from = scanner.cursor();
    let start = scanner.read_value_start(depth > 0, NumberMode::Exact, false)?;
    if matches!(start, ValueStart::Array | ValueStart::Object) {
        parts(scanner, text, &start, depth - 1, &mut |_, _| {})?;
    }
    Some(Json { source: &text[from..scanner.cursor()], start })
}

fn parts<'a>(scanner: &mut Scanner<'a>, text: &'a str, open: &ValueStart, depth: usize, each: &mut impl FnMut(Cow<'a, str>, Json<'a>)) -> Option<()> {
    let is_object = *open == ValueStart::Object;
    let close = if is_object { b'}' } else { b']' };
    if scanner.take(close) {
        return Some(());
    }
    loop {
        let name = if is_object { scanner.read_string(false)? } else { Cow::Borrowed("") };
        if is_object && !scanner.take_member_separator() {
            return None;
        }
        each(name, value(scanner, text, depth)?);
        if scanner.take_container_end(close, false)? {
            return Some(());
        }
    }
}

impl<'a> Parts<'a> {
    pub fn read(text: &'a str) -> Option<Self> {
        Self::inside(text, ValueStart::Object)
    }

    fn inside(text: &'a str, open: ValueStart) -> Option<Self> {
        let (mut scanner, mut found) = (Scanner::from_text(text, false), Vec::new());
        scanner.skip_whitespace();
        scanner.read_value_start(true, NumberMode::Exact, false).filter(|start| *start == open)?;
        parts(&mut scanner, text, &open, DEPTH - 1, &mut |name, value| found.push((name, value)))?;
        scanner.skip_whitespace();
        scanner.is_at_end().then_some(Self(found))
    }

    #[cfg(any(target_os = "linux", test))]
    pub fn without(&self, dropped: &[&str]) -> String {
        let kept = self.0.iter().filter(|(name, _)| !dropped.contains(&name.as_ref()));
        kept.map(|(name, value)| format!("{}:{}", quoted(name), value.source)).collect::<Vec<_>>().join(",")
    }

    #[cfg(any(target_os = "windows", test))]
    pub fn sorted(&self) -> Vec<(String, String)> {
        let mut found: Vec<_> = self.0.iter().map(|(name, value)| (name.to_string(), value.source())).collect();
        found.sort();
        found
    }

    pub fn get(&self, wanted: &str) -> Option<&Json<'a>> {
        let (_, found) = self.0.iter().rev().find(|(name, _)| name == wanted)?;
        (found.start != ValueStart::Null).then_some(found)
    }

    pub(super) fn first(&self, wanted: &str) -> Option<&Json<'a>> {
        self.0.iter().find(|(name, _)| name == wanted).map(|(_, found)| found)
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub fn list(&self, name: &str) -> Vec<Json<'a>> {
        self.get(name).and_then(Json::items).unwrap_or_default()
    }

    pub fn text(&self, name: &str) -> Option<String> {
        self.get(name)?.text()
    }

    pub fn flag(&self, name: &str) -> Option<bool> {
        match self.get(name)?.start {
            ValueStart::Bool(flag) => Some(flag),
            _ => None,
        }
    }

    #[cfg(any(target_os = "linux", test))]
    pub fn number(&self, name: &str) -> f64 {
        self.get(name).and_then(Json::double).unwrap_or_default()
    }
}

impl<'a> Json<'a> {
    pub(super) fn items(&self) -> Option<Vec<Self>> {
        let list = Parts::inside(self.source, ValueStart::Array)?;
        Some(list.0.into_iter().map(|(_, value)| value).collect())
    }

    pub fn parts(&self) -> Option<Parts<'a>> {
        Parts::read(self.source)
    }

    pub fn double(&self) -> Option<f64> {
        match self.start {
            ValueStart::Number(Number::Int(number)) => Some(number as f64),
            ValueStart::Number(Number::Double(number)) => Some(number),
            _ => None,
        }
    }

    pub fn whole(&self) -> Option<i64> {
        match self.start {
            ValueStart::Number(Number::Int(number)) => Some(number),
            _ => None,
        }
    }

    pub fn text(&self) -> Option<String> {
        match &self.start {
            ValueStart::String(text) => Some(text.to_string()),
            _ => None,
        }
    }

    pub fn source(&self) -> String {
        self.source.to_owned()
    }
}

pub fn quoted(text: &str) -> String {
    let mut quoted = String::new();
    inherited::quoted(text, &mut quoted);
    quoted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broken_text_is_refused() {
        for text in ["", "{", "[]", r#"{"a"}"#, r#"{"a":1} 2"#, r#"{"a":[1,]}"#, r#"{"a":[}"#] {
            assert!(Parts::read(text).is_none(), "{text}");
        }
        assert!(Parts::read(" {} ").is_some());
    }

    #[test]
    fn a_text_as_deep_as_swift_reads_is_read_and_a_deeper_one_is_refused() {
        let nested = |depth: usize| format!("{{\"a\":{}{}}}", "[".repeat(depth - 1), "]".repeat(depth - 1));
        for depth in [2, 128, DEPTH] {
            assert!(Parts::read(&nested(depth)).is_some(), "{depth}");
        }
        for depth in [DEPTH + 1, 100_000] {
            assert!(Parts::read(&nested(depth)).is_none(), "{depth}");
        }
        assert!(Parts::read(&format!("{{\"a\":{}", "[".repeat(100_000))).is_none());
    }
}
