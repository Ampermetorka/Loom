use std::borrow::Borrow;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::ops::Deref;
use std::rc::Rc;

#[derive(Clone)]
pub(crate) enum Text<'a> {
    Borrowed(&'a str),
    Shared(Rc<str>),
}

impl Deref for Text<'_> {
    type Target = str;

    fn deref(&self) -> &str {
        match self {
            Self::Borrowed(text) => text,
            Self::Shared(text) => text,
        }
    }
}

impl AsRef<str> for Text<'_> {
    fn as_ref(&self) -> &str {
        self
    }
}

impl<'a> From<&'a str> for Text<'a> {
    fn from(text: &'a str) -> Self {
        Self::Borrowed(text)
    }
}

impl From<String> for Text<'_> {
    fn from(text: String) -> Self {
        Self::Shared(text.into())
    }
}

impl fmt::Display for Text<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self)
    }
}

impl PartialEq for Text<'_> {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl Eq for Text<'_> {}

impl PartialOrd for Text<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Text<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        (**self).cmp(&**other)
    }
}

impl Borrow<str> for Text<'_> {
    fn borrow(&self) -> &str {
        self
    }
}

impl Hash for Text<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (**self).hash(state);
    }
}

impl PartialEq<str> for Text<'_> {
    fn eq(&self, other: &str) -> bool {
        &**self == other
    }
}

impl PartialEq<&str> for Text<'_> {
    fn eq(&self, other: &&str) -> bool {
        &**self == *other
    }
}

macro_rules! names {
    ($($name:ident = $text:literal),+ $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq)]
        pub(crate) enum Name { $($name),+ }

        impl Name {
            pub fn known(text: &str) -> Option<Self> {
                match text {
                    $($text => Some(Self::$name),)+
                    _ => None,
                }
            }

            pub fn text(self) -> &'static str {
                match self {
                    $(Self::$name => $text,)+
                }
            }
        }
    };
}

names!(
    Id = "id",
    Class = "class",
    Style = "style",
    Href = "href",
    XlinkHref = "xlink:href",
    ViewBox = "viewBox",
    PreserveAspectRatio = "preserveAspectRatio",
    X = "x",
    Y = "y",
    Width = "width",
    Height = "height",
    Transform = "transform",
    TransformOrigin = "transform-origin",
    TransformBox = "transform-box",
    Display = "display",
    Visibility = "visibility",
    Overflow = "overflow",
    Opacity = "opacity",
    Color = "color",
    Fill = "fill",
    FillOpacity = "fill-opacity",
    FillRule = "fill-rule",
    ClipRule = "clip-rule",
    ClipPath = "clip-path",
    ClipPathUnits = "clipPathUnits",
    Filter = "filter",
    Mask = "mask",
    PaintOrder = "paint-order",
    FontSize = "font-size",
    Stroke = "stroke",
    StrokeOpacity = "stroke-opacity",
    StrokeWidth = "stroke-width",
    StrokeLinecap = "stroke-linecap",
    StrokeLinejoin = "stroke-linejoin",
    StrokeMiterlimit = "stroke-miterlimit",
    StrokeDasharray = "stroke-dasharray",
    StrokeDashoffset = "stroke-dashoffset",
    Marker = "marker",
    MarkerStart = "marker-start",
    MarkerMid = "marker-mid",
    MarkerEnd = "marker-end",
    D = "d",
    PathLength = "pathLength",
    Points = "points",
    R = "r",
    Rx = "rx",
    Ry = "ry",
    Cx = "cx",
    Cy = "cy",
    X1 = "x1",
    Y1 = "y1",
    X2 = "x2",
    Y2 = "y2",
    Fx = "fx",
    Fy = "fy",
    Fr = "fr",
    GradientUnits = "gradientUnits",
    GradientTransform = "gradientTransform",
    SpreadMethod = "spreadMethod",
    Offset = "offset",
    StopColor = "stop-color",
    StopOpacity = "stop-opacity",
);

const FEW: usize = 32;

#[derive(Clone, Default)]
pub(crate) struct Others<'a> {
    few: Vec<(Text<'a>, Text<'a>)>,
    many: BTreeMap<Text<'a>, Text<'a>>,
}

impl<'a> Others<'a> {
    fn find(&self, key: &str) -> Result<usize, usize> {
        self.few.binary_search_by(|(k, _)| k.as_ref().cmp(key))
    }

    pub fn get(&self, key: &str) -> Option<&Text<'a>> {
        match self.find(key) {
            Ok(at) => Some(&self.few[at].1),
            Err(_) => self.many.get(key),
        }
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub fn insert(&mut self, key: Text<'a>, value: Text<'a>) {
        if self.few.len() == FEW {
            self.many.extend(self.few.drain(..));
        }
        if !self.many.is_empty() {
            self.many.insert(key, value);
            return;
        }
        match self.find(&key) {
            Ok(at) => self.few[at].1 = value,
            Err(at) => {
                if self.few.is_empty() {
                    self.few.reserve_exact(1);
                }
                self.few.insert(at, (key, value));
            }
        }
    }

    pub fn keys(&self) -> impl Iterator<Item = &Text<'a>> {
        self.iter().map(|(k, _)| k)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&Text<'a>, &Text<'a>)> {
        self.few.iter().map(|(k, v)| (k, v)).chain(&self.many)
    }

    pub fn len(&self) -> usize {
        self.few.len() + self.many.len()
    }

    pub fn is_empty(&self) -> bool {
        self.few.is_empty() && self.many.is_empty()
    }
}

#[derive(Default)]
pub(crate) struct Attributes<'a> {
    present: u64,
    pub folded_bytes: usize,
    values: Vec<(Name, Text<'a>)>,
    pub others: Others<'a>,
}

impl Clone for Attributes<'_> {
    fn clone(&self) -> Self {
        let mut values = Vec::with_capacity(self.values.len() + 4);
        values.extend(self.values.iter().cloned());
        Self {
            present: self.present,
            folded_bytes: self.folded_bytes,
            values,
            others: self.others.clone(),
        }
    }
}

impl<'a> Attributes<'a> {
    pub fn reusing(values: Vec<(Name, Text<'a>)>) -> Self {
        Self {
            values,
            ..Self::default()
        }
    }

    pub fn settle(&mut self, spare: &mut Vec<(Name, Text<'a>)>) {
        let mut exact = Vec::with_capacity(self.values.len());
        exact.append(&mut self.values);
        *spare = std::mem::replace(&mut self.values, exact);
    }

    pub fn for_each(&self, mut visit: impl FnMut(&str, &str)) {
        for (name, value) in &self.values {
            visit(name.text(), value);
        }
        for (name, value) in self.others.iter() {
            visit(name, value);
        }
    }

    pub fn count(&self) -> usize {
        self.values.len() + self.others.len()
    }

    pub fn steps(&self, extra: usize) -> usize {
        let known: usize = self.values.iter().map(|(_, v)| 1 + v.len()).sum();
        let others: usize = self.others.iter().map(|(k, v)| 1 + k.len() + v.len()).sum();
        1 + ((extra
            + self.folded_bytes
            + known
            + others
            + self.get(Name::Style).map_or(0, str::len))
            >> 2)
    }

    pub fn get(&self, name: Name) -> Option<&str> {
        if self.present >> name as u64 & 1 == 0 {
            return None;
        }
        self.values
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v.as_ref())
    }

    pub fn text(&self, name: Name) -> Option<&Text<'a>> {
        self.values.iter().find(|(n, _)| *n == name).map(|(_, v)| v)
    }

    pub fn set(&mut self, name: Name, value: impl Into<Text<'a>>) {
        match self.values.iter_mut().find(|(n, _)| *n == name) {
            Some(slot) => slot.1 = value.into(),
            None => self.values.push((name, value.into())),
        }
        self.present |= 1 << name as u64;
    }

    pub fn remove(&mut self, name: Name) {
        self.values.retain(|(n, _)| *n != name);
        self.present &= !(1 << name as u64);
    }

    pub fn named(&self, name: &str) -> Option<&str> {
        match Name::known(name) {
            Some(known) => self.get(known),
            None => self.others.get(name).map(AsRef::as_ref),
        }
    }

    pub fn set_named(&mut self, name: Text<'a>, value: Text<'a>) {
        match Name::known(&name) {
            Some(known) => self.set(known, value),
            None => {
                self.others.insert(name, value);
            }
        }
    }
}

impl PartialEq<Text<'_>> for String {
    fn eq(&self, other: &Text<'_>) -> bool {
        **self == **other
    }
}
