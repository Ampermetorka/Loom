use crate::values::Values;
use crate::writer::Writer;
use crate::{Limits, tag};
use loom_wire_bytes::json::{Number, NumberMode, Scanner, ValueStart};
use std::borrow::Cow;

pub fn json(input: &[u8], limits: Limits, requires_record: bool, unique_keys: bool) -> Option<Vec<u8>> {
    if input.len() > limits.input_bytes {
        return None;
    }
    let text = str::from_utf8(input).ok()?;
    let mut parser = Parser {
        scanner: Scanner::from_text(text, true),
        remaining: limits.nodes,
        widget_state: limits == Limits::WIDGET_STATE,
        requires_record,
        unescaped: String::new(),
        end: input.len(),
        writer: Writer::new(limits.nodes.min(input.len().div_ceil(2)), 0),
    };
    parser.scanner.skip_whitespace();
    if requires_record && parser.scanner.byte() != Some(b'{') {
        return None;
    }
    parser.value(limits.depth)?;
    parser.scanner.skip_whitespace();
    if !parser.scanner.is_at_end() {
        return None;
    }
    let (nodes, edges) = parser.writer.into_parts();
    let (reply, has_repeated_keys) = Values::new(&nodes, &edges, text, &parser.unescaped).sorted(false);
    (!unique_keys || !has_repeated_keys).then_some(reply)
}

struct Parser<'a> {
    scanner: Scanner<'a>,
    remaining: usize,
    widget_state: bool,
    requires_record: bool,
    unescaped: String,
    end: usize,
    writer: Writer,
}

impl Parser<'_> {
    fn value(&mut self, depth: usize) -> Option<()> {
        self.remaining = self.remaining.checked_sub(1)?;
        let mut start = self.scanner.clone();
        match self.scanner.read_value_start(depth > 0 || self.requires_record, NumberMode::SafeIntegers, false)? {
            ValueStart::Null => self.writer.node(tag::NULL, 0, 0, 0),
            ValueStart::Bool(flag) => self.writer.node(if flag { tag::YES } else { tag::NO }, 0, 0, 0),
            ValueStart::Number(Number::Int(mut integer)) => {
                if self.widget_state
                    && integer.unsigned_abs() >= 1 << 53
                    && let Some(Number::Int(exact)) = start.read_number(NumberMode::ExactIntegers)
                {
                    integer = exact;
                }
                self.writer.node(tag::INT, 0, 0, integer as u64);
            }
            ValueStart::Number(Number::Double(number)) => self.writer.node(tag::DOUBLE, 0, 0, number.to_bits()),
            ValueStart::String(text) => {
                let [start, size] = self.text(text);
                self.writer.node(tag::STRING, start, size, 0);
            }
            ValueStart::Array => self.members(tag::LIST, b']', depth)?,
            ValueStart::Object => self.members(tag::RECORD, b'}', depth)?,
        }
        Some(())
    }

    fn members(&mut self, tag: u32, close: u8, depth: usize) -> Option<()> {
        let place = self.writer.open();
        let mut is_ended = self.scanner.take(close);
        while !is_ended {
            let key = if tag == tag::RECORD { self.key()? } else { [0, 0] };
            self.value(depth.checked_sub(1)?)?;
            self.writer.child(key);
            is_ended = self.scanner.take_container_end(close, true)?;
        }
        self.writer.close(tag, place);
        Some(())
    }

    fn key(&mut self) -> Option<[u32; 2]> {
        let key = self.scanner.read_string(false)?;
        let place = self.text(key);
        self.scanner.take_member_separator().then_some(place)
    }

    fn text(&mut self, text: Cow<str>) -> [u32; 2] {
        let start = match &text {
            Cow::Borrowed(text) => self.scanner.cursor() - 1 - text.len(),
            Cow::Owned(text) => {
                self.unescaped.push_str(text);
                self.end + self.unescaped.len() - text.len()
            }
        };
        [start as u32, text.len() as u32]
    }
}
