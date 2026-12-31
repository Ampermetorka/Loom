use std::borrow::Cow;

#[derive(Clone, Copy)]
struct Parts<'a> {
    scheme: Option<&'a str>,
    authority: Option<&'a str>,
    path: &'a str,
    query: Option<&'a str>,
    fragment: Option<&'a str>,
}

fn is_plain(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=".contains(&byte)
}

fn is_scheme(text: &str) -> bool {
    text.is_empty() || text.starts_with(|first: char| first.is_ascii_alphabetic()) && text.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"+-.".contains(&byte))
}

fn is_escape(text: &[u8]) -> bool {
    matches!(text, [b'%', high, low, ..] if high.is_ascii_hexdigit() && low.is_ascii_hexdigit())
}

fn escaped(text: &str, more: &[u8]) -> String {
    let bytes = text.as_bytes();
    let mut result = String::with_capacity(bytes.len());
    for (index, byte) in bytes.iter().enumerate() {
        if is_plain(*byte) || more.contains(byte) || is_escape(&bytes[index..]) {
            result.push(char::from(*byte));
        } else {
            result.push_str(&format!("%{byte:02X}"));
        }
    }
    result
}

fn unescaped(text: &str) -> Option<String> {
    let mut bytes = text.as_bytes();
    let mut result = Vec::with_capacity(bytes.len());
    while let [first, rest @ ..] = bytes {
        if is_escape(bytes) {
            result.push(u8::from_str_radix(std::str::from_utf8(&bytes[1..3]).ok()?, 16).ok()?);
            bytes = &bytes[3..];
        } else {
            result.push(*first);
            bytes = rest;
        }
    }
    String::from_utf8(result).ok()
}

fn is_host(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.iter().enumerate().all(|(index, byte)| is_plain(*byte) || is_escape(&bytes[index..]))
}

fn split(text: &str) -> Parts<'_> {
    let (text, fragment) = text.split_once('#').map_or((text, None), |(text, fragment)| (text, Some(fragment)));
    let (text, query) = text.split_once('?').map_or((text, None), |(text, query)| (text, Some(query)));
    let (scheme, rest) = text.split_once(':').filter(|(scheme, _)| is_scheme(scheme)).map_or((None, text), |(scheme, rest)| (Some(scheme), rest));
    let (authority, path) = rest.strip_prefix("//").map_or((None, rest), |rest| {
        let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        (Some(authority), path)
    });
    Parts { scheme, authority, path, query, fragment }
}

fn split_authority(authority: &str) -> Option<(Option<&str>, &str, Option<&str>)> {
    let (user, place) = authority.rsplit_once('@').map_or((None, authority), |(user, place)| (Some(user), place));
    let end = if place.starts_with('[') { place.find(']')? + 1 } else { place.find(':').unwrap_or(place.len()) };
    let (host, port) = place.split_at(end);
    let port = if port.is_empty() { None } else { Some(port.strip_prefix(':').filter(|port| port.bytes().all(|digit| digit.is_ascii_digit()))?) };
    Some((user, host, port))
}

impl Parts<'_> {
    fn joined(&self) -> String {
        let mut text = String::new();
        if let Some(scheme) = self.scheme {
            text += &format!("{scheme}:");
        }
        if let Some(authority) = self.authority {
            text += &format!("//{authority}");
        }
        text += self.path;
        for (mark, part) in [('?', self.query), ('#', self.fragment)] {
            if let Some(part) = part {
                text.push(mark);
                text += part;
            }
        }
        text
    }
}

pub fn read(text: &str) -> Option<String> {
    let parts = split(text);
    if text.is_empty() || parts.scheme.is_none() && parts.path.split_once(':').is_some_and(|(start, _)| !start.contains('/') && escaped(start, b"@") != start) {
        return None;
    }
    let authority = match parts.authority {
        Some(authority) => {
            let (user, host, port) = split_authority(authority)?;
            let host = if host.is_ascii() { Cow::Borrowed(host) } else { Cow::Owned(url::Host::parse(host).ok()?.to_string()) };
            if !host.starts_with('[') && !is_host(&host) {
                return None;
            }
            let user = user.map_or_else(String::new, |user| escaped(user, b":") + "@");
            Some(format!("{user}{host}{}", port.map_or_else(String::new, |port| format!(":{port}"))))
        }
        None => None,
    };
    let (path, query, fragment) = (escaped(parts.path, b":@/"), parts.query.map(|query| escaped(query, b":@/?")), parts.fragment.map(|fragment| escaped(fragment, b":@/?")));
    Some(Parts { authority: authority.as_deref(), path: &path, query: query.as_deref(), fragment: fragment.as_deref(), ..parts }.joined())
}

#[cfg(any(target_os = "linux", test))]
fn without_dots(path: &str) -> String {
    let (root, path) = path.strip_prefix('/').map_or(("", path), |path| ("/", path));
    let mut kept: Vec<&str> = Vec::new();
    let mut parts = path.split('/').peekable();
    while let Some(part) = parts.next() {
        let is_last = parts.peek().is_none();
        match part {
            "." => {}
            ".." if kept.last().is_some_and(|last| *last != "..") => {
                kept.pop();
            }
            _ => {
                kept.push(part);
                continue;
            }
        }
        if is_last {
            kept.push("");
        }
    }
    let path = root.to_owned() + &kept.join("/");
    if path.is_empty() { ".".into() } else { path }
}

#[cfg(any(target_os = "linux", test))]
fn normal(address: &str) -> Option<String> {
    let parts = split(address);
    let scheme = parts.scheme.map(str::to_ascii_lowercase);
    let is_rooted = parts.path.starts_with('/');
    let authority = match parts.authority {
        Some(authority) => {
            let (user, host, port) = split_authority(authority)?;
            let host = if host.starts_with('[') { host.to_lowercase() } else { unescaped(host)?.to_lowercase() };
            if !host.starts_with('[') && !is_host(&host) {
                return None;
            }
            let user = user.map_or_else(String::new, |user| {
                let (name, word) = user.split_once(':').map_or((user, None), |(name, word)| (name, Some(word)));
                format!("{name}{}@", word.map_or_else(String::new, |word| format!(":{}", word.replace(':', "%3A"))))
            });
            let port = port.map(|port| port.parse::<i64>().map_or_else(|_| port.to_owned(), |port| port.to_string()));
            let port = port.filter(|port| (!port.is_empty() || host.starts_with('[')) && !matches!((scheme.as_deref(), port.as_str()), (Some("http"), "80") | (Some("https"), "443")));
            Some(format!("{user}{host}{}", port.map_or_else(String::new, |port| format!(":{port}"))))
        }
        None => (is_rooted && scheme.is_some()).then(String::new),
    };
    let path = if parts.path.is_empty() {
        "/".into()
    } else if scheme.is_some() && !is_rooted {
        parts.path.to_owned()
    } else {
        without_dots(parts.path)
    };
    Some(Parts { scheme: scheme.as_deref(), authority: authority.as_deref(), path: &path, ..parts }.joined())
}

#[cfg(any(target_os = "linux", test))]
pub fn same(one: &str, other: &str) -> bool {
    one == other || normal(one) == normal(other)
}

#[cfg(any(target_os = "linux", test))]
pub fn is_part(address: &str, page: Option<&str>) -> bool {
    address.split_once('#').is_some_and(|(address, _)| page.is_some_and(|page| page.split('#').next() == Some(address)))
}

pub fn is_script(address: &str) -> bool {
    let address: String = address.trim_start_matches(|first| first <= ' ').chars().filter(|part| !matches!(part, '\t' | '\n' | '\r')).collect();
    split(&address).scheme.is_some_and(|scheme| scheme.eq_ignore_ascii_case("javascript"))
}

#[cfg(any(target_os = "windows", test))]
pub fn rooted(address: &str) -> Option<String> {
    let parts = split(address);
    if !parts.scheme.is_some_and(|scheme| ["http", "https"].iter().any(|known| scheme.eq_ignore_ascii_case(known))) {
        return Some(format!("{address}/"));
    }
    let (_, host, _) = split_authority(parts.authority?)?;
    let (start, rest) = address.split_at(address.find(['?', '#']).unwrap_or(address.len()));
    (!host.is_empty() && parts.path.is_empty()).then(|| format!("{start}/{rest}"))
}

pub fn origin(address: Option<&str>) -> Option<(String, String, Option<i64>)> {
    let address = read(address?)?;
    let parts = split(&address);
    let (_, host, port) = split_authority(parts.authority?)?;
    let (scheme, host) = (parts.scheme?.to_ascii_lowercase(), unescaped(host)?.to_lowercase());
    (!scheme.is_empty() && !host.is_empty()).then(|| (scheme, host, port.and_then(|port| port.parse().ok()).filter(|port| *port != 0)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::page_json::{Json, Parts};

    #[test]
    fn addresses_are_read_as_foundation_reads_them() {
        let ascii = |host: String| if host.is_ascii() { host } else { url::Host::parse(&host).unwrap().to_string() };
        let (mut texts, mut pairs) = (0, 0);
        for line in include_str!("web_addresses.txt").lines() {
            let row = Parts::read(line).unwrap();
            if let Some(text) = row.text("text") {
                let address = read(&text);
                assert_eq!(address, row.text("read"), "{text:?}");
                assert_eq!(address.as_deref().and_then(normal), row.text("normal"), "{text:?}");
                let list: Vec<_> = row.list("origin").iter().filter_map(Json::text).collect();
                let known = <[String; 3]>::try_from(list).ok().map(|[scheme, host, port]| (scheme, ascii(host), port.parse().ok()));
                assert_eq!(origin(Some(&text)), known, "{text:?}");
                texts += 1;
            } else {
                let [one, other] = ["one", "other"].map(|side| read(&row.text(side).unwrap()).unwrap());
                assert_eq!(same(&one, &other), row.flag("same").unwrap(), "{one} {other}");
                pairs += 1;
            }
        }
        assert_eq!((texts, pairs), (235, 69));
    }

    #[test]
    fn a_part_belongs_to_the_page_before_its_mark() {
        let page = Some("https://a.test/one#old");
        assert!(is_part("https://a.test/one#new", page) && is_part("https://a.test/one#", page));
        assert!(!is_part("https://a.test/one", page) && !is_part("https://a.test/two#new", page) && !is_part("https://a.test/one#new", None));
    }

    #[test]
    fn a_script_is_known_in_any_case() {
        for address in ["java\tscript:1", "java\nscript:1", "java\rscript:1", "javascript\t:1", " javascript:1", "\u{1}\tjavascript:1"] {
            assert!(is_script(address), "{address:?}");
        }
        assert!(is_script("javascript:alert(1)") && is_script("JavaScript:1"));
        assert!(!is_script("https://a.test/javascript:1") && !is_script("javascript"));
    }
}
