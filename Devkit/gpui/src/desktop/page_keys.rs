const LEFT: &str = "key left by the page ";
const SHORTCUTS: &str = "0123456789DEFGHJKLMNOPQRSTW";
const SHIFT: u32 = 1;
const CONTROL: u32 = 2;
const CONTROL_OR_ALT: u32 = 6;

#[derive(Default)]
pub struct PageKeys(Vec<(String, u32)>);

pub fn script(channel: &str) -> String {
    format!(
        r#"(() => {{
    const channel = {channel};
    if (!channel) return;
    const send = channel.postMessage.bind(channel), later = setTimeout;
    addEventListener("keydown", event => {{
        if (event.isTrusted && event.ctrlKey && !event.altKey) later(() => event.defaultPrevented || send("{LEFT}" + event.keyCode + (event.shiftKey ? " shift" : "")));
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
        if modifiers & CONTROL_OR_ALT == CONTROL && name.len() == 1 && SHORTCUTS.contains(&name.to_ascii_uppercase()) {
            self.0.push((name.to_owned(), modifiers));
        }
        modifiers & CONTROL_OR_ALT == 0 && name == "escape"
    }

    pub fn left(&mut self, message: &str) -> Option<Option<(String, u32)>> {
        let key = message.strip_prefix(LEFT)?;
        let (key, shift) = key.strip_suffix(" shift").map_or((key, 0), |key| (key, SHIFT));
        let name = key.parse().ok().and_then(shortcut);
        let press = self.0.iter().position(|(pressed, modifiers)| name.as_ref() == Some(pressed) && modifiers & SHIFT == shift);
        Some(press.and_then(|press| self.0.drain(..=press).next_back()))
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_leaves_only_a_key_that_was_pressed_and_only_once() {
        let mut keys = PageKeys::default();
        let left = "key left by the page 71 shift";
        assert_eq!(keys.left(left), Some(None));
        assert!(!keys.asks_first("g", 51));
        assert_eq!([keys.left(left), keys.left(left)], [Some(Some(("g".into(), 51))), Some(None)]);
        assert_eq!(keys.left("71"), None);
        assert_eq!(keys.left("key left by the page x"), Some(None));
    }

    #[test]
    fn each_answer_of_the_page_finds_its_own_press() {
        for (presses, answers, offered) in [
            ([19, 18], ["71 shift", "71"], vec![19, 18]),
            ([19, 18], ["71", "71 shift"], vec![18]),
            ([18, 18], ["71", "71"], vec![18, 18]),
        ] {
            let mut keys = PageKeys::default();
            presses.iter().for_each(|&modifiers| assert!(!keys.asks_first("g", modifiers)));
            let found = answers.iter().filter_map(|key| keys.left(&format!("key left by the page {key}"))?);
            assert_eq!(found.map(|(_, modifiers)| modifiers).collect::<Vec<_>>(), offered, "{presses:?} {answers:?}");
        }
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
