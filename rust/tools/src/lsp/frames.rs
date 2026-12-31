use std::io::{self, Write};

pub const HEADER_LIMIT: usize = 4096;
pub const MESSAGE_LIMIT: usize = 8 << 20;

#[derive(Debug, PartialEq, Eq)]
pub enum Item {
    Message(Vec<u8>),
    TooLarge(usize),
    Broken,
}

#[derive(Default)]
pub struct Frames {
    header: Vec<u8>,
    length: Option<usize>,
    body: Vec<u8>,
    skip: usize,
    broken: bool,
}

fn length(header: &[u8]) -> Option<usize> {
    for line in String::from_utf8_lossy(header).split("\r\n") {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if name.eq_ignore_ascii_case("content-length") && !value.is_empty() {
            return usize::try_from(
                value
                    .trim_matches(|c: char| c == '\t' || c == ' ' || c == '\u{a0}')
                    .parse::<isize>()
                    .ok()?,
            )
            .ok();
        }
    }
    None
}

impl Frames {
    pub fn is_broken(&self) -> bool {
        self.broken
    }

    pub fn append(&mut self, mut data: &[u8], mut receive: impl FnMut(Item)) {
        while !self.broken && !data.is_empty() {
            if self.skip != 0 {
                let count = self.skip.min(data.len());
                self.skip -= count;
                data = &data[count..];
                continue;
            }
            if let Some(length) = self.length {
                let take = (length - self.body.len()).min(data.len());
                self.body.extend_from_slice(&data[..take]);
                data = &data[take..];
                if self.body.len() == length {
                    self.length = None;
                    receive(Item::Message(std::mem::take(&mut self.body)));
                }
                continue;
            }
            let mut end = None;
            for (i, &b) in data
                .iter()
                .take(HEADER_LIMIT + 4 - self.header.len())
                .enumerate()
            {
                self.header.push(b);
                if self.header.ends_with(b"\r\n\r\n") {
                    end = Some(i + 1);
                    break;
                }
            }
            if let Some(end) = end
                && let Some(length) = length(&self.header[..self.header.len() - 4])
            {
                data = &data[end..];
                self.header.clear();
                if length > MESSAGE_LIMIT {
                    self.skip = length;
                    receive(Item::TooLarge(length));
                } else if length == 0 {
                    receive(Item::Message(Vec::new()));
                } else {
                    self.length = Some(length);
                }
                continue;
            }
            let excess = self.header.len().saturating_sub(HEADER_LIMIT);
            if end.is_some()
                || excess > 0 && !(excess..4).any(|n| self.header.ends_with(&b"\r\n\r\n"[..n]))
            {
                self.broken = true;
                self.header.clear();
                receive(Item::Broken);
            }
            break;
        }
    }
}

pub fn write(writer: &mut impl Write, body: &[u8]) -> io::Result<()> {
    write!(writer, "Content-Length: {}\r\n\r\n", body.len())?;
    writer.write_all(body)
}
