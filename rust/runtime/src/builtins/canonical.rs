use crate::model::Value::{self, *};
use crate::values::{Error, Result, STATE_BYTES, Values};
use std::borrow::Cow;
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct Forms(BTreeMap<std::string::String, std::string::String>);
impl Forms {
    pub(crate) fn new(
        pairs: impl IntoIterator<Item = (std::string::String, std::string::String)>,
    ) -> Result<Self> {
        let mut forms = BTreeMap::new();
        let mut remaining = STATE_BYTES;
        for (source, canonical) in pairs {
            remaining = remaining
                .checked_sub(source.len() + canonical.len() + 2 * size_of::<std::string::String>())
                .ok_or(Error::Limit("Unicode forms"))?;
            if forms.insert(source, canonical).is_some() {
                return Err(Error::InvalidReference);
            }
        }
        Ok(Self(forms))
    }
    pub(crate) fn key<'a>(&'a self, s: &'a str) -> Cow<'a, str> {
        self.spelling(s)
    }
    pub(super) fn spelling<'a>(&'a self, s: &'a str) -> Cow<'a, str> {
        if s.is_ascii() {
            Cow::Borrowed(s)
        } else if let Some(canonical) = self.0.get(s) {
            Cow::Borrowed(canonical)
        } else {
            loom_strings::canonical(s)
        }
    }
    pub(super) fn normalized<'a>(&'a self, text: Cow<'a, str>) -> Cow<'a, str> {
        match text {
            Cow::Borrowed(s) => self.spelling(s),
            Cow::Owned(s) if s.is_ascii() => Cow::Owned(s),
            Cow::Owned(s) => {
                if let Some(canonical) = self.0.get(&s) {
                    return Cow::Borrowed(canonical);
                }
                match loom_strings::canonical(&s) {
                    Cow::Borrowed(_) => Cow::Owned(s),
                    Cow::Owned(result) => Cow::Owned(result),
                }
            }
        }
    }
    pub(super) fn same(&self, a: &str, b: &str) -> bool {
        if self.0.is_empty() {
            loom_strings::equal(a, b)
        } else {
            a == b || self.spelling(a) == self.spelling(b)
        }
    }
    pub(crate) fn equal(&self, v: Values<'_>, a: Value, b: Value) -> Result<bool> {
        self.value(v, a, b, true, &mut (1 << 20), 0)
    }
    fn value(
        &self,
        v: Values<'_>,
        a: Value,
        b: Value,
        numeric: bool,
        left: &mut usize,
        depth: usize,
    ) -> Result<bool> {
        if depth > 128 || *left == 0 {
            return Err(Error::Limit("comparison"));
        }
        *left -= 1;
        let (xs, ys) = match (a, b) {
            (String(a), String(b)) => return Ok(self.same(v.string(a)?, v.string(b)?)),
            (List(a), List(b)) => (v.list(a)?, v.list(b)?),
            (Record(a), Record(b)) => {
                let (ak, av) = v.record(a)?;
                let (bk, bv) = v.record(b)?;
                if ak.len() != bk.len() {
                    return Ok(false);
                }
                for (&x, &y) in ak.iter().zip(bk) {
                    if !self.same(v.string(x)?, v.string(y)?) {
                        return Ok(false);
                    }
                }
                (av, bv)
            }
            (Spans(x), Spans(y)) => {
                if x == y {
                    return Ok(true);
                }
                let (x, y) = (v.spans(x)?, v.spans(y)?);
                if x.plain != y.plain
                    || x.runs.len() != y.runs.len()
                    || !self.same(v.string(x.text)?, v.string(y.text)?)
                {
                    return Ok(false);
                }
                for (a, b) in x.runs.iter().zip(y.runs) {
                    if (a.location, a.length) != (b.location, b.length)
                        || !v.equal(
                            v.lookup(a.attributes, "link")?,
                            v.lookup(b.attributes, "link")?,
                        )?
                        || !self.value(v, a.attributes, b.attributes, false, left, depth + 1)?
                    {
                        return Ok(false);
                    }
                }
                return Ok(true);
            }
            (Int(_), Double(_)) | (Double(_), Int(_)) if numeric => return v.equal(a, b),
            _ => return Ok(a == b),
        };
        if xs.len() != ys.len() {
            return Ok(false);
        }
        for (&x, &y) in xs.iter().zip(ys) {
            if !self.value(v, x, y, false, left, depth + 1)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::Forms;
    use crate::binary::Constants;
    use crate::model::Value;
    use crate::values::{Arena, Values};
    use std::borrow::Cow;
    use std::sync::Arc;

    #[test]
    fn key_prefers_host_forms_and_falls_back_to_loom_strings_canonical() {
        let forms = Forms::new([("e\u{301}".to_owned(), "host-e".to_owned())]).unwrap();

        let ascii = forms.key("plain");
        assert!(matches!(ascii, Cow::Borrowed("plain")));

        let overridden = forms.key("e\u{301}");
        assert!(matches!(overridden, Cow::Borrowed("host-e")));

        assert_eq!(forms.key("cafe\u{301}").as_ref(), "caf\u{e9}");
        assert_eq!(forms.key("\u{1100}\u{1161}").as_ref(), "\u{ac00}");
        assert_eq!(forms.key("\u{037e}").as_ref(), ";");
        assert_eq!(forms.key("\u{438}\u{306}").as_ref(), "\u{439}");

        let constants = Constants::default();
        let mut arena = Arena::default();
        arena.forms = Some(Arc::new(forms));
        let cafe_id = match arena.push_text("cafe\u{301}").unwrap() {
            Value::String(id) => id,
            _ => panic!("expected string value"),
        };
        let override_id = match arena.push_text("e\u{301}").unwrap() {
            Value::String(id) => id,
            _ => panic!("expected string value"),
        };
        let hangul_id = match arena.push_text("\u{1100}\u{1161}").unwrap() {
            Value::String(id) => id,
            _ => panic!("expected string value"),
        };
        let values = Values {
            constants: &constants,
            arena: &arena,
        };

        assert_eq!(values.canonical("plain").unwrap().as_ref(), "plain");
        assert_eq!(values.canonical("e\u{301}").unwrap().as_ref(), "host-e");
        assert_eq!(values.canonical("cafe\u{301}").unwrap().as_ref(), "caf\u{e9}");
        assert_eq!(values.canonical("\u{037e}").unwrap().as_ref(), ";");
        assert_eq!(values.canonical("\u{438}\u{306}").unwrap().as_ref(), "\u{439}");

        assert_eq!(values.key(override_id).unwrap().as_ref(), "host-e");
        assert_eq!(values.key(cafe_id).unwrap().as_ref(), "caf\u{e9}");
        assert_eq!(values.key(hangul_id).unwrap().as_ref(), "\u{ac00}");
    }
}
