use super::Contents;
use std::sync::Arc;

pub(super) const FILE_NAMES: &str = "NSFilenamesPboardType";
pub(super) const STRING: &str = "public.utf8-plain-text";
pub(super) const HTML: &str = "public.html";
pub(super) const PNG: &str = "public.png";
pub(super) const FILE_URL: &str = "public.file-url";
pub(super) const URL: &str = "public.url";
pub(super) const CONCEALED: &str = "org.nspasteboard.ConcealedType";

pub(super) const LINK_FORMATS: [&str; 4] = [
    "text/uri-list",
    "text/uri-list;charset=utf-8",
    "x-special/gnome-copied-files",
    "text/x-moz-url",
];

pub(super) const IMAGES: [&str; 12] = [
    PNG,
    "public.tiff",
    "com.adobe.pdf",
    "public.jpeg",
    "public.heic",
    "public.heif",
    "public.svg-image",
    "org.webmproject.webp",
    "com.compuserve.gif",
    "com.microsoft.bmp",
    "com.microsoft.ico",
    "com.adobe.photoshop-image",
];

const PRIVATE_PREFIX: &str = "application/x-telegram-pasteboard.";

struct Entry {
    kind: &'static str,
    written: &'static [&'static str],
    also_read: &'static [&'static str],
}

const fn entry(kind: &'static str, written: &'static [&'static str], also_read: &'static [&'static str]) -> Entry {
    Entry { kind, written, also_read }
}

const PLAIN_ALSO: [&str; 5] = [
    "text/plain;charset=utf-16",
    "text/plain;charset=utf-16le",
    "text/plain;charset=utf-16be",
    "text/plain;charset=iso-8859-1",
    "STRING",
];

const HTML_ALSO: [&str; 5] = [
    "text/html;charset=utf-8",
    "text/html;charset=utf-16",
    "text/html;charset=utf-16le",
    "text/html;charset=utf-16be",
    "text/html;charset=iso-8859-1",
];

const ENTRIES: [Entry; 16] = [
    entry(STRING, &["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"], &PLAIN_ALSO),
    entry(HTML, &["text/html"], &HTML_ALSO),
    entry("public.rtf", &["text/rtf", "application/rtf"], &[]),
    entry(PNG, &["image/png"], &[]),
    entry("public.tiff", &["image/tiff"], &[]),
    entry("com.adobe.pdf", &["application/pdf"], &[]),
    entry(CONCEALED, &["x-kde-passwordManagerHint"], &[]),
    entry("public.jpeg", &["image/jpeg"], &["image/jpg"]),
    entry("public.heic", &["image/heic"], &[]),
    entry("public.heif", &["image/heif"], &[]),
    entry("public.svg-image", &["image/svg+xml"], &["image/svg+xml;charset=utf-8"]),
    entry("org.webmproject.webp", &["image/webp"], &[]),
    entry("com.compuserve.gif", &["image/gif"], &[]),
    entry("com.microsoft.bmp", &["image/bmp"], &["image/x-bmp"]),
    entry("com.microsoft.ico", &["image/x-icon", "image/vnd.microsoft.icon"], &[]),
    entry("com.adobe.photoshop-image", &["image/vnd.adobe.photoshop"], &[]),
];

pub(super) fn normalized(format: &str) -> String {
    let key: String = if format.is_ascii() {
        format
            .bytes()
            .filter(|&byte| byte != b'"' && !char::from(byte).is_whitespace())
            .map(|byte| char::from(byte.to_ascii_lowercase()))
            .collect()
    } else {
        format
            .chars()
            .flat_map(char::to_lowercase)
            .filter(|&ch| ch != '"' && !ch.is_whitespace())
            .collect()
    };
    if !key.starts_with("text/") || !key.contains(';') {
        return key;
    }
    let parts: Vec<&str> = key.split(';').filter(|part| !part.is_empty()).collect();
    let Some(&base) = parts.first() else {
        return key;
    };
    if !matches!(base, "text/plain" | "text/html" | "text/uri-list") {
        return key;
    }
    let mut found: Option<&str> = None;
    let mut count = 0usize;
    for &part in &parts[1..] {
        if part == "charset" || part.starts_with("charset=") {
            if found.is_none() {
                found = Some(part);
            }
            count += 1;
        }
    }
    match found {
        None if base == "text/uri-list" => format!("{base};charset=utf-8"),
        None => base.into(),
        Some("charset=utf8") if count == 1 => format!("{base};charset=utf-8"),
        Some(value) if count == 1 && (parts.len() > 2 || value == "charset=utf-8") => format!("{base};{value}"),
        Some(_) => key,
    }
}

fn entry_of(kind: &str) -> Option<&'static Entry> {
    ENTRIES.iter().find(|entry| entry.kind == kind)
}

fn decode_percent(text: &str) -> Option<String> {
    let mut bytes = text.bytes();
    let mut out = Vec::with_capacity(text.len());
    let digit = |byte: u8| char::from(byte).to_digit(16);
    while let Some(byte) = bytes.next() {
        out.push(match byte {
            b'%' => (digit(bytes.next()?)? << 4 | digit(bytes.next()?)?) as u8,
            byte => byte,
        });
    }
    String::from_utf8(out).ok()
}

pub(super) fn pasteboard_type(format: &str) -> Option<String> {
    if let Some(suffix) = format.strip_prefix(PRIVATE_PREFIX) {
        return decode_percent(suffix);
    }
    let key = normalized(format);
    let has = |entry: &&Entry| entry.written.iter().chain(entry.also_read).any(|name| name.eq_ignore_ascii_case(&key));
    ENTRIES.iter().find(has).map(|entry| entry.kind.into())
}

fn private_format(kind: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut name = String::from(PRIVATE_PREFIX);
    for byte in kind.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._".contains(&byte) {
            name.push(char::from(byte));
        } else {
            name.push('%');
            name.push(char::from(HEX[usize::from(byte >> 4)]));
            name.push(char::from(HEX[usize::from(byte & 15)]));
        }
    }
    name
}

pub(super) fn offered<'a>(formats: &'a [String], kind: &str) -> Vec<&'a str> {
    let keys: Vec<String> = formats.iter().map(|format| normalized(format)).collect();
    let find = |wanted: &str| keys.iter().position(|key| key.eq_ignore_ascii_case(wanted)).map(|place| formats[place].as_str());
    match entry_of(kind) {
        Some(entry) => entry.written.iter().chain(entry.also_read).filter_map(|name| find(name)).collect(),
        None => find(&normalized(&private_format(kind))).into_iter().collect(),
    }
}

pub(super) fn link_formats<'a>(formats: &'a [String]) -> Vec<&'a str> {
    let keys: Vec<String> = formats.iter().map(|format| normalized(format)).collect();
    let find = |wanted: &&str| keys.iter().position(|key| key == wanted).map(|place| formats[place].as_str());
    LINK_FORMATS.iter().filter_map(find).collect()
}

pub(super) fn contents(data: Option<&[u8]>, kind: &str) -> Contents {
    let Some(data) = (if kind == CONCEALED { Some(&b"secret"[..]) } else { data }) else {
        return Vec::new();
    };
    let shared: Arc<[u8]> = Arc::from(data);
    match entry_of(kind) {
        Some(entry) => entry.written.iter().map(|&name| (name.into(), Arc::clone(&shared))).collect(),
        None => vec![(private_format(kind), shared)],
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Charset {
    Utf16,
    Utf16Le,
    Utf16Be,
    Latin1,
}

pub(super) fn charset(format: &str, data: &[u8]) -> Option<Charset> {
    let key = normalized(format);
    if key == "string" {
        return Some(Charset::Latin1);
    }
    if key.starts_with("text/plain;") || key.starts_with("text/html;") {
        let named = [
            (";charset=utf-16", Charset::Utf16),
            (";charset=utf-16le", Charset::Utf16Le),
            (";charset=utf-16be", Charset::Utf16Be),
            (";charset=iso-8859-1", Charset::Latin1),
        ];
        if let Some(&(_, found)) = named.iter().find(|(end, _)| key.ends_with(end)) {
            return Some(found);
        }
    }
    (data.starts_with(&[0xff, 0xfe]) || data.starts_with(&[0xfe, 0xff])).then_some(Charset::Utf16)
}

fn decode_utf16(mut data: &[u8], kind: Charset) -> Option<String> {
    let mut is_big = kind == Charset::Utf16Be;
    if kind == Charset::Utf16 {
        is_big = !data.starts_with(&[0xff, 0xfe]);
        if !is_big || data.starts_with(&[0xfe, 0xff]) {
            data = &data[2..];
        }
    }
    let (units, _) = data.as_chunks::<2>();
    let unit = |&pair: &[u8; 2]| if is_big { u16::from_be_bytes(pair) } else { u16::from_le_bytes(pair) };
    char::decode_utf16(units.iter().map(unit)).collect::<Result<_, _>>().ok()
}

pub(super) fn text(data: &[u8], format: &str) -> Option<String> {
    match charset(format, data) {
        Some(Charset::Latin1) => {
            let end = data.iter().rposition(|&byte| byte != 0).map_or(0, |place| place + 1);
            Some(data[..end].iter().map(|&byte| char::from(byte)).collect())
        }
        Some(kind) => {
            if !data.len().is_multiple_of(2) {
                return None;
            }
            let mut end = data.len();
            while end > 0 && data[end - 1] == 0 && data[end - 2] == 0 {
                end -= 2;
            }
            decode_utf16(&data[..end], kind)
        }
        None => {
            let end = data.iter().rposition(|&byte| byte != 0).map_or(0, |place| place + 1);
            std::str::from_utf8(&data[..end]).ok().map(str::to_owned)
        }
    }
}
