use std::borrow::Cow;
use std::collections::HashSet;
use super::text::utf8;
use icu_segmenter::GraphemeClusterSegmenter;

pub(super) const FILE_LIMIT: usize = 4096;
pub(super) const PAYLOAD_LIMIT: usize = 64 << 20;

const DEVICES: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];
const PORTS: [&str; 12] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "¹", "²", "³"];

pub(super) fn boundary(text: &str, at: usize) -> bool {
    GraphemeClusterSegmenter::new().segment_str(text).take_while(|end| *end <= at).any(|end| end == at)
}

fn prefix(s: &str, p: &str) -> bool {
    s.starts_with(p) && boundary(s, p.len())
}

fn device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end_matches(' ');
    if stem.chars().nth(7).is_some() {
        return false;
    }
    let stem = stem.to_uppercase();
    let port = stem.strip_prefix("COM").or(stem.strip_prefix("LPT"));
    DEVICES.contains(&stem.as_str()) || port.is_some_and(|port| PORTS.contains(&port))
}

pub(super) fn valid_path(path: &str) -> bool {
    if path.encode_utf16().count() >= 32768 || path.bytes().any(|b| b < 32 || b == b'/') {
        return false;
    }
    if prefix(path, "\\\\") {
        return path[2..].split_once('\\').is_some_and(|(host, rest)| {
            !matches!(host, "" | "." | "?") && !rest.is_empty() && !rest.starts_with('\\')
        });
    }
    matches!(path.as_bytes(), [drive, b':', b'\\', ..] if drive.is_ascii_alphabetic())
}

pub(super) fn normalize_path(raw: &str) -> Option<Cow<'_, str>> {
    if raw.is_empty() || raw.encode_utf16().count() >= 32768 {
        return None;
    }
    let path = if prefix(raw, "\\\\?\\") {
        let rest = &raw[4..];
        if rest.len() > 4 && rest.as_bytes()[..4].eq_ignore_ascii_case(b"unc\\") && boundary(rest, 4) {
            Cow::Owned(format!("\\\\{}", &rest[4..]))
        } else {
            Cow::Borrowed(rest)
        }
    } else {
        Cow::Borrowed(raw)
    };
    valid_path(&path).then_some(path)
}

fn item(name: &str) -> bool {
    !name.is_empty()
        && !name.ends_with(['.', ' '])
        && !name.bytes().any(|b| b"<>:\"|?*".contains(&b))
        && !device(name)
}

pub(super) fn is_local_item(path: &str) -> bool {
    if prefix(path, "\\") {
        return false;
    }
    let rest = path.char_indices().nth(3).map_or("", |(i, _)| &path[i..]);
    rest.is_empty() || rest.split('\\').all(item)
}

pub(super) fn is_share_item(path: &str) -> bool {
    if !prefix(path, "\\\\") {
        return false;
    }
    let mut parts = path[2..].split('\\');
    let Some(server) = parts.next() else { return false };
    let Some(share) = parts.next() else { return false };
    item(server)
        && item(share)
        && !share.eq_ignore_ascii_case("pipe")
        && !share.eq_ignore_ascii_case("mailslot")
        && parts.clone().next().is_some()
        && parts.all(item)
}

pub(super) fn allowed(path: &str) -> bool {
    path.len() > 3 && !path.as_bytes().contains(&127) && (is_local_item(path) || is_share_item(path))
}

fn key(path: &str) -> String {
    if path.is_ascii() { path.to_ascii_lowercase() } else { path.chars().flat_map(char::to_lowercase).collect() }
}

pub(super) fn encode_files<'a>(paths: impl IntoIterator<Item = &'a str>) -> Option<Vec<u8>> {
    let mut seen = HashSet::new();
    let mut data = vec![0; 20];
    data[0] = 20;
    data[16] = 1;
    for path in paths {
        if !valid_path(path) || !allowed(path) || !seen.insert(key(path)) {
            continue;
        }
        for u in path.encode_utf16().chain([0]) {
            data.extend_from_slice(&u.to_le_bytes());
        }
        if seen.len() == FILE_LIMIT {
            break;
        }
    }
    if seen.is_empty() {
        return None;
    }
    data.extend_from_slice(&[0, 0]);
    Some(data)
}

pub(super) fn decode_files(data: &[u8]) -> Vec<String> {
    let mut paths = Vec::new();
    if !(20..=PAYLOAD_LIMIT).contains(&data.len()) {
        return paths;
    }
    let offset = u32::from_le_bytes(data[..4].try_into().unwrap()) as usize;
    if !(20..=data.len()).contains(&offset) {
        return paths;
    }
    let mut seen = HashSet::new();
    let mut rest = &data[offset..];
    let wide = data[16..20] != [0; 4];
    while paths.len() < FILE_LIMIT {
        let raw = if wide {
            let mut units = rest.as_chunks::<2>().0.iter().copied().map(u16::from_le_bytes);
            let Some(n) = units.position(|u| u == 0) else { break };
            if n == 0 {
                break;
            }
            let part = &rest[..n * 2];
            rest = &rest[n * 2 + 2..];
            if n >= 32768 {
                continue;
            }
            Cow::Owned(
                char::decode_utf16(part.as_chunks::<2>().0.iter().copied().map(u16::from_le_bytes))
                    .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
                    .collect::<String>(),
            )
        } else {
            let Some(n) = rest.iter().position(|&b| b == 0) else { break };
            if n == 0 {
                break;
            }
            let part = &rest[..n];
            rest = &rest[n + 1..];
            let Some(path) = utf8(part) else { continue };
            Cow::Borrowed(path)
        };
        if let Some(path) = normalize_path(&raw)
            && allowed(&path)
            && seen.insert(key(&path))
        {
            paths.push(path.into_owned());
        }
    }
    paths
}

pub(super) fn narrowed(input: &[u8], wide: impl Fn(&[u8]) -> Option<String>) -> Option<Vec<u8>> {
    if !(20..=PAYLOAD_LIMIT).contains(&input.len()) || input[16..20] != [0; 4] {
        return None;
    }
    let offset = u32::from_le_bytes(input[..4].try_into().ok()?) as usize;
    if !(20..=input.len()).contains(&offset) || std::str::from_utf8(&input[offset..]).is_ok() {
        return None;
    }
    let mut output = input[..offset].to_vec();
    let ended = input.iter().rposition(|byte| *byte == 0).map_or(offset, |last| (last + 1).max(offset));
    for path in input[offset..ended].split(|byte| *byte == 0).take_while(|path| !path.is_empty()) {
        if std::str::from_utf8(path).is_ok() {
            output.extend_from_slice(path);
        } else {
            let Some(path) = wide(path).filter(|_| path.len() < 4 * 32768) else { continue };
            output.extend_from_slice(path.as_bytes());
        }
        if output.len() >= PAYLOAD_LIMIT {
            return None;
        }
        output.push(0);
    }
    Some(output)
}
