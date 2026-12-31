use super::{
    Board, System, bitmap,
    files::{PAYLOAD_LIMIT, allowed, decode_files, encode_files, narrowed},
    html::{decode_html, encode_html},
    taken,
    text::{TEXT_LIMIT, decode_ansi, decode_unicode, encode_unicode},
    types::{self, BITMAPS, CLOUD, CONCEALED, EXCLUDED, FILE_URL, FILES, HISTORY, HTML, JPEG, NARROW, PNG, STRING, UNICODE, URL},
};
use crate::desktop::clipboard::file_path;
use std::sync::Arc;

type Pieces = Vec<(String, Arc<[u8]>)>;

#[derive(Default)]
pub(super) struct Copy {
    owned: Option<u32>,
    pieces: Pieces,
    concealed: bool,
    asked: bool,
    begun: Option<Begun>,
}

struct Begun {
    sequence: u32,
    kinds: Vec<String>,
    parts: Vec<(String, Vec<u8>)>,
}

impl Begun {
    fn whole(&self) -> bool {
        self.kinds.iter().all(|kind| self.parts.iter().any(|(known, _)| known == kind))
    }

    fn contents(&self) -> Vec<(&str, &[u8])> {
        self.parts.iter().map(|(kind, data)| (kind.as_str(), data.as_slice())).collect()
    }
}

pub(super) struct Picture<'a> {
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) premultiplied: Option<&'a [u8]>,
}

pub(super) struct Desk<'a, S: System> {
    pub(super) board: &'a Board<S>,
    pub(super) copy: &'a mut Copy,
}

fn marks() -> Pieces {
    vec![(EXCLUDED.into(), [][..].into()), (HISTORY.into(), [0; 4][..].into()), (CLOUD.into(), [0; 4][..].into())]
}

fn piece(kind: &str, data: &[u8]) -> Option<(String, Arc<[u8]>)> {
    let format = types::format(kind)?;
    if data.len() > PAYLOAD_LIMIT {
        return None;
    }
    if ![STRING, HTML, URL, FILE_URL].contains(&kind) {
        return Some((format.into(), data.into()));
    }
    if kind != FILE_URL && data.len() > TEXT_LIMIT {
        return None;
    }
    let text = std::str::from_utf8(data).ok()?;
    let encoded = match kind {
        STRING => encode_unicode(text),
        HTML => encode_html(text),
        URL => encode_unicode(types::link(text)?),
        _ => drop_list(&[text]).filter(|list| !list.is_empty())?,
    };
    Some((format.into(), encoded.into()))
}

fn drop_list(addresses: &[&str]) -> Option<Vec<u8>> {
    let paths: Vec<String> = addresses.iter().filter_map(|address| file_path(address.as_bytes())).collect();
    let size: usize = paths.iter().map(|path| path.len() + 1).sum();
    if size > PAYLOAD_LIMIT {
        return None;
    }
    let list = encode_files(paths.iter().map(String::as_str)).unwrap_or_default();
    (list.len() <= PAYLOAD_LIMIT).then_some(list)
}

fn picture_pieces(picture: &Picture) -> Pieces {
    let fits = picture.height > 0 && picture.width <= bitmap::MAXIMUM_PIXELS / picture.height;
    let Some(pixels) = picture.premultiplied.filter(|_| fits) else { return Vec::new() };
    let png = bitmap::encoded(picture.width, picture.height, pixels).filter(|png| png.len() <= PAYLOAD_LIMIT);
    let plain = bitmap::write_bitmap(picture.width, picture.height, pixels);
    let named = [("PNG", png), ("CF_DIB", plain)];
    named.into_iter().filter_map(|(name, bytes)| Some((name.into(), bytes?.into()))).collect()
}

fn file_address(path: &str) -> Option<String> {
    super::file_address(path).filter(|_| allowed(path))
}

impl<S: System> Desk<'_, S> {
    fn finish<T>(&self, attempt: impl FnOnce() -> Option<T>) -> Option<T> {
        self.board.once(attempt)
    }

    fn read(&self, format: &str) -> Option<Vec<u8>> {
        self.finish(|| self.board.read(format, usize::MAX))
    }

    fn put(&self, pieces: Pieces, expected: Option<u32>) -> bool {
        self.finish(|| self.board.publish(pieces, expected).then_some(())).is_some()
    }

    fn first<T>(&self, formats: &[&str], decode: impl Fn(&str, Vec<u8>) -> Option<T>) -> Option<T> {
        let sequence = self.board.sequence();
        for format in formats {
            if let Some(value) = self.read(format).and_then(|raw| decode(format, raw)) {
                return Some(value);
            }
            if self.board.sequence() != sequence {
                return None;
            }
        }
        None
    }

    pub(super) fn kinds(&self) -> Vec<String> {
        types::listed(&self.board.formats())
    }

    pub(super) fn has_text(&self) -> bool {
        self.board.formats().iter().any(|format| format == UNICODE || format == NARROW)
    }

    pub(super) fn has_picture(&self) -> bool {
        self.board.formats().iter().any(|format| types::picture(format))
    }

    pub(super) fn available<'k>(&self, kinds: &[&'k str]) -> Option<&'k str> {
        let present = self.kinds();
        kinds.iter().copied().find(|kind| present.iter().any(|present| present == kind))
    }

    pub(super) fn files(&self) -> Option<Vec<String>> {
        let raw = self.read(FILES)?;
        let wide = narrowed(&raw, |path| self.board.system.wide(path));
        let paths = decode_files(wide.as_deref().unwrap_or(&raw));
        (!paths.is_empty()).then_some(paths)
    }

    pub(super) fn items(&self) -> (Vec<String>, Vec<String>) {
        let sequence = self.board.sequence();
        let kinds = self.kinds();
        if kinds.is_empty() || self.board.sequence() != sequence {
            return Default::default();
        }
        let mut paths = None;
        if kinds.iter().any(|kind| kind == FILE_URL) {
            paths = self.files();
            if self.board.sequence() != sequence {
                return Default::default();
            }
        }
        (kinds, paths.unwrap_or_default().iter().filter_map(|path| file_address(path)).collect())
    }

    fn publish(&mut self, pieces: Pieces, concealed: bool) -> bool {
        self.copy.asked = false;
        let offered = if concealed { [pieces.clone(), marks()].concat() } else { pieces.clone() };
        let wrote = self.put(offered, None);
        self.copy.owned = wrote.then(|| self.board.sequence());
        self.copy.pieces = if wrote { pieces } else { Vec::new() };
        self.copy.concealed = concealed;
        wrote
    }

    fn forget(&mut self, sequence: u32) {
        if self.copy.owned != Some(sequence) {
            self.copy.concealed = self.copy.concealed && self.copy.pieces.is_empty();
            self.copy.owned = None;
            self.copy.pieces = Vec::new();
        }
    }

    pub(super) fn declare(&mut self, kinds: &[&str]) -> u32 {
        self.publish(Vec::new(), kinds.contains(&CONCEALED));
        self.board.sequence()
    }

    pub(super) fn begin(&mut self, kinds: &[&str]) -> u32 {
        self.copy.begun = None;
        if kinds.is_empty() {
            return self.declare(kinds);
        }
        let (sequence, kinds) = (self.board.sequence(), kinds.iter().copied().map(String::from).collect());
        self.copy.begun = Some(Begun { sequence, kinds, parts: Vec::new() });
        sequence
    }

    pub(super) fn part(&mut self, kind: &str, data: Option<&[u8]>) -> bool {
        let begun = self.copy.begun.take_if(|begun| data.is_some() && begun.kinds.iter().any(|known| known == kind));
        let (Some(mut begun), Some(data)) = (begun, data) else {
            self.settle();
            return self.set(kind, data);
        };
        begun.parts.retain(|(known, _)| known != kind);
        begun.parts.push((kind.into(), data.into()));
        let whole = begun.whole();
        let wrote = !whole || self.write(&begun.contents());
        self.copy.begun = (!whole || self.board.waits()).then_some(begun);
        wrote
    }

    fn settle(&mut self) {
        let sequence = self.board.sequence();
        if let Some(begun) = self.copy.begun.take().filter(|begun| begun.sequence == sequence && !begun.whole()) {
            let pieces = begun.contents().into_iter().filter_map(|(kind, data)| piece(kind, data)).filter(|(name, data)| taken(name, data)).collect();
            self.publish(pieces, begun.kinds.iter().any(|kind| kind == CONCEALED));
            self.copy.begun = self.board.waits().then_some(begun);
        }
    }

    pub(super) fn write(&mut self, contents: &[(&str, &[u8])]) -> bool {
        let pieces: Pieces = contents.iter().filter_map(|(kind, data)| piece(kind, data)).filter(|(name, data)| taken(name, data)).collect();
        let text: Pieces = pieces.iter().filter(|(format, _)| format == UNICODE).cloned().collect();
        let concealed = contents.iter().any(|(kind, _)| *kind == CONCEALED);
        let whole = pieces.len() == contents.len();
        let wrote = self.publish(pieces, concealed) || !text.is_empty() && self.publish(text, concealed);
        wrote && whole
    }

    pub(super) fn add(&mut self, kinds: &[&str]) -> u32 {
        self.settle();
        let before = self.board.sequence();
        if !kinds.contains(&CONCEALED) {
            return before;
        }
        let marked = self.board.formats().iter().any(|format| format == EXCLUDED);
        self.copy.asked = false;
        self.forget(before);
        self.copy.concealed = true;
        if self.copy.owned.is_some() && !marked && self.put([self.copy.pieces.clone(), marks()].concat(), Some(before)) {
            self.copy.owned = Some(self.board.sequence());
        }
        self.board.sequence()
    }

    pub(super) fn set(&mut self, kind: &str, data: Option<&[u8]>) -> bool {
        let Some(format) = types::format(kind) else { return false };
        let Some(data) = data else { return self.commit(format, None, kind == CONCEALED) };
        let Some((format, data)) = piece(kind, data) else { return false };
        self.commit(&format, Some(data), kind == CONCEALED)
    }

    fn commit(&mut self, format: &str, data: Option<Arc<[u8]>>, marks_concealed: bool) -> bool {
        let asked = std::mem::take(&mut self.copy.asked);
        let before = self.board.sequence();
        let only = self.copy.pieces.len() == 1 && self.copy.pieces[0].0 == format;
        let part = !self.copy.pieces.is_empty() && (data.is_none() || !only);
        let late = part && self.copy.owned != Some(before);
        if marks_concealed || !late {
            self.forget(before);
        }
        let concealed = self.copy.concealed || marks_concealed || asked;
        self.copy.concealed = concealed;
        if late {
            return false;
        }
        let mut next = self.copy.pieces.clone();
        let place = next.iter().position(|(held, _)| held == format);
        match (data, place) {
            (Some(data), Some(place)) => next[place].1 = data,
            (Some(data), None) => next.push((format.into(), data)),
            (None, _) => next.retain(|(held, _)| held != format),
        }
        let offered = if concealed { [next.clone(), marks()].concat() } else { next.clone() };
        if !self.put(offered, part.then_some(before)) {
            self.copy.asked = concealed && self.board.waits();
            return false;
        }
        self.copy.owned = Some(self.board.sequence());
        self.copy.pieces = next;
        self.copy.concealed = concealed;
        true
    }

    pub(super) fn text(&self, kind: &str) -> Option<String> {
        match kind {
            STRING => self.first(&[UNICODE, NARROW], |format, raw| {
                if format == UNICODE {
                    return decode_unicode(&raw);
                }
                let wide = || self.board.system.wide(raw.split(|byte| *byte == 0).next()?);
                decode_ansi(&raw).map(String::from).or_else(wide)
            }),
            HTML => self.read("HTML Format").and_then(|raw| decode_html(&raw).map(String::from)),
            URL => {
                let text = decode_unicode(&self.read("UniformResourceLocatorW")?)?;
                types::link(text.trim()).map(String::from)
            }
            FILE_URL => file_address(self.files()?.first()?),
            _ => String::from_utf8(self.data(kind)?).ok(),
        }
    }

    pub(super) fn data(&self, kind: &str) -> Option<Vec<u8>> {
        match kind {
            STRING | HTML | URL | FILE_URL => self.text(kind).map(String::into_bytes),
            PNG | JPEG => self.first(types::formats(kind)?, |format, raw| {
                if BITMAPS.contains(&format) {
                    return bitmap::png(&raw, bitmap::MAXIMUM_PIXELS);
                }
                (!raw.is_empty() && raw.len() <= PAYLOAD_LIMIT).then_some(raw)
            }),
            _ => self.read(types::format(kind)?).filter(|raw| raw.len() <= PAYLOAD_LIMIT),
        }
    }

    pub(super) fn bitmap(&self) -> Option<Option<Vec<u8>>> {
        let sequence = self.board.sequence();
        let formats = self.board.formats();
        if formats.is_empty() || !formats.iter().all(|format| BITMAPS.contains(&format.as_str())) {
            return None;
        }
        for format in BITMAPS.into_iter().filter(|format| formats.iter().any(|held| held == format)) {
            if self.board.sequence() != sequence {
                break;
            }
            let Some(raw) = self.read(format) else { continue };
            if format == "CF_DIB" || formats.len() == 1 || bitmap::readable(&raw) {
                return Some(Some(raw));
            }
        }
        Some(None)
    }

    pub(super) fn write_files(&mut self, addresses: &[&str], pictures: &[Picture]) -> bool {
        self.copy.begun = None;
        let Some(list) = drop_list(addresses) else { return false };
        let mut pieces: Pieces = Vec::new();
        if !list.is_empty() {
            pieces.push((FILES.into(), list.into()));
        }
        pieces.extend(pictures.first().map(picture_pieces).unwrap_or_default());
        if pieces.is_empty() {
            if pictures.is_empty() {
                self.publish(Vec::new(), false);
            }
            return false;
        }
        self.publish(pieces, false)
    }
}
