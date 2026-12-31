use std::collections::HashMap;

const LEFT: &str = "key left by the page ";
const SHORTCUTS: &str = "0123456789DEFGHJKLMNOPQRSTW";
const CONTROL: u32 = 2;
const CONTROL_OR_ALT: u32 = 6;

#[derive(Default)]
pub struct PageKeys(HashMap<String, u32>);

pub fn script(channel: &str) -> String {
    format!(
        r#"(() => {{
    const channel = {channel};
    if (!channel) return;
    const send = channel.postMessage.bind(channel), later = setTimeout;
    addEventListener("keydown", event => {{
        if (event.isTrusted && event.ctrlKey && !event.altKey) later(() => event.defaultPrevented || send("{LEFT}" + event.keyCode));
    }}, true);
}})();"#
    )
}

fn shortcut(key: u32) -> Option<String> {
    SHORTCUTS.chars().find(|name| u32::from(*name) == key).map(|name| name.to_ascii_lowercase().to_string())
}

#[cfg(any(target_os = "windows", test))]
pub fn name(key: u32) -> Option<String> {
    if key == 27 { Some("escape".into()) } else { shortcut(key) }
}

impl PageKeys {
    pub fn asks_first(&mut self, name: &str, modifiers: u32) -> bool {
        if modifiers & CONTROL_OR_ALT == CONTROL {
            self.0.insert(name.to_owned(), modifiers);
        }
        modifiers & CONTROL_OR_ALT == 0 && name == "escape"
    }

    pub fn left(&mut self, message: &str) -> Option<Option<(String, u32)>> {
        let key = message.strip_prefix(LEFT)?;
        Some(key.parse().ok().and_then(shortcut).and_then(|name| self.0.remove_entry(&name)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_leaves_only_a_key_that_was_pressed_and_only_once() {
        let mut keys = PageKeys::default();
        let left = "key left by the page 71";
        assert_eq!(keys.left(left), Some(None));
        assert!(!keys.asks_first("g", 51));
        assert_eq!([keys.left(left), keys.left(left)], [Some(Some(("g".into(), 51))), Some(None)]);
        assert_eq!(keys.left("71"), None);
        assert_eq!(keys.left("key left by the page x"), Some(None));
    }

    #[test]
    fn only_escape_alone_is_offered_before_the_page() {
        let mut keys = PageKeys::default();
        assert!(keys.asks_first("escape", 33));
        for (name, modifiers) in [("escape", 18), ("escape", 4), ("tab", 0), ("f", 0)] {
            assert!(!keys.asks_first(name, modifiers), "{name}");
        }
        assert_eq!([27, 70, 48, 65, 116].map(name), [Some("escape".into()), Some("f".into()), Some("0".into()), None, None]);
    }
}
