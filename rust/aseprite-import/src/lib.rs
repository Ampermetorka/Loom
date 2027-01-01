#![forbid(unsafe_code)]
mod sheet;
pub use sheet::{Clip, Layout, Sheet};
mod blend;
mod composite;

use std::borrow::Cow;
use std::sync::OnceLock;

const TRUNCATED: &str = "aseprite file is truncated";
const PALETTE_ERROR: &str = "aseprite palette chunk is malformed";
type Result<T> = std::result::Result<T, String>;

#[derive(Debug)]
pub struct Layer<'a> {
    pub name: &'a str,
    pub kind: u16,
    pub visible: bool,
    pub opacity: u8,
    pub blend: u16,
    pub level: u16,
    pub background: bool,
}

#[derive(Debug)]
pub struct Cel<'a> {
    pub layer: usize,
    pub x: i16,
    pub y: i16,
    pub opacity: u8,
    pub z: i16,
    pub linked: Option<usize>,
    pub width: usize,
    pub height: usize,
    pub pixels: Cow<'a, [u8]>,
}

#[derive(Debug)]
pub struct Tag<'a> {
    pub name: &'a str,
    pub from: usize,
    pub to: usize,
    pub direction: u8,
    pub repeats: u16,
}

#[derive(Debug)]
pub struct Slice<'a> {
    pub name: &'a str,
    pub frame: u32,
    pub rect: [i32; 4],
    pub patch: Option<[i32; 4]>,
    pub pivot: Option<[i32; 2]>,
}

#[derive(Debug)]
pub struct Frame<'a> {
    pub duration: u16,
    pub cels: Vec<Cel<'a>>,
}

#[derive(Debug)]
pub struct Document<'a> {
    width: usize,
    height: usize,
    depth: usize,
    transparent: Option<u8>,
    groups: bool,
    frames: Vec<Frame<'a>>,
    by_layer: Vec<OnceLock<Vec<u16>>>,
    layers: Vec<Layer<'a>>,
    tags: Vec<Tag<'a>>,
    slices: Vec<Slice<'a>>,
    palette: Vec<u32>,
    palette_changes: Vec<(usize, Vec<u32>)>,
}

impl<'a> Document<'a> {
    fn cel_of(&self, frame: usize, layer: usize) -> Option<&Cel<'a>> {
        let cels = &self.frames.get(frame)?.cels;
        let places = self.by_layer[frame].get_or_init(|| {
            let mut places = vec![0; self.layers.len().max(256)];
            for (place, cel) in cels.iter().enumerate().rev() {
                places[cel.layer] = place as u16 + 1;
            }
            places
        });
        cels.get(usize::from(*places.get(layer)?).checked_sub(1)?)
    }
    pub fn into_unpacked(self) -> Vec<Vec<u8>> {
        self.frames
            .into_iter()
            .flat_map(|frame| frame.cels)
            .filter_map(|cel| match cel.pixels {
                Cow::Owned(pixels) if !pixels.is_empty() => Some(pixels),
                _ => None,
            })
            .collect()
    }
    pub fn width(&self) -> usize {
        self.width
    }
    pub fn height(&self) -> usize {
        self.height
    }
    pub fn depth(&self) -> usize {
        self.depth
    }
    pub fn transparent_index(&self) -> Option<u8> {
        self.transparent
    }
    pub fn composites_groups(&self) -> bool {
        self.groups
    }
    pub fn frames(&self) -> &[Frame<'a>] {
        &self.frames
    }
    pub fn layers(&self) -> &[Layer<'a>] {
        &self.layers
    }
    pub fn tags(&self) -> &[Tag<'a>] {
        &self.tags
    }
    pub fn slices(&self) -> &[Slice<'a>] {
        &self.slices
    }
    pub fn palette(&self) -> &[u32] {
        &self.palette
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (part, rest) = self.0.split_at_checked(n).ok_or(TRUNCATED)?;
        self.0 = rest;
        Ok(part)
    }
    fn bytes<const N: usize>(&mut self) -> Result<[u8; N]> {
        let (part, rest) = self.0.split_first_chunk().ok_or(TRUNCATED)?;
        self.0 = rest;
        Ok(*part)
    }
    fn byte(&mut self) -> Result<u8> {
        Ok(self.bytes::<1>()?[0])
    }
    fn short(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.bytes()?))
    }
    fn word(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.bytes()?))
    }
    fn string(&mut self) -> Result<&'a str> {
        let len = self.short()? as usize;
        let text = std::str::from_utf8(self.take(len)?)
            .map_err(|_| String::from("aseprite string is not UTF-8"))?;
        Ok(text.strip_prefix('\u{feff}').unwrap_or(text))
    }
    fn rect(&mut self) -> Result<[i32; 4]> {
        let x = self.word()? as i32;
        let y = self.word()? as i32;
        let mut size = || {
            i32::try_from(self.word()?)
                .map_err(|_| String::from("aseprite slice value is out of range"))
        };
        Ok([x, y, size()?, size()?])
    }
    fn slices(&mut self, out: &mut Vec<Slice<'a>>) -> Result<()> {
        let count = self.word()?;
        let flags = self.word()?;
        self.take(4)?;
        let name = self.string()?;
        if count > 4096 {
            return Err("aseprite has more than 4096 slices".into());
        }
        for _ in 0..count {
            let frame = self.word()?;
            let rect = self.rect()?;
            let patch = if flags & 1 != 0 {
                Some(self.rect()?)
            } else {
                None
            };
            let pivot = if flags & 2 != 0 {
                Some([self.word()? as i32, self.word()? as i32])
            } else {
                None
            };
            out.push(Slice {
                name,
                frame,
                rect,
                patch,
                pivot,
            });
        }
        Ok(())
    }
    fn tags(&mut self, frames: usize, out: &mut Vec<Tag<'a>>) -> Result<()> {
        let count = self.short()?;
        self.take(8)?;
        if count > 1024 {
            return Err("aseprite has more than 1024 tags".into());
        }
        for _ in 0..count {
            let from = self.short()? as usize;
            let to = self.short()? as usize;
            let direction = self.byte()?;
            let repeats = self.short()?;
            self.take(10)?;
            let name = self.string()?;
            if to < from {
                return Err(format!("aseprite tag {name} runs backwards"));
            }
            if to >= frames {
                return Err(format!(
                    "aseprite tag {name} ends at frame {to}, but the file has {frames} frames"
                ));
            }
            if direction > 3 {
                return Err(format!("aseprite tag {name} has an unknown direction"));
            }
            out.push(Tag {
                name,
                from,
                to,
                direction,
                repeats,
            });
        }
        Ok(())
    }
    fn palette(&mut self, palette: &mut Vec<u32>) -> Result<()> {
        self.take(4)?;
        let first = self.word()? as usize;
        let last = self.word()? as usize;
        self.take(8)?;
        if first > last || last >= 65536 {
            return Err(PALETTE_ERROR.into());
        }
        palette.resize(palette.len().max(last + 1), 0);
        for color in &mut palette[first..=last] {
            let flags = self.short()?;
            *color = u32::from_be_bytes(self.bytes()?);
            if flags & 1 != 0 {
                self.string()?;
            }
        }
        Ok(())
    }
    fn old_palette(&mut self, palette: &mut Vec<u32>, six_bit: bool) -> Result<()> {
        let mut next = 0usize;
        for _ in 0..self.short()? {
            next += self.byte()? as usize;
            let count = self.byte()? as usize;
            for _ in 0..if count == 0 { 256 } else { count } {
                if next >= 256 {
                    return Err(PALETTE_ERROR.into());
                }
                palette.resize(palette.len().max(next + 1), 0);
                let mut rgb: [u8; 3] = self.bytes()?;
                if six_bit {
                    if rgb.iter().any(|&v| v > 63) {
                        return Err(PALETTE_ERROR.into());
                    }
                    rgb = rgb.map(|v| (v << 2) | (v >> 4));
                }
                let [r, g, b] = rgb;
                palette[next] = u32::from_be_bytes([r, g, b, 255]);
                next += 1;
            }
        }
        Ok(())
    }
    fn layer(&mut self, flags: u32, layers: &mut Vec<Layer<'a>>) -> Result<()> {
        if layers.len() >= 256 {
            return Err("aseprite has more than 256 layers".into());
        }
        let state = self.short()?;
        let kind = self.short()?;
        let level = self.short()?;
        self.take(4)?;
        let blend = self.short()?;
        let opacity = self.byte()?;
        self.take(3)?;
        let name = self.string()?;
        if kind == 2 {
            self.take(4)?;
        }
        if flags & 4 != 0 {
            self.take(16)?;
        }
        if kind > 2 {
            return Err(format!("aseprite has an unknown layer type {kind}"));
        }
        let picture = kind != 1 || flags & 2 != 0;
        layers.push(Layer {
            name,
            kind,
            visible: state & 65 == 1,
            background: state & 8 != 0,
            opacity: if picture && flags & 1 != 0 {
                opacity
            } else {
                255
            },
            blend: if picture { blend } else { 0 },
            level,
        });
        Ok(())
    }
    fn cel(
        &mut self,
        doc: &Document<'a>,
        budget: &mut usize,
        unpacked: &mut std::slice::Iter<'_, &'a [u8]>,
        inflater: &mut loom_wire_bytes::InflateScratch,
    ) -> Result<Cel<'a>> {
        let layer = self.short()? as usize;
        let x = self.short()? as i16;
        let y = self.short()? as i16;
        let opacity = self.byte()?;
        let kind = self.short()?;
        let z = self.short()? as i16;
        self.take(5)?;
        if layer >= doc.layers.len() {
            return Err(format!(
                "aseprite cel names layer {layer}, but only {} declared",
                doc.layers.len()
            ));
        }
        let mut cel = Cel {
            layer,
            x,
            y,
            opacity,
            z,
            linked: None,
            width: 0,
            height: 0,
            pixels: Cow::Borrowed(&[]),
        };
        match kind {
            0 | 2 => {
                let w = self.short()? as usize;
                let h = self.short()? as usize;
                if w > 4096 || h > 4096 {
                    return Err(format!(
                        "aseprite cel size {w} by {h} is outside the limits"
                    ));
                }
                let size = w
                    .checked_mul(h)
                    .and_then(|n| n.checked_mul(doc.depth / 8))
                    .ok_or(TRUNCATED)?;
                cel.width = w;
                cel.height = h;
                cel.pixels = if kind == 0 {
                    Cow::Borrowed(self.take(size)?)
                } else {
                    *budget = budget
                        .checked_sub(size)
                        .ok_or("aseprite cels unpack to more than 16 MB in total")?;
                    match (size > 0).then(|| unpacked.next()).flatten() {
                        Some(&block) if block.len() == size => Cow::Borrowed(block),
                        _ if size == 0 => Cow::Owned(Vec::new()),
                        _ => Cow::Owned(inflater.zlib(self.0, size).ok_or_else(
                            || {
                                format!(
                                    "aseprite compressed cel does not inflate to {w} by {h} pixels"
                                )
                            },
                        )?),
                    }
                };
            }
            1 => {
                let linked = self.short()? as usize;
                if linked >= doc.frames.len() {
                    return Err(format!(
                        "aseprite cel links to frame {linked}, which is not earlier than its own frame {}",
                        doc.frames.len()
                    ));
                };
                if doc
                    .cel_of(linked, layer)
                    .is_none_or(|c| c.pixels.is_empty())
                {
                    return Err(format!(
                        "aseprite cel links to frame {linked}, which has no cel with pixels on layer {layer}"
                    ));
                }
                cel.linked = Some(linked);
            }
            3 => return Err("aseprite tilemap cels are not supported".into()),
            _ => return Err(format!("aseprite has an unknown cel type {kind}")),
        }
        Ok(cel)
    }
}

pub fn parse(bytes: &[u8]) -> Result<Document<'_>> {
    parse_with(bytes, &[])
}

pub fn parse_with<'a>(bytes: &'a [u8], unpacked: &[&'a [u8]]) -> Result<Document<'a>> {
    let mut unpacked = unpacked.iter();
    if bytes.len() > 1 << 26 {
        return Err("aseprite file is larger than 64 MB".into());
    }
    let mut input = Reader(bytes);
    if input.word()? as usize > bytes.len() {
        return Err("aseprite file size does not match its header".into());
    }
    let magic = input.short()?;
    if magic != 0xa5e0 {
        return Err(format!("not an ASE file (magic {magic:04X})"));
    }
    let frames = input.short()? as usize;
    let width = input.short()? as usize;
    let height = input.short()? as usize;
    let depth = input.short()? as usize;
    if !(1..=4096).contains(&width) || !(1..=4096).contains(&height) {
        return Err(format!(
            "aseprite canvas is {width} by {height}, limit 4096"
        ));
    }
    if !matches!(depth, 8 | 16 | 32) {
        return Err(format!("aseprite colour depth is {depth}, not 8, 16 or 32"));
    }
    if !(1..=4096).contains(&frames) {
        return Err(format!("aseprite has {frames} frames, limit 4096"));
    }
    let flags = input.word()?;
    let speed = input.short()?;
    input.take(8)?;
    let transparent = input.byte()?;
    input.take(99)?;
    let mut doc = Document {
        width,
        height,
        depth,
        transparent: (depth == 8).then_some(transparent),
        groups: flags & 2 != 0,
        frames: Vec::with_capacity(frames),
        by_layer: Vec::with_capacity(frames),
        layers: Vec::new(),
        tags: Vec::new(),
        slices: Vec::new(),
        palette: Vec::new(),
        palette_changes: Vec::new(),
    };
    let mut budget = 1 << 24;
    let mut new_palette = false;
    let mut inflater = loom_wire_bytes::InflateScratch::default();
    for _ in 0..frames {
        let size = input.word()? as usize;
        if size < 16 {
            return Err("aseprite frame has an invalid size".into());
        }
        let mut frame = Reader(
            input
                .take(size - 4)
                .map_err(|_| "aseprite file is truncated at a frame")?,
        );
        if frame.short()? != 0xf1fa {
            return Err("aseprite frame has a bad magic".into());
        }
        let old = frame.short()?;
        let duration = match frame.short()? {
            0 => speed,
            duration => duration,
        };
        frame.take(2)?;
        let mut chunks = frame.word()?;
        if chunks == 0 && old != 0xffff {
            chunks = old as u32
        }
        if chunks > 65536 {
            return Err("aseprite frame has too many chunks".into());
        }
        let mut cels = Vec::new();
        for _ in 0..chunks {
            if frame.0.len() < 6 {
                return Err("aseprite frame is truncated inside its chunks".into());
            }
            let size = frame.word()? as usize;
            let kind = frame.short()?;
            if size < 6 || size - 6 > frame.0.len() {
                return Err("aseprite frame has a chunk that overruns it".into());
            }
            let mut chunk = Reader(frame.take(size - 6)?);
            match kind {
                0x2004 => chunk.layer(flags, &mut doc.layers)?,
                0x2005 => {
                    if cels.len() >= 4096 {
                        return Err("aseprite frame has more than 4096 cels".into());
                    }
                    cels.push(chunk.cel(&doc, &mut budget, &mut unpacked, &mut inflater)?);
                }
                0x2018 => chunk.tags(frames, &mut doc.tags)?,
                4 | 0x0011 if !new_palette => chunk.old_palette(&mut doc.palette, kind == 0x0011)?,
                0x2019 => {
                    chunk.palette(&mut doc.palette)?;
                    new_palette = true;
                }
                0x2022 => chunk.slices(&mut doc.slices)?,
                _ => {}
            }
        }
        if depth == 8 && !doc.palette.is_empty() {
            let colors = &doc.palette[..doc.palette.len().min(256)];
            if doc
                .palette_changes
                .last()
                .is_none_or(|(_, last)| last != colors)
            {
                doc.palette_changes
                    .push((doc.frames.len(), colors.to_vec()));
            }
        }
        doc.frames.push(Frame { duration, cels });
        doc.by_layer.push(OnceLock::new());
    }
    Ok(doc)
}
