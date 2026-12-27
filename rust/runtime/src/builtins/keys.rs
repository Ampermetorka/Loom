use crate::binary::Constants;
use crate::model::Value::{self, Null, String};
use crate::values::{Arena, Result, STRING_BYTES, Values};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Keys {
    Symbols,
    Names,
    Touch,
}

impl Keys {
    pub(crate) const HERE: Self = if cfg!(any(target_os = "macos", target_os = "ios")) {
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
    hint.contains(|c| matches!(c, '←'..='⏿'))
        .then(|| shown.trim_end_matches(char::is_whitespace))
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

pub(crate) fn label(
    c: &Constants<'_>,
    arena: &mut Arena,
    input: Value,
    keys: Keys,
) -> Result<Value> {
    let String(id) = input else {
        return Ok(Null);
    };
    let text = Values {
        constants: c,
        arena,
    }
    .string(id)?;
    if keys == Keys::Symbols {
        return Ok(input);
    }
    if keys == Keys::Touch
        && let Some(shown) = without_shortcut(text)
    {
        let shown = shown.to_owned();
        return arena.string(shown);
    }
    if text.is_ascii()
        || !loom_strings::characters(text)
            .any(|cluster| modifier(cluster) != 0 || special_key(cluster).is_some())
    {
        return Ok(input);
    }
    let mut iter = loom_strings::characters(text);
    let mut next = iter.next();
    let mut after = iter.next();
    let mut out = std::string::String::with_capacity(text.len());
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
                && (key != "+" || after.is_none())
                && (key != "," || !after.is_some_and(is_whitespace))
            {
                out.push('+');
            }
        }
        if out.len() > STRING_BYTES {
            return Ok(Null);
        }
    }
    if out == text {
        return Ok(input);
    }
    drop(iter);
    arena.string(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(text: &str, keys: Keys) -> std::string::String {
        let constants = Constants::default();
        let mut arena = Arena::default();
        let input = arena.string(text.to_owned()).unwrap();
        let String(id) = label(&constants, &mut arena, input, keys).unwrap() else {
            panic!()
        };
        Values {
            constants: &constants,
            arena: &arena,
        }
        .string(id)
        .unwrap()
        .to_owned()
    }

    #[test]
    fn a_phone_shows_no_shortcut_behind_a_label() {
        for (text, label) in [
            ("Search (⌘K)", "Search"),
            ("搜索（⌘K）", "搜索"),
            ("Search", "Search"),
            ("Photos (12)", "Photos (12)"),
            ("⌘C", "Ctrl+C"),
            ("Send with ⌘ + Enter", "Send with Ctrl + Enter"),
            ("Копировать: ⌘C", "Копировать: Ctrl+C"),
            ("Поиск ⌘⇧F", "Поиск Ctrl+Shift+F"),
            ("Копировать\r\n(⌘C)", "Копировать"),
        ] {
            assert_eq!(shown(text, Keys::Touch), label);
        }
        assert_eq!(shown("Search (⌘K)", Keys::Names), "Search (Ctrl+K)");
        assert_eq!(shown("Search (⌘K)", Keys::Symbols), "Search (⌘K)");
    }

    #[test]
    fn unicode_labels_preserve_grapheme_clusters() {
        for (text, expected) in [
            ("Копировать (⌘C)", "Копировать (Ctrl+C)"),
            ("搜索（⌘K）", "搜索（Ctrl+K）"),
            ("🔍 Поиск (⌘⇧F)", "🔍 Поиск (Ctrl+Shift+F)"),
            ("Cafe\u{301} (⌥↩)", "Cafe\u{301} (Alt+Enter)"),
            ("Флаг ⌘🇫🇷", "Флаг Ctrl+🇫🇷"),
            ("Семья 👨‍👩‍👧‍👦 (⌘⇧G)", "Семья 👨‍👩‍👧‍👦 (Ctrl+Shift+G)"),
            ("⌘\r\nC", "Ctrl\r\nC"),
            ("⌘,\r\nC", "Ctrl,\r\nC"),
            ("⌘ \u{301}C", "Ctrl+ \u{301}C"),
            ("⌘+", "Ctrl++"),
            ("⌘+C", "Ctrl+C"),
            ("⌘+\u{301}C", "Ctrl++\u{301}C"),
            ("⌘, b", "Ctrl, b"),
            ("⌘,b", "Ctrl+,b"),
            ("⌘,", "Ctrl+,"),
            ("⌘\u{301}C", "⌘\u{301}C"),
            ("⌘⌘\u{301}", "Ctrl+⌘\u{301}"),
            ("↩\u{301}", "↩\u{301}"),
            ("Привет", "Привет"),
            ("⌘⌃⌥⇧⌤⌫⌦⎋⇥⎵⇪⇞⇟↖↘", "Ctrl+Alt+Shift+EnterBackspaceDeleteEscTabSpaceCaps LockPage UpPage DownHomeEnd"),
        ] {
            assert_eq!(shown(text, Keys::Names), expected, "Names for {text:?}");
            assert_eq!(shown(text, Keys::Symbols), text, "Symbols for {text:?}");
        }
    }

    #[test]
    fn expanded_label_over_limit_returns_null() {
        let constants = Constants::default();
        let mut arena = Arena::default();
        let text = "⇞".repeat(STRING_BYTES / 3);
        let input = arena.string(text).unwrap();
        assert!(matches!(label(&constants, &mut arena, input, Keys::Names), Ok(Null)));
    }
}
