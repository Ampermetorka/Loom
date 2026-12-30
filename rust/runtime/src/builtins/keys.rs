use crate::binary::Constants;
use crate::model::Value::{self, Null, String};
use crate::values::{Arena, Result, STRING_BYTES, Values};
pub(crate) use loom_strings::Keys;
use std::borrow::Cow;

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
    let shown = match loom_strings::key_label(text, keys, STRING_BYTES) {
        None => return Ok(Null),
        Some(Cow::Borrowed(shown)) if shown.len() == text.len() => return Ok(input),
        Some(shown) => shown.into_owned(),
    };
    arena.string(shown)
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
