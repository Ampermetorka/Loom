use super::{Contents, format::normalized};
use idna::uts46::{AsciiDenyList, DnsLength, Hyphens, Uts46};
use std::sync::Arc;

const URI_LIST: &str = "text/uri-list";
const GNOME_FILES: &str = "x-special/gnome-copied-files";
const MOZILLA: &str = "text/x-moz-url";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FileEntry {
    pub(super) path: String,
    pub(super) is_directory: bool,
}

impl FileEntry {
    pub(super) fn display_path(&self) -> &str {
        match self.path.trim_end_matches('/') {
            "" => "/",
            trimmed => trimmed,
        }
    }

    pub(super) fn url_string(&self) -> String {
        file_path_url(&self.path, self.is_directory)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Links {
    pub(super) files: Vec<FileEntry>,
    pub(super) web: Vec<String>,
}

fn is_unreserved(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"-._~".contains(&byte)
}

fn is_plain(byte: u8) -> bool {
    is_unreserved(byte) || b"!$&'()*+,;=".contains(&byte)
}

fn is_escape(bytes: &[u8], place: usize) -> bool {
    matches!(bytes.get(place..place + 3), Some([b'%', high, low]) if high.is_ascii_hexdigit() && low.is_ascii_hexdigit())
}

fn escape(out: &mut String, byte: u8) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    out.push('%');
    out.push(char::from(HEX[usize::from(byte >> 4)]));
    out.push(char::from(HEX[usize::from(byte & 15)]));
}

fn append_encoded(out: &mut String, part: &str, also: &[u8]) {
    let bytes = part.as_bytes();
    for (place, &byte) in bytes.iter().enumerate() {
        if is_plain(byte) || also.contains(&byte) || is_escape(bytes, place) {
            out.push(char::from(byte));
        } else {
            escape(out, byte);
        }
    }
}

fn decodes_to_utf8(host: &str) -> bool {
    if !host.contains('%') {
        return true;
    }
    let digit = |byte: u8| char::from(byte).to_digit(16);
    let mut bytes = host.bytes();
    let mut decoded = Vec::with_capacity(host.len());
    while let Some(byte) = bytes.next() {
        decoded.push(match byte {
            b'%' => match (bytes.next().and_then(digit), bytes.next().and_then(digit)) {
                (Some(high), Some(low)) => (high << 4 | low) as u8,
                _ => return false,
            },
            byte => byte,
        });
    }
    std::str::from_utf8(&decoded).is_ok()
}

fn append_host(out: &mut String, host: &str) -> Option<bool> {
    if !host.is_ascii() {
        if !host.bytes().all(|byte| !byte.is_ascii() || is_plain(byte)) {
            return None;
        }
        let ascii = Uts46::new()
            .to_ascii(host.as_bytes(), AsciiDenyList::EMPTY, Hyphens::Allow, DnsLength::VerifyAllowRootDot)
            .ok()?;
        if ascii.is_empty() {
            return None;
        }
        out.push_str(&ascii);
        return Some(true);
    }
    let bytes = host.as_bytes();
    let is_valid = (0..bytes.len()).all(|place| {
        is_plain(bytes[place])
            || is_escape(bytes, place)
            || (place > 0 && is_escape(bytes, place - 1))
            || (place > 1 && is_escape(bytes, place - 2))
    });
    out.push_str(host);
    is_valid.then(|| !host.is_empty() && decodes_to_utf8(host))
}

pub(super) fn web_url(text: &str) -> Option<String> {
    let (scheme, rest) = text.split_once(':')?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let rest = rest.strip_prefix("//")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, rest) = rest.split_at(end);
    let mut out = format!("{scheme}://");
    let (userinfo, server) = match authority.rsplit_once('@') {
        Some((userinfo, server)) => (Some(userinfo), server),
        None => (None, authority),
    };
    if let Some(userinfo) = userinfo {
        match userinfo.split_once(':') {
            Some((user, password)) => {
                append_encoded(&mut out, user, b"");
                out.push(':');
                append_encoded(&mut out, password, b":");
            }
            None => append_encoded(&mut out, userinfo, b""),
        }
        out.push('@');
    }
    let port = if let Some(open) = server.strip_prefix('[') {
        let (address, after) = open.split_once(']')?;
        let (address, zone) = address.split_once('%').map_or((address, None), |(address, zone)| (address, Some(zone)));
        if (address.is_empty() && zone.is_none()) || !address.bytes().all(|byte| is_plain(byte) || byte == b':') {
            return None;
        }
        out.push('[');
        out.push_str(address);
        if let Some(zone) = zone {
            let written = format!("%{zone}");
            let bytes = written.as_bytes();
            let is_written = (0..bytes.len()).all(|place| {
                is_unreserved(bytes[place])
                    || is_escape(bytes, place)
                    || (place > 0 && is_escape(bytes, place - 1))
                    || (place > 1 && is_escape(bytes, place - 2))
            });
            if is_written && zone.starts_with("25") {
                if !decodes_to_utf8(zone) {
                    return None;
                }
                out.push_str(&written);
            } else {
                out.push_str("%25");
                for byte in zone.bytes() {
                    if is_unreserved(byte) {
                        out.push(char::from(byte));
                    } else {
                        escape(&mut out, byte);
                    }
                }
            }
        }
        out.push(']');
        match after.strip_prefix(':') {
            Some(port) => Some(port),
            None if after.is_empty() => None,
            None => return None,
        }
    } else {
        let (host, port) = server.split_once(':').map_or((server, None), |(host, port)| (host, Some(port)));
        if !append_host(&mut out, host)? {
            return None;
        }
        port
    };
    if let Some(port) = port {
        if !port.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        out.push(':');
        out.push_str(port);
    }
    let (rest, fragment) = rest.split_once('#').map_or((rest, None), |(rest, fragment)| (rest, Some(fragment)));
    let (path, query) = rest.split_once('?').map_or((rest, None), |(path, query)| (path, Some(query)));
    append_encoded(&mut out, path, b":@/");
    if let Some(query) = query {
        out.push('?');
        append_encoded(&mut out, query, b":@/?");
    }
    if let Some(fragment) = fragment {
        out.push('#');
        append_encoded(&mut out, fragment, b":@/?");
    }
    Some(out)
}

pub(super) fn is_web_url(text: &str) -> bool {
    web_url(text).is_some()
}

pub(super) fn valid_url_string(text: &str) -> Option<String> {
    if let Some(url) = web_url(text) {
        return Some(url);
    }
    if text.is_empty() || text.bytes().any(|byte| byte <= 0x20 || byte == 0x7f) {
        return None;
    }
    Some(text.to_owned())
}

pub(super) fn file_path_url(path: &str, is_directory: bool) -> String {
    let path = match path.trim_end_matches('/') {
        "" if !is_directory => "/",
        trimmed if !is_directory => trimmed,
        _ => path,
    };
    let mut url = String::from("file://");
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=:@/".contains(&byte) {
            url.push(char::from(byte));
        } else {
            escape(&mut url, byte);
        }
    }
    if is_directory && !url.ends_with('/') {
        url.push('/');
    }
    url
}

fn percent_decode_path(text: &str) -> Option<String> {
    if !text.contains('%') {
        return Some(text.to_owned());
    }
    let mut bytes = text.bytes();
    let mut decoded = Vec::with_capacity(text.len());
    let digit = |byte: u8| char::from(byte).to_digit(16);
    while let Some(byte) = bytes.next() {
        decoded.push(match byte {
            b'%' => (digit(bytes.next()?)? << 4 | digit(bytes.next()?)?) as u8,
            byte => byte,
        });
    }
    String::from_utf8(decoded).ok()
}

pub(super) fn file_entry(uri: &str, is_directory: bool) -> Option<FileEntry> {
    let lower = uri.to_lowercase();
    if !lower.starts_with("file:/") || lower.contains("%2f") || uri.contains('?') || uri.contains('#') {
        return None;
    }
    let location = uri.get(5..)?;
    let rest = location.strip_prefix("//").unwrap_or(location);
    let slash = rest.find('/')?;
    let host = &rest[..slash];
    if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") {
        return None;
    }
    let path = percent_decode_path(&rest[slash..])?;
    if path.contains('\0') {
        return None;
    }
    Some(FileEntry { path, is_directory })
}

fn mozilla_text(data: &[u8]) -> Option<String> {
    let (pairs, rest) = data.as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    let units = pairs.iter().map(|&pair| u16::from_le_bytes(pair));
    char::decode_utf16(units).collect::<Result<_, _>>().ok()
}

fn is_blank(letter: char) -> bool {
    matches!(
        letter,
        '\0' | '\t' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200b}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
    )
}

pub(super) fn parse_links(data: &[u8], format: &str) -> Links {
    let mut found = Links::default();
    if normalized(format) == MOZILLA {
        if let Some(text) = mozilla_text(data) {
            let text = text.trim_start_matches('\u{feff}');
            let list = text.split_once('\0').map_or(text, |(list, _)| list);
            for uri in list.lines().step_by(2) {
                if let Some(url) = web_url(uri) {
                    found.web.push(url);
                }
            }
        }
        return found;
    }
    for line in data.split(|&byte| byte == b'\n' || byte == b'\r').filter(|line| !line.is_empty()) {
        let line = line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(line);
        let Ok(line) = std::str::from_utf8(line) else { continue };
        let uri = line.trim_matches(is_blank);
        if let Some(entry) = file_entry(uri, uri.ends_with('/')) {
            found.files.push(entry);
        } else if let Some(url) = web_url(uri) {
            found.web.push(url);
        }
    }
    found
}

pub(super) fn link_contents(links: &Links) -> Contents {
    let file_uris: Vec<String> = links.files.iter().map(FileEntry::url_string).collect();
    let web_urls: Vec<&str> = if file_uris.is_empty() {
        links.web.iter().map(String::as_str).collect()
    } else {
        links.web.iter().filter(|url| is_web_url(url)).map(String::as_str).collect()
    };
    if file_uris.is_empty() && web_urls.is_empty() {
        return Vec::new();
    }
    let mut list = String::new();
    for uri in file_uris.iter().map(String::as_str).chain(web_urls.iter().copied()) {
        list.push_str(uri);
        list.push_str("\r\n");
    }
    let mut result: Contents = vec![(URI_LIST.into(), Arc::from(list.into_bytes()))];
    if !file_uris.is_empty() {
        let mut gnome = String::from("copy");
        for uri in &file_uris {
            gnome.push('\n');
            gnome.push_str(uri);
        }
        result.push((GNOME_FILES.into(), Arc::from(gnome.into_bytes())));
    }
    if let Some(&url) = web_urls.first().filter(|url| is_web_url(url)) {
        let mut line = Vec::with_capacity((url.len() + 1) * 2);
        for unit in url.encode_utf16() {
            line.extend_from_slice(&unit.to_le_bytes());
        }
        line.extend_from_slice(b"\n\0");
        result.push((MOZILLA.into(), Arc::from(line)));
    }
    result
}
