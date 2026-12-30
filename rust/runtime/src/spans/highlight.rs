use crate::model::Value;
use crate::values::{Result, Values};

struct Piece<'a> {
    text: &'a str,
    color: Option<&'a str>,
}
fn pieces(v: Values<'_>, value: Value) -> Result<Option<Vec<Piece<'_>>>> {
    let Value::List(range) = value else {
        return Ok(None);
    };
    let items = v.list(range)?;
    if items.is_empty() {
        return Ok(None);
    }
    let mut out = Vec::new();
    let mut bytes = 0;
    for &value in items {
        let Value::Record(id) = value else {
            return Ok(None);
        };
        let (keys, fields) = v.record(id)?;
        let (mut text, mut color) = (None, None);
        let (mut background, mut zero_padding) = (false, false);
        for (&key, &field) in keys.iter().zip(fields) {
            match (v.string(key)?, field) {
                ("text", Value::String(id)) => text = Some(v.string(id)?),
                ("color" | "background" | "backgroundPadding", Value::Null) => (),
                ("color", Value::String(id)) => {
                    color = Some(v.string(id)?).filter(|s| !s.is_empty())
                }
                ("background", Value::String(id)) => background = !v.string(id)?.is_empty(),
                ("backgroundPadding", Value::Int(0) | Value::Double(0.0)) => zero_padding = true,
                _ => return Ok(None),
            }
        }
        if background && !zero_padding {
            return Ok(None);
        }
        let Some(text) = text else { return Ok(None) };
        if !text.is_empty() {
            bytes += text.len();
            if bytes > 4096 {
                return Ok(None);
            }
            out.push(Piece { text, color });
        }
    }
    Ok(Some(out))
}

fn borders(pieces: &[Piece<'_>]) -> bool {
    let mut units = 0;
    let mut last_plain = false;
    for (i, piece) in pieces.iter().enumerate() {
        let border = i > 0 && pieces[i - 1].color != piece.color;
        if border && !last_plain {
            return false;
        }
        for (offset, c) in piece.text.char_indices() {
            last_plain = match c as u32 {
                0x20..=0x7e | 0xa0..=0xac | 0xae..=0xff | 0x410..=0x44f => true,
                0x3000..=0xefff | 0x1f000..=0x1ffff => false,
                _ => return false,
            };
            if border && offset == 0 && !last_plain {
                return false;
            }
            units += c.len_utf16();
            if units > 1024 {
                return false;
            }
        }
    }
    true
}
pub(crate) fn paint_only(v: Values<'_>, old: Value, new: Value) -> Result<bool> {
    let (Some(old), Some(new)) = (pieces(v, old)?, pieces(v, new)?) else {
        return Ok(false);
    };
    if !old
        .iter()
        .flat_map(|p| p.text.bytes())
        .eq(new.iter().flat_map(|p| p.text.bytes()))
    {
        return Ok(false);
    }
    Ok((old.len() <= 1 || borders(&old)) && (new.len() == 1 && old.len() > 1 || borders(&new)))
}

#[cfg(test)]
mod tests {
    use crate::{
        binary::Constants,
        builtins::spans::markdown::compose,
        model::Value,
        session::Input,
        span_storage::highlight_change,
        values::{Arena, Values},
    };

    type Fields<'a> = Vec<(&'a str, Input<'a>)>;

    fn plain(text: &str) -> Vec<Fields<'_>> {
        vec![vec![("text", Input::Text(text))]]
    }

    fn padded<'a>([start, middle, end]: [&'a str; 3], padding: Option<i64>) -> Vec<Fields<'a>> {
        let mut mark = vec![
            ("text", Input::Text(middle)),
            ("color", Input::Text("accent")),
            ("background", Input::Text("accent@0.15")),
        ];
        mark.extend(padding.map(|padding| ("backgroundPadding", Input::Int(padding))));
        vec![vec![("text", Input::Text(start))], mark, vec![("text", Input::Text(end))]]
    }

    fn marked(parts: [&str; 3]) -> Vec<Fields<'_>> {
        padded(parts, Some(0))
    }

    fn records<'a>(items: &'a [Fields<'a>]) -> Vec<Input<'a>> {
        items.iter().map(|fields| Input::Record(fields)).collect()
    }

    fn only_repaints(old: &[Fields<'_>], new: &[Fields<'_>]) -> bool {
        highlight_change(Input::List(&records(old)), Input::List(&records(new))).unwrap()
    }

    #[test]
    fn a_mark_that_moves_no_letter_only_repaints() {
        for (old, new) in [
            (plain("Station Hall"), marked(["", "Sta", "tion Hall"])),
            (marked(["", "Sta", "tion Hall"]), marked(["", "Stat", "ion Hall"])),
            (marked(["", "Stat", "ion Hall"]), plain("Station Hall")),
            (plain("Привет мир"), marked(["При", "вет", " мир"])),
            (plain("Chloé Dubois"), marked(["Chl", "oé", " Dubois"])),
            (plain("日本語 station"), marked(["日本語 ", "sta", "tion"])),
            (plain("👍🏽 station"), marked(["👍🏽 ", "sta", "tion"])),
            (plain(""), plain("")),
        ] {
            assert!(only_repaints(&old, &new), "{new:?}");
        }
    }

    #[test]
    fn a_change_that_can_move_letters_lays_the_text_out_again() {
        let station = |field| vec![vec![("text", Input::Text("Station")), field], vec![("text", Input::Text(" Hall"))]];
        let (long, rest) = ("a".repeat(1025), "a".repeat(1024));
        for (old, new) in [
            (plain("👍🏽station"), marked(["👍🏽", "sta", "tion"])),
            (plain("station👍🏽"), marked(["", "station", "👍🏽"])),
            (plain("عندما نلتقي"), marked(["عندما ", "نلتقي", ""])),
            (plain("cafe\u{301} station"), marked(["cafe\u{301} ", "sta", "tion"])),
            (plain("line1\nline2"), marked(["line", "1\nli", "ne2"])),
            (plain("Station Hall"), padded(["", "Sta", "tion Hall"], None)),
            (plain("Station Hall"), padded(["", "Sta", "tion Hall"], Some(2))),
            (plain("Station Hall"), marked(["", "Sta", "tion Hall!"])),
            (plain("Station Hall"), station(("weight", Input::Text("bold")))),
            (plain("Station Hall"), station(("italic", Input::Bool(true)))),
            (plain("Station Hall"), station(("link", Input::Text("mailto:a@example.com")))),
            (plain("Station Hall"), station(("spoiler", Input::Bool(true)))),
            (plain(&long), marked(["", "a", &rest])),
        ] {
            assert!(!only_repaints(&old, &new), "{new:?}");
        }
    }

    #[test]
    fn spans_that_were_already_read_are_laid_out_again() {
        let constants = Constants::default();
        let mut arena = Arena::default();
        let old = Input::List(&records(&plain("Station"))).value(&constants, &mut arena).unwrap();
        let old = compose(&constants, &mut arena, old, "", Value::Null, "").unwrap();
        assert!(matches!(old, Value::Spans(_)));
        let new = Input::List(&records(&marked(["", "Sta", "tion"]))).value(&constants, &mut arena).unwrap();
        assert!(!super::paint_only(Values { constants: &constants, arena: &arena }, old, new).unwrap());
    }
}
