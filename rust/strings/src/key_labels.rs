use crate::characters;
use std::borrow::Cow;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Keys {
    Symbols,
    Names,
    Touch,
}

impl Keys {
    pub const HERE: Self = if cfg!(any(target_os = "macos", target_os = "ios")) {
        Self::Symbols
    } else if cfg!(target_os = "android") {
        Self::Touch
    } else {
        Self::Names
    };
}

fn without_shortcut(text: &str) -> Option<&str> {
    if !text.ends_with([')', '）']) {
        return None;
    }
    let (shown, hint) = text.split_at(text.rfind(['(', '（'])?);
    hint.contains(|c| matches!(c, '←'..='⏿')).then(|| shown.trim_end_matches(char::is_whitespace))
}

fn modifier(cluster: &str) -> u8 {
    match cluster {
        "⌘" | "⌃" => 1,
        "⌥" => 2,
        "⇧" => 4,
        _ => 0,
    }
}

fn special_key(cluster: &str) -> Option<&'static str> {
    Some(match cluster {
        "↩" | "⌤" => "Enter",
        "⌅" => "Num Enter",
        "⌧" => "Num Clear",
        "⌫" => "Backspace",
        "⌦" => "Delete",
        "⎋" => "Esc",
        "⇥" => "Tab",
        "⎵" => "Space",
        "⇪" => "Caps Lock",
        "⇞" => "Page Up",
        "⇟" => "Page Down",
        "↖" => "Home",
        "↘" => "End",
        _ => return None,
    })
}

fn is_whitespace(cluster: &str) -> bool {
    cluster == "\r\n" || {
        let mut chars = cluster.chars();
        chars.next().is_some_and(char::is_whitespace) && chars.next().is_none()
    }
}

pub fn key_label(text: &str, keys: Keys, limit: usize) -> Option<Cow<'_, str>> {
    if keys == Keys::Symbols {
        return Some(Cow::Borrowed(text));
    }
    if keys == Keys::Touch
        && let Some(shown) = without_shortcut(text)
    {
        return Some(Cow::Borrowed(shown));
    }
    let might_be_key = |c: char| {
        if !('↖'..='⎵').contains(&c) { return false; }
        let mut bytes = [0; 4];
        let key = c.encode_utf8(&mut bytes);
        modifier(key) != 0 || special_key(key).is_some()
    };
    if text.is_ascii() || !text.contains(might_be_key) {
        return Some(Cow::Borrowed(text));
    }
    let mut iter = characters(text).peekable();
    let mut prefix = 0;
    let first = loop {
        let Some(cluster) = iter.next() else { return Some(Cow::Borrowed(text)) };
        if modifier(cluster) != 0 || special_key(cluster).is_some() {
            break cluster;
        }
        prefix += cluster.len();
    };
    if prefix > limit {
        return None;
    }
    let mut next = Some(first);
    let mut after = iter.next();
    let mut out = String::with_capacity(text.len());
    out.push_str(&text[..prefix]);
    while let Some(cluster) = next {
        next = after;
        after = iter.next();
        let mut flags = modifier(cluster);
        if flags == 0 {
            if let Some(key) = special_key(cluster) {
                out.push_str(key);
            } else {
                out.push_str(cluster);
            }
        } else {
            while let Some(peek) = next {
                let extra = modifier(peek);
                if extra == 0 {
                    break;
                }
                flags |= extra;
                next = after;
                after = iter.next();
            }
            let mut first = true;
            for (flag, key) in [(1, "Ctrl"), (2, "Alt"), (4, "Shift")] {
                if flags & flag == 0 {
                    continue;
                }
                if !first {
                    out.push('+');
                }
                first = false;
                out.push_str(key);
            }
            if let Some(key) = next
                && !is_whitespace(key)
                && match key {
                    "+" | "," if after == Some(" ") && iter.peek() == Some(&"+") => true,
                    "+" => matches!(after, None | Some(")" | "）")),
                    "," => !after.is_some_and(is_whitespace),
                    _ => true,
                }
            {
                out.push('+');
            }
        }
        if out.len() > limit {
            return None;
        }
    }
    Some(if out == text { Cow::Borrowed(text) } else { Cow::Owned(out) })
}
