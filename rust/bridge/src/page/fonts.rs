use super::frame::Writer;
use loom_render::page_font::Look;
use loom_runtime::{
    environment::{LIMITS, ink_scale, line_limit, positive_width},
    layout::page::span_text,
    model::Value,
    session::packet,
    values::Values,
};

const MOST_LETTERS: usize = 65_536;
const MONOSPACED: u8 = 1;
const DIGITS: u8 = 2;
const WEIGHTED: u8 = 4;
const SIZED: u8 = 8;

struct Asked<'a>(Look<'a>);

impl<'a> Asked<'a> {
    fn name(&self, v: Values<'a>, field: &str) -> Option<&'a str> {
        match self.0.field(field) {
            Value::String(id) => v.string(id).ok(),
            _ => None,
        }
    }

    fn write(&self, v: Values<'a>, text: &str, out: &mut Writer) -> Option<()> {
        let size = v.double(self.0.field("size")).filter(|n| n.is_finite());
        let kern = v.double(self.0.field("kern")).filter(|n| n.is_finite());
        let within = |field, most| self.name(v, field).filter(|name| name.len() <= most).unwrap_or_default();
        let weight = self.name(v, "weight");
        let design = self.name(v, "design").filter(|name| *name != "default").unwrap_or_default();
        let is_on = |field, flag| Some(if v.truth(self.0.field(field)).ok()? { flag } else { 0 });
        let flags = is_on("monospaced", MONOSPACED)?
            | is_on("digits", DIGITS)?
            | if weight.is_some() { WEIGHTED } else { 0 }
            | if size.is_some() { SIZED } else { 0 };
        out.string(text)?;
        out.byte(flags)?;
        out.floats(&[size.map_or(13., |n| n.clamp(1., 200.)), kern.map_or(0., |n| n.clamp(-100., 100.))])?;
        out.string(weight.unwrap_or("regular"))?;
        out.string(if self.0.is_rounded { "rounded" } else { design })?;
        out.string(&self.features(v)?)?;
        out.string(within("name", 128))?;
        out.string(within("style", 64))
    }

    fn features(&self, v: Values<'a>) -> Option<String> {
        let Value::List(tags) = self.0.field("features") else {
            return Some(String::new());
        };
        let tags = v.list(tags).ok()?.iter().filter_map(|&tag| match tag {
            Value::String(id) => v.string(id).ok(),
            _ => None,
        });
        let tags = tags.filter(|tag| tag.len() == 4 && tag.bytes().all(|b| b.is_ascii_alphanumeric()));
        Some(tags.collect::<Vec<_>>().join(","))
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct Room {
    width: f64,
    lines: i64,
}

impl Room {
    pub(crate) fn new(width: f64, lines: i64) -> Self {
        Self { width: positive_width(width).unwrap_or(f64::MAX), lines: line_limit(lines) }
    }
}

pub(crate) fn question(options: u64, data: &[u8]) -> crate::LoomBridgeAnswer {
    crate::bytes(|| {
        packet::value(data, |v, question| {
            let Value::List(question) = question else {
                return None;
            };
            asked(v, options, v.list(question).ok()?)
        })?
    })
}

fn asked(v: Values<'_>, options: u64, question: &[Value]) -> Option<Vec<u8>> {
    let at = |index: usize| question.get(index).copied().unwrap_or(Value::Null);
    let name = match at(0) {
        Value::String(id) => v.string(id).ok()?,
        _ => return None,
    };
    let (source, font) = if name == "text.font" { (Value::Null, at(1)) } else { (at(1), at(2)) };
    let base = Asked(Look::new(v, font).ok()?);
    let markdown = base.name(v, "markdown").filter(|mode| mode.len() <= 16).unwrap_or_default();
    let mut runs = Vec::new();
    let mut is_plain = false;
    let takes_runs = !matches!(name, "text.drawingSize" | "text.containerSize" | "text.ink");
    match source {
        Value::List(items) if takes_runs => {
            let items = v.list(items).ok()?;
            if items.len() > LIMITS.spans {
                return None;
            }
            for &item in items {
                let text = span_text(v, item).ok()?.into_owned();
                if !text.is_empty() {
                    runs.push((text, Asked(base.0.of_run(v, item).ok()?)));
                }
            }
        }
        source => {
            let text = v.text(source).ok()?;
            if !markdown.is_empty() && matches!(name, "text.measure" | "text.size") {
                for (is_bold, text) in weights(&text, markdown != "links", options)? {
                    let mut look = base.0.clone();
                    if is_bold {
                        look.set("weight", look.field("markdown"));
                    }
                    runs.push((text, Asked(look)));
                }
            } else {
                runs.push((text, Asked(base.0.clone())));
                is_plain = true;
            }
        }
    }
    let count = runs.iter().map(|(text, _)| text.encode_utf16().count()).sum::<usize>();
    let scale = match (name, at(3)) {
        ("text.ink", Value::Null) => 0.,
        ("text.ink", scale) => v.double(scale).and_then(ink_scale)?,
        _ => 0.,
    };
    let is_answered = match name {
        "text.ink" => count > 0 && count <= LIMITS.ink,
        "text.lines" | "text.frames" | "text.containerSize" => count <= LIMITS.lines,
        _ => true,
    };
    if !is_answered || runs.len() > LIMITS.spans || !is_plain && count > MOST_LETTERS {
        return None;
    }
    let mut out = Writer(Vec::with_capacity(64 + runs.len() * 64 + count * 3));
    let room = Room::new(v.double(at(3)).unwrap_or(0.), v.integer(at(4)).unwrap_or(0));
    out.floats(&[room.width, scale])?;
    out.u64(room.lines as u64)?;
    out.byte(match base.name(v, "truncation") {
        Some("middle") => 1,
        Some("start") => 2,
        _ => 0,
    })?;
    out.count(runs.len())?;
    for (text, look) in &runs {
        look.write(v, text, &mut out)?;
    }
    Some(out.0)
}

fn weights(text: &str, takes_bold: bool, options: u64) -> Option<Vec<(bool, String)>> {
    let md = loom_text_tools::parse_marked_text(text, takes_bold, crate::markdown::search(options));
    let mut parts = Vec::with_capacity(md.bold.len() * 2 + 1);
    let mut bytes = 0usize;
    let mut units = 0usize;
    let mut anchor = |index| {
        while units < index {
            let ch = md.text.get(bytes..)?.chars().next()?;
            units += ch.len_utf16();
            bytes += ch.len_utf8();
        }
        (units == index).then_some(bytes)
    };
    let mut from = 0;
    for range in &md.bold {
        let start = anchor(range.start)?;
        let end = anchor(range.end)?;
        parts.push((false, md.text[from..start].to_owned()));
        parts.push((true, md.text[start..end].to_owned()));
        from = end;
    }
    parts.push((false, md.text[from..].to_owned()));
    parts.retain(|(_, text)| !text.is_empty());
    Some(parts)
}


#[cfg(test)]
mod tests {
    use super::*;
    use loom_runtime::session::Input::{self, Bool, Double, Int, List, Null, Record, Text};

    type Run = (String, u8, [f64; 2], [String; 5]);

    fn write(value: Input<'_>, out: &mut Writer) -> Option<()> {
        match value {
            Null => out.byte(0),
            Bool(is_on) => out.byte(1 + u8::from(is_on)),
            Int(n) => out.byte(3).and_then(|_| out.u64(n as u64)),
            Double(n) => out.byte(4).and_then(|_| out.floats(&[n])),
            Text(text) => out.byte(5).and_then(|_| out.string(text)),
            List(items) => {
                out.byte(6)?;
                out.count(items.len())?;
                items.iter().try_for_each(|&item| write(item, out))
            }
            Record(fields) => {
                out.fields(fields.len())?;
                fields.iter().try_for_each(|&(name, value)| out.string(name).and_then(|_| write(value, out)))
            }
            Input::Rows(_) => None,
        }
    }

    fn take<'a>(left: &mut &'a [u8], count: usize) -> &'a [u8] {
        let (taken, rest) = left.split_at(count);
        *left = rest;
        taken
    }

    fn text(left: &mut &[u8]) -> String {
        let count = u32::from_le_bytes(take(left, 4).try_into().unwrap());
        String::from_utf8(take(left, count as usize).to_vec()).unwrap()
    }

    fn number(left: &mut &[u8]) -> f64 {
        f64::from_le_bytes(take(left, 8).try_into().unwrap())
    }

    fn ask(question: &[Input<'_>]) -> Option<([f64; 2], u64, u8, Vec<Run>)> {
        let mut data = Writer(b"LPI1".to_vec());
        write(List(question), &mut data)?;
        let answer = packet::value(&data.0, |v, question| match question {
            Value::List(items) => asked(v, 0, v.list(items).ok()?),
            _ => None,
        })??;
        let mut left = &answer[..];
        let sizes = [number(&mut left), number(&mut left)];
        let lines = u64::from_le_bytes(take(&mut left, 8).try_into().unwrap());
        let cut = take(&mut left, 1)[0];
        let count = u32::from_le_bytes(take(&mut left, 4).try_into().unwrap());
        let runs = (0..count).map(|_| {
            let words = text(&mut left);
            let flags = take(&mut left, 1)[0];
            let numbers = [number(&mut left), number(&mut left)];
            (words, flags, numbers, std::array::from_fn(|_| text(&mut left)))
        });
        let runs = runs.collect();
        assert!(left.is_empty());
        Some((sizes, lines, cut, runs))
    }

    fn font(font: Input<'_>) -> Run {
        ask(&[Text("text.font"), font]).unwrap().3.remove(0)
    }

    #[test]
    fn inline_then_nested_attributes_override_the_base() {
        let nested = [("weight", Text("bold")), ("design", Text("serif"))];
        let run = [
            ("text", Text("a")),
            ("weight", Text("medium")),
            ("rounded", Bool(true)),
            ("mono", Bool(false)),
            ("size", Null),
            ("font", Record(&nested)),
        ];
        let rounded = [("text", Text("b")), ("rounded", Bool(true)), ("font", Int(20))];
        let base = [("size", Int(11)), ("monospaced", Bool(true)), ("design", Text("mono"))];
        let runs = ask(&[Text("text.clusters"), List(&[Record(&run), Record(&rounded), Text("c"), Null, Int(4)]), Record(&base)]).unwrap().3;
        let look = |weight: &str, design: &str| [weight, design, "", "", ""].map(String::from);
        assert_eq!(runs[0], ("a".into(), WEIGHTED | SIZED, [11., 0.], look("bold", "serif")));
        assert_eq!(runs[1], ("b".into(), MONOSPACED | SIZED, [20., 0.], look("regular", "rounded")));
        assert_eq!(runs[2], ("c".into(), MONOSPACED | SIZED, [11., 0.], look("regular", "mono")));
        assert_eq!((runs.len(), runs[3].0.as_str()), (4, "4"));
        let styled = |style| [("style", style)];
        for (base, own, nested, expected) in [
            (Text("body"), Null, None, "body"),
            (Text("body"), Text("title"), None, "title"),
            (Text("body"), Text("title"), Some(Text("caption")), "caption"),
            (Text("body"), Text("title"), Some(Null), ""),
            (Null, Int(3), None, ""),
        ] {
            let nested = nested.map(styled);
            let font = nested.as_ref().map_or(Null, |font| Record(font));
            let run = [("text", Text("a")), ("style", own), ("font", font)];
            let runs = ask(&[Text("text.size"), List(&[Record(&run)]), Record(&styled(base))]).unwrap().3;
            assert_eq!(runs[0].3[4], expected);
        }
    }

    #[test]
    fn invalid_font_numbers_keep_defaults_and_explicit_size_is_bounded() {
        let long = "n".repeat(129);
        let run = font(Record(&[("size", Double(f64::INFINITY)), ("kern", Double(f64::NAN)), ("design", Text("default"))]));
        assert_eq!((run.1, run.2, run.3[1].as_str()), (0, [13., 0.], ""));
        let run = font(Record(&[("size", Double(234.5)), ("kern", Int(-123)), ("name", Text(&long)), ("style", Text(&long[..64]))]));
        assert_eq!((run.1, run.2, run.3[3].len(), run.3[4].len()), (SIZED, [200., -100.], 0, 64));
        assert_eq!(font(Text("15")).2, [15., 0.]);
        let tags = [Text("tnum"), Text("bad tag"), Int(3), Text("cv09")];
        assert_eq!(font(Record(&[("features", List(&tags))])).3[2], "tnum,cv09");
    }

    #[test]
    fn a_question_without_an_answer_has_no_runs() {
        let long = "a".repeat(LIMITS.lines + 1);
        let spans = vec![Text("a"); LIMITS.spans + 1];
        for name in ["text.lines", "text.frames", "text.containerSize"] {
            assert!(ask(&[Text(name), Text(&long), Null]).is_none(), "{name}");
            assert_eq!(ask(&[Text(name), Text(&long[1..]), Null]).unwrap().3[0].0.len(), LIMITS.lines);
        }
        assert!(ask(&[Text("text.measure"), Text(&long), Null]).is_some());
        assert!(ask(&[Text("text.measure"), List(&spans), Null]).is_none());
        assert!(ask(&[Text("text.measure"), List(&spans[1..]), Null]).is_some());
        for (text, scale, is_answered) in [("", Null, false), ("a", Null, true), ("a", Int(2), true), ("a", Int(16), true), ("a", Double(16.5), false), ("a", Int(0), false), ("a", Int(-1), false), ("a", Double(f64::NAN), false), (&long, Null, false)] {
            assert_eq!(ask(&[Text("text.ink"), Text(text), Null, scale]).is_some(), is_answered);
        }
    }

    #[test]
    fn marked_words_are_bold_only_where_a_size_is_asked() {
        let base = [("size", Int(13)), ("markdown", Text("semibold")), ("truncation", Text("middle"))];
        let ask = |name| ask(&[Text(name), Text("a **b** c"), Record(&base), Int(-4), Int(2)]).unwrap();
        let ([width, _], lines, cut, runs) = ask("text.size");
        assert_eq!((width, lines, cut), (f64::MAX, 2, 1));
        let words: Vec<_> = runs.iter().map(|run| (run.0.as_str(), run.3[0].as_str())).collect();
        assert_eq!(words, [("a ", "regular"), ("b", "semibold"), (" c", "regular")]);
        assert_eq!(ask("text.frames").3[0].0, "a **b** c");
    }
}
