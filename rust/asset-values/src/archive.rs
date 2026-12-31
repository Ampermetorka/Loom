use loom_wire_bytes::{crc32, inflate_raw};
use std::borrow::Cow;
use std::collections::HashSet;

const MOST_BYTES: usize = 16 << 20;
const MOST_FILES: usize = 128;
const LONGEST_NAME: usize = 200;
const MOST_SOURCE_BYTES: usize = 128 << 10;
const MOST_SIGNATURE_BYTES: usize = 32 << 10;

const LOCAL: [u8; 4] = *b"PK\x03\x04";
const CENTRAL: [u8; 4] = *b"PK\x01\x02";
const END: [u8; 4] = *b"PK\x05\x06";
const DESCRIPTOR: [u8; 4] = *b"PK\x07\x08";
const HAS_DESCRIPTOR: usize = 1 << 3;
const KNOWN_FLAGS: usize = HAS_DESCRIPTOR | 1 << 1 | 1 << 2 | 1 << 11;

pub fn archive(input: &[u8]) -> Option<Vec<u8>> {
    if input.len() > MOST_BYTES {
        return None;
    }
    let (rest, end) = input.split_last_chunk::<22>()?;
    let count = short(end, 10);
    if end[..4] != END || end[4..8] != [0; 4] || end[8..10] != end[10..12] || end[20..] != [0; 2] {
        return None;
    }
    let (bodies, mut directory) = rest.split_at_checked(word(end, 16))?;
    if directory.len() != word(end, 12) || !(1..=MOST_FILES).contains(&count) {
        return None;
    }
    let mut entries = Vec::with_capacity(count);
    let mut names = HashSet::with_capacity(count);
    let mut remaining = MOST_BYTES;
    for _ in 0..count {
        let entry = Entry::read(&mut directory, bodies)?;
        remaining = remaining.checked_sub(entry.size)?;
        if !names.insert(entry.name.to_ascii_lowercase()) {
            return None;
        }
        entries.push(entry);
    }
    entries.sort_unstable_by_key(|entry| entry.start);
    if !directory.is_empty() || entries[0].start != 0 {
        return None;
    }
    let mut next = bodies.len();
    for entry in entries.iter().rev() {
        if !entry.is_closed_by(bodies.get(entry.end..next)?) {
            return None;
        }
        next = entry.start;
    }
    entries.sort_unstable_by_key(|entry| entry.name);
    let sizes = entries.iter().map(|entry| 6 + entry.name.len() + entry.size);
    let mut reply = Vec::with_capacity(8 + sizes.sum::<usize>());
    reply.extend_from_slice(b"LMA1");
    reply.extend_from_slice(&(count as u32).to_le_bytes());
    for entry in &entries {
        let content = entry.content()?;
        reply.extend_from_slice(&(entry.name.len() as u16).to_le_bytes());
        reply.extend_from_slice(&(entry.size as u32).to_le_bytes());
        reply.extend_from_slice(entry.name);
        reply.extend_from_slice(&content);
    }
    Some(reply)
}

struct Entry<'a> {
    name: &'a [u8],
    start: usize,
    end: usize,
    packed: &'a [u8],
    is_deflated: bool,
    size: usize,
    sums: &'a [u8],
    local_sums: &'a [u8],
    has_descriptor: bool,
}

impl<'a> Entry<'a> {
    fn read(directory: &mut &'a [u8], bodies: &'a [u8]) -> Option<Self> {
        let (central, rest) = directory.split_first_chunk::<46>()?;
        let (name, rest) = rest.split_at_checked(short(central, 28))?;
        *directory = rest.get(short(central, 30) + short(central, 32)..)?;
        let start = word(central, 42);
        let (local, body) = bodies.get(start..)?.split_first_chunk::<30>()?;
        let (local_name, body) = body.split_at_checked(name.len())?;
        let (packed, after) = body.get(short(local, 28)..)?.split_at_checked(word(central, 20))?;
        let (flags, method, size) = (short(central, 8), short(central, 10), word(central, 24));
        let is_known = central[..4] == CENTRAL
            && flags & !KNOWN_FLAGS == 0
            && (method == 8 || method == 0 && packed.len() == size)
            && central[34..36] == [0; 2]
            && matches!(short(central, 40) & 0xf000, 0 | 0x8000);
        let is_same = local[..4] == LOCAL
            && local[6..10] == central[8..12]
            && local[26..28] == central[28..30]
            && local_name == name;
        (is_known && is_same && is_valid(name) && size <= most_bytes(name)).then_some(Self {
            name,
            start,
            end: bodies.len() - after.len(),
            packed,
            is_deflated: method == 8,
            size,
            sums: &central[16..28],
            local_sums: &local[14..26],
            has_descriptor: flags & HAS_DESCRIPTOR != 0,
        })
    }

    fn is_closed_by(&self, gap: &[u8]) -> bool {
        if self.has_descriptor {
            let has_sums = gap == self.sums || gap.strip_prefix(&DESCRIPTOR) == Some(self.sums);
            has_sums && self.local_sums == [0; 12]
        } else {
            gap.is_empty() && self.local_sums == self.sums
        }
    }

    fn content(&self) -> Option<Cow<'a, [u8]>> {
        let content = if self.is_deflated {
            Cow::Owned(inflate_raw(self.packed, self.size)?)
        } else {
            Cow::Borrowed(self.packed)
        };
        (crc32(&content) as usize == word(self.sums, 0)).then_some(content)
    }
}

fn is_valid(name: &[u8]) -> bool {
    let is_part = |part: &[u8]| {
        !matches!(part, [] | [b'.', ..])
            && part.iter().all(|byte| byte.is_ascii_alphanumeric() || b"-._".contains(byte))
    };
    name.len() <= LONGEST_NAME && name.split(|&byte| byte == b'/').all(is_part)
}

fn most_bytes(name: &[u8]) -> usize {
    match name {
        b"signature.json" => MOST_SIGNATURE_BYTES,
        _ if name.starts_with(b"assets/") => MOST_BYTES,
        _ => MOST_SOURCE_BYTES,
    }
}

fn short(bytes: &[u8], at: usize) -> usize {
    u16::from_le_bytes([bytes[at], bytes[at + 1]]).into()
}

fn word(bytes: &[u8], at: usize) -> usize {
    short(bytes, at) | short(bytes, at + 2) << 16
}
