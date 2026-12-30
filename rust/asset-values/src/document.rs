use crate::record::sorted;
use loom_wire_bytes::json::{Number, NumberMode, Scanner, ValueStart};
use std::borrow::Cow;

pub const NULL: u8 = 0;
pub const NO: u8 = 1;
pub const YES: u8 = 2;
pub const INT: u8 = 3;
pub const DOUBLE: u8 = 4;
pub const STRING: u8 = 5;
pub const LIST: u8 = 6;
pub const RECORD: u8 = 18;

const LENGTH_BYTES: usize = 4;
const MOST_NODES: usize = 2_000_000;
const DEEPEST: usize = 48;
const MOST_LAYOUTS: usize = 1_024;
const WIDEST_LAYOUT: usize = 64;
const MOST_SIBLINGS: usize = 16;

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub nodes: usize,
    pub depth: usize,
    pub unique_keys: bool,
    pub is_strict: bool,
}

#[derive(Default)]
struct Layout<'a> {
    key: &'a str,
    name: Cow<'a, str>,
    shorter: usize,
    width: usize,
    first_longer: usize,
    next_sibling: usize,
    shape: Option<Shape>,
}

struct Shape {
    id: u32,
    order: Option<Vec<u32>>,
}

struct Reader<'a> {
    text: &'a str,
    scanner: Scanner<'a>,
    limits: Limits,
    layouts: Vec<Layout<'a>>,
    shapes: Vec<u8>,
    shape_count: u32,
    values: Vec<u8>,
    starts: Vec<usize>,
    moved: Vec<u8>,
}

pub fn read(bytes: &[u8], limits: Limits) -> Option<Vec<u8>> {
    if !(1..=MOST_NODES).contains(&limits.nodes) || !(1..=DEEPEST).contains(&limits.depth) {
        return None;
    }
    let text = str::from_utf8(bytes).ok()?;
    let mut values = Vec::with_capacity(text.len() + 64);
    values.resize(LENGTH_BYTES, 0);
    let mut reader = Reader {
        text,
        scanner: Scanner::from_text(text, true),
        limits,
        layouts: vec![Layout::default()],
        shapes: Vec::new(),
        shape_count: 0,
        values,
        starts: Vec::new(),
        moved: Vec::new(),
    };
    reader.scanner.skip_whitespace();
    reader.value(limits.depth)?;
    reader.scanner.skip_whitespace();
    if !reader.scanner.is_at_end() {
        return None;
    }
    let mut packet = reader.values;
    let length = (packet.len() - LENGTH_BYTES) as u32;
    packet[..LENGTH_BYTES].copy_from_slice(&length.to_le_bytes());
    packet.extend_from_slice(&reader.shape_count.to_le_bytes());
    packet.extend_from_slice(&reader.shapes);
    Some(packet)
}

fn put_text(output: &mut Vec<u8>, text: &str) {
    output.extend_from_slice(&(text.len() as u32).to_le_bytes());
    output.extend_from_slice(text.as_bytes());
}

impl<'a> Reader<'a> {
    #[inline(always)]
    fn value(&mut self, depth: usize) -> Option<()> {
        self.limits.nodes = self.limits.nodes.checked_sub(1)?;
        let numbers = if self.limits.is_strict { NumberMode::Exact } else { NumberMode::ExactIntegers };
        match self.scanner.read_value_start(depth > 0, numbers, false)? {
            ValueStart::Null => self.values.push(NULL),
            ValueStart::Bool(is_set) => self.values.push(if is_set { YES } else { NO }),
            ValueStart::String(text) => {
                self.values.push(STRING);
                put_text(&mut self.values, &text);
            }
            ValueStart::Number(Number::Int(number)) => self.number(INT, number as u64),
            ValueStart::Number(Number::Double(number)) => self.number(DOUBLE, number.to_bits()),
            ValueStart::Array => self.list(depth - 1)?,
            ValueStart::Object => self.record(depth - 1)?,
        }
        Some(())
    }

    fn number(&mut self, tag: u8, bits: u64) {
        let mut bytes = [tag; 9];
        bytes[1..].copy_from_slice(&bits.to_le_bytes());
        self.values.extend_from_slice(&bytes);
    }

    fn open(&mut self, tag: u8) -> usize {
        self.values.extend_from_slice(&[tag, 0, 0, 0, 0]);
        self.values.len()
    }

    fn close(&mut self, start: usize, count: u32) {
        self.values[start - 4..start].copy_from_slice(&count.to_le_bytes());
    }

    fn has_ended(&mut self, close: u8) -> Option<bool> {
        self.scanner.take_container_end(close, !self.limits.is_strict)
    }

    #[inline(never)]
    fn list(&mut self, depth: usize) -> Option<()> {
        let start = self.open(LIST);
        let mut count = 0;
        let mut has_ended = self.scanner.take(b']');
        while !has_ended {
            self.value(depth)?;
            count += 1;
            has_ended = self.has_ended(b']')?;
        }
        self.close(start, count);
        Some(())
    }

    #[inline(never)]
    fn record(&mut self, depth: usize) -> Option<()> {
        let start = self.open(RECORD);
        let first = self.starts.len();
        let mut layout = 0;
        let mut others = Vec::new();
        let mut has_ended = self.scanner.take(b'}');
        while !has_ended {
            let longer = if others.is_empty() { self.longer(layout)? } else { None };
            match longer {
                Some(longer) => layout = longer,
                None => others.push(self.scanner.read_string(false)?),
            }
            if !self.scanner.take_member_separator() {
                return None;
            }
            self.starts.push(self.values.len());
            self.value(depth)?;
            has_ended = self.has_ended(b'}')?;
        }
        let known = if others.is_empty() { self.layouts[layout].shape.take() } else { None };
        let shape = match known {
            Some(shape) => shape,
            None => self.shape(layout, &others)?,
        };
        self.close(start, shape.id);
        if let Some(order) = &shape.order {
            self.sort(&order[..], first);
        }
        self.starts.truncate(first);
        if others.is_empty() {
            self.layouts[layout].shape = Some(shape);
        }
        Some(())
    }

    fn sort(&mut self, order: &[u32], first: usize) {
        let starts = &self.starts[first..];
        self.moved.clear();
        for &place in order {
            let place = place as usize;
            let end = starts.get(place + 1).copied().unwrap_or(self.values.len());
            self.moved.extend_from_slice(&self.values[starts[place]..end]);
        }
        self.values.truncate(starts[0]);
        self.values.append(&mut self.moved);
    }

    fn shape(&mut self, layout: usize, others: &[Cow<'a, str>]) -> Option<Shape> {
        let mut names: Vec<&str> = others.iter().rev().map(|name| &**name).collect();
        let mut layout = &self.layouts[layout];
        while layout.width > 0 {
            names.push(&layout.name);
            layout = &self.layouts[layout.shorter];
        }
        names.reverse();
        let members = sorted(names.len(), |place| names[place as usize], false);
        if (self.limits.unique_keys || self.limits.is_strict) && members.len() < names.len() {
            return None;
        }
        self.shapes.extend_from_slice(&(members.len() as u32).to_le_bytes());
        members.iter().for_each(|member| put_text(&mut self.shapes, names[member.key as usize]));
        self.shape_count += 1;
        let is_sorted = members.len() == names.len() && members.is_sorted_by_key(|member| member.child);
        let order = (!is_sorted).then(|| members.iter().map(|member| member.child).collect());
        Some(Shape { id: self.shape_count - 1, order })
    }

    fn longer(&mut self, layout: usize) -> Option<Option<usize>> {
        let mut previous = None;
        let mut candidate = self.layouts[layout].first_longer;
        let mut siblings = 0;
        while candidate != 0 {
            let longer = &self.layouts[candidate];
            if self.scanner.take_all(longer.key.as_bytes()) {
                return Some(Some(candidate));
            }
            previous = Some(candidate);
            candidate = longer.next_sibling;
            siblings += 1;
        }
        let width = self.layouts[layout].width;
        let index = self.layouts.len();
        if siblings >= MOST_SIBLINGS || index >= MOST_LAYOUTS || width >= WIDEST_LAYOUT {
            return Some(None);
        }
        let start = self.scanner.cursor();
        let name = self.scanner.read_string(false)?;
        let key = &self.text[start..self.scanner.cursor()];
        match previous {
            Some(previous) => self.layouts[previous].next_sibling = index,
            None => self.layouts[layout].first_longer = index,
        }
        self.layouts.push(Layout { key, name, shorter: layout, width: width + 1, ..Layout::default() });
        Some(Some(index))
    }
}
