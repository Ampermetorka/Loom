use safer_ffi::prelude::*;

pub(super) const ACTIVATED: u32 = 2;
pub(super) const SECONDARY: u32 = 3;
pub(super) const PICKED: u32 = 4;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Descriptor {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) icon: String,
    pub(super) tooltip: String,
    pub(super) menu: Vec<MenuEntry>,
}

impl Descriptor {
    pub(super) fn read(
        id: char_p::Ref<'_>,
        title: char_p::Ref<'_>,
        icon: char_p::Ref<'_>,
        tooltip: char_p::Ref<'_>,
        entries: c_slice::Ref<'_, LoomTrayEntry>,
        text: c_slice::Ref<'_, u8>,
    ) -> Option<Self> {
        let menu = parse(entries.as_slice(), text.as_slice())?;
        let [id, title, icon, tooltip] = [id, title, icon, tooltip].map(|value| value.to_str().to_owned());
        Some(Self { id, title, icon, tooltip, menu })
    }
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomTrayString {
    pub(super) start: usize,
    pub(super) end: usize,
}

impl LoomTrayString {
    fn get(self, text: &[u8]) -> Option<&str> {
        std::str::from_utf8(text.get(self.start..self.end)?).ok()
    }
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomTrayEntry {
    pub(super) children: usize,
    pub(super) name: LoomTrayString,
    pub(super) key: LoomTrayString,
    pub(super) label: LoomTrayString,
    pub(super) separator: bool,
    pub(super) checked: bool,
    pub(super) enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct MenuEntry {
    pub(super) children: usize,
    pub(super) name: String,
    pub(super) key: String,
    pub(super) label: String,
    pub(super) separator: bool,
    pub(super) checked: bool,
    pub(super) enabled: bool,
}

pub(super) fn parse(entries: &[LoomTrayEntry], text: &[u8]) -> Option<Vec<MenuEntry>> {
    let mut parsed = Vec::with_capacity(entries.len());
    let mut parents: Vec<usize> = Vec::new();
    let mut end = 0;
    for entry in entries {
        let name = entry.name.get(text)?;
        let key = entry.key.get(text)?;
        let label = entry.label.get(text)?;
        end = end.max(entry.name.end).max(entry.key.end).max(entry.label.end);
        if let Some(left) = parents.last_mut() {
            *left -= 1;
            if *left == 0 {
                parents.pop();
            }
        }
        if entry.separator {
            if entry.children != 0 {
                return None;
            }
        } else if entry.children != 0 {
            parents.push(entry.children);
        }
        parsed.push(MenuEntry {
            children: entry.children,
            name: name.to_owned(),
            key: key.to_owned(),
            label: label.to_owned(),
            separator: entry.separator,
            checked: entry.checked,
            enabled: entry.enabled,
        });
    }
    if !parents.is_empty() || end != text.len() {
        return None;
    }
    Some(parsed)
}

#[cfg(test)]
pub(super) fn append(text: &mut Vec<u8>, value: &str) -> LoomTrayString {
    let start = text.len();
    text.extend_from_slice(value.as_bytes());
    LoomTrayString { start, end: text.len() }
}

#[cfg(test)]
pub(super) fn batch(items: &[(&str, Option<&str>, usize)]) -> (Vec<LoomTrayEntry>, Vec<u8>) {
    let mut text = Vec::new();
    let mut entries = Vec::new();
    for &(name, label, children) in items {
        let name = append(&mut text, name);
        entries.push(LoomTrayEntry {
            children,
            name,
            key: name,
            label: append(&mut text, label.unwrap_or_default()),
            separator: label.is_none(),
            checked: false,
            enabled: true,
        });
    }
    (entries, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_menu_arrives_whole_with_its_nesting_and_names() {
        let (mut rows, text) = batch(&[("open", Some("Open"), 0), ("line", None, 0), ("mute", Some("Звук"), 1), ("hour", Some("🔕\0 1 час"), 0), ("quit", Some("Quit"), 0)]);
        (rows[2].checked, rows[4].enabled) = (true, false);
        let item = Descriptor::read(c"tg".into(), c"Loom".into(), c"tray.png".into(), c"2 unread".into(), rows[..].into(), text[..].into()).unwrap();
        assert_eq!([&item.id, &item.title, &item.icon, &item.tooltip], ["tg", "Loom", "tray.png", "2 unread"]);
        let menu: Vec<_> = item.menu.iter().map(|row| (row.name.as_str(), row.label.as_str(), row.children, [row.separator, row.checked, row.enabled])).collect();
        assert_eq!(
            menu,
            [
                ("open", "Open", 0, [false, false, true]),
                ("line", "", 0, [true, false, true]),
                ("mute", "Звук", 1, [false, true, true]),
                ("hour", "🔕\0 1 час", 0, [false, false, true]),
                ("quit", "Quit", 0, [false, false, false]),
            ]
        );
        assert!(Descriptor::read(c"".into(), c"".into(), c"".into(), c"".into(), rows[..3].into(), text[..].into()).is_none());
    }
}
