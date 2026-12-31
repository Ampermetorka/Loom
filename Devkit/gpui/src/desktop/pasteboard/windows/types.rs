pub(super) const STRING: &str = "public.utf8-plain-text";
pub(super) const HTML: &str = "public.html";
pub(super) const RTF: &str = "public.rtf";
pub(super) const URL: &str = "public.url";
pub(super) const PNG: &str = "public.png";
pub(super) const JPEG: &str = "public.jpeg";
pub(super) const TIFF: &str = "public.tiff";
pub(super) const PDF: &str = "com.adobe.pdf";
pub(super) const CONCEALED: &str = "org.nspasteboard.ConcealedType";
pub(super) const FILE_NAMES: &str = "NSFilenamesPboardType";
pub(super) const FILE_URL: &str = "public.file-url";
pub(super) const UNICODE: &str = "CF_UNICODETEXT";
pub(super) const NARROW: &str = "CF_TEXT";
pub(super) const FILES: &str = "CF_HDROP";
pub(super) const BITMAPS: [&str; 2] = ["CF_DIBV5", "CF_DIB"];
pub(super) const EXCLUDED: &str = "ExcludeClipboardContentFromMonitorProcessing";
pub(super) const HISTORY: &str = "CanIncludeInClipboardHistory";
pub(super) const CLOUD: &str = "CanUploadToCloudClipboard";
const NAME_LIMIT: usize = 255;
const LINK_LIMIT: usize = 8192;
const PICTURES: [&str; 7] = ["CF_DIB", "CF_DIBV5", "PNG", "JFIF", "image/jpeg", "image/tiff", "Portable Document Format"];
const MAP: [(&str, &[&str]); 11] = [
    (STRING, &[UNICODE, NARROW]),
    (HTML, &["HTML Format"]),
    (RTF, &["Rich Text Format"]),
    (URL, &["UniformResourceLocatorW"]),
    (PNG, &["PNG", "CF_DIBV5", "CF_DIB"]),
    (JPEG, &["JFIF", "image/jpeg"]),
    (TIFF, &["image/tiff"]),
    (PDF, &["Portable Document Format"]),
    (CONCEALED, &[CONCEALED, EXCLUDED]),
    (FILE_NAMES, &[FILES]),
    (FILE_URL, &[FILES]),
];

fn plain(text: &str) -> bool {
    !text.bytes().any(|byte| byte < 32 || byte == 127)
}

pub(super) fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.encode_utf16().count() <= NAME_LIMIT && plain(name)
}

pub(super) fn formats(kind: &str) -> Option<&[&str]> {
    if !valid_name(kind) {
        return None;
    }
    let known = MAP.iter().find(|(known, _)| *known == kind);
    Some(known.map_or(&[][..], |(_, formats)| formats))
}

pub(super) fn format(kind: &str) -> Option<&str> {
    Some(formats(kind)?.first().copied().unwrap_or(kind))
}

pub(super) fn kinds(format: &str) -> Vec<&str> {
    if format == FILES {
        return vec![FILE_NAMES, FILE_URL];
    }
    if let Some((kind, _)) = MAP.iter().find(|(_, formats)| formats.contains(&format)) {
        return vec![kind];
    }
    let shown = format != HISTORY && format != CLOUD && valid_name(format);
    shown.then_some(format).into_iter().collect()
}

pub(super) fn listed(formats: &[String]) -> Vec<String> {
    let mut kinds: Vec<String> = Vec::new();
    for kind in formats.iter().flat_map(|format| kinds_of(format)) {
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    kinds
}

fn kinds_of(format: &str) -> Vec<String> {
    kinds(format).into_iter().map(String::from).collect()
}

pub(super) fn picture(format: &str) -> bool {
    PICTURES.contains(&format)
}

fn written(text: &str) -> bool {
    let bytes = text.as_bytes();
    let escaped = |at: usize| bytes.get(at + 1..at + 3).is_some_and(|pair| pair.iter().all(u8::is_ascii_hexdigit));
    let allowed = |(at, byte): (usize, &u8)| byte.is_ascii_alphanumeric() || b"-._~:/?#[]@!$&'()*+,;=".contains(byte) || *byte == b'%' && escaped(at);
    bytes.iter().enumerate().all(allowed)
}

pub(super) fn link(raw: &str) -> Option<&str> {
    if raw.is_empty() || raw.encode_utf16().count() > LINK_LIMIT || !plain(raw) || raw.contains(char::is_whitespace) || !written(raw) {
        return None;
    }
    let (scheme, rest) = raw.split_once(':')?;
    let rest = &rest[..rest.find('#').unwrap_or(rest.len())];
    let named = match scheme.to_ascii_lowercase().as_str() {
        "http" | "https" | "tg" => {
            let authority = rest.strip_prefix("//")?;
            let authority = &authority[..authority.find(['/', '?']).unwrap_or(authority.len())];
            let host = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
            let host = if host.starts_with('[') { host } else { host.split(':').next().unwrap_or_default() };
            !host.is_empty()
        }
        "mailto" | "tel" => !rest[..rest.find('?').unwrap_or(rest.len())].is_empty(),
        _ => false,
    };
    named.then_some(raw)
}

pub(super) fn address(path: &str) -> String {
    let mut address = String::from(if path.starts_with("\\\\") { "file://" } else { "file:///" });
    for byte in path.bytes() {
        match byte {
            b'\\' => address.push('/'),
            byte if byte.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=:@".contains(&byte) => address.push(char::from(byte)),
            byte => address.push_str(&format!("%{byte:02X}")),
        }
    }
    address
}
