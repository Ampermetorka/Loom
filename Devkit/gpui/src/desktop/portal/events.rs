use super::{location::LoomLocation, settings::LoomPortalAppearance, shortcuts::Shortcut};
use safer_ffi::prelude::*;
use std::{
    ptr,
    sync::{Arc, Mutex, PoisonError},
};

#[derive_ReprC]
#[repr(u32)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum LoomPortalEventKind {
    #[default]
    Connected,
    Replied,
    Answered,
    Chosen,
    Closed,
    Pressed,
    Released,
    ShortcutsChanged,
    Moved,
    LowMemory,
    AppearanceChanged,
    ContrastChanged,
    NetworkChanged,
    Restarted,
    Lost,
    AppearanceLost,
}

#[derive_ReprC]
#[repr(C)]
pub struct LoomPortalItem {
    text: char_p::Raw,
    trigger: Option<char_p::Raw>,
}

#[derive_ReprC]
#[repr(C)]
pub struct LoomPortalItems {
    data: *const LoomPortalItem,
    length: usize,
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LoomPortalNetwork {
    pub available: bool,
    pub metered: bool,
    pub connectivity: u32,
}

#[derive_ReprC]
#[repr(C)]
pub struct LoomPortalEvent {
    kind: LoomPortalEventKind,
    id: u32,
    code: u32,
    value: u32,
    text: Option<char_p::Raw>,
    session: Option<char_p::Raw>,
    items: LoomPortalItems,
    appearance: LoomPortalAppearance,
    network: LoomPortalNetwork,
    place: LoomLocation,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Event {
    pub kind: LoomPortalEventKind,
    pub id: u32,
    pub code: u32,
    pub value: u32,
    pub text: Option<String>,
    pub session: Option<String>,
    pub items: Option<Vec<Shortcut>>,
    pub appearance: LoomPortalAppearance,
    pub network: LoomPortalNetwork,
    pub place: LoomLocation,
}

impl Event {
    pub fn new(kind: LoomPortalEventKind) -> Self {
        Self { kind, ..Self::default() }
    }

    pub fn answer(id: u32) -> Self {
        Self { id, ..Self::new(LoomPortalEventKind::Replied) }
    }

    pub fn failure(id: u32) -> Self {
        Self { code: u32::MAX, ..Self::answer(id) }
    }

    pub fn send(self, receive: extern "C" fn(LoomPortalEvent)) {
        let string = |text: String| char_p::Box::try_from(text).ok();
        let (text, session) = (self.text.and_then(string), self.session.and_then(string));
        let items: Option<Vec<_>> =
            self.items.map(|items| items.into_iter().filter_map(|item| Some((string(item.id)?, item.trigger.and_then(string)))).collect());
        let rows: Option<Vec<_>> = items.as_ref().map(|items| {
            let row = |(text, trigger): &(char_p::Box, Option<char_p::Box>)| LoomPortalItem { text: text.as_ref().into(), trigger: raw(trigger) };
            items.iter().map(row).collect()
        });
        receive(LoomPortalEvent {
            kind: self.kind,
            id: self.id,
            code: self.code,
            value: self.value,
            text: raw(&text),
            session: raw(&session),
            items: LoomPortalItems { data: rows.as_ref().map_or(ptr::null(), Vec::as_ptr), length: rows.as_ref().map_or(0, Vec::len) },
            appearance: self.appearance,
            network: self.network,
            place: self.place,
        });
    }
}

fn raw(text: &Option<char_p::Box>) -> Option<char_p::Raw> {
    text.as_ref().map(|text| text.as_ref().into())
}

pub fn plain(texts: Vec<String>) -> Vec<Shortcut> {
    texts.into_iter().map(|id| Shortcut { id, trigger: None }).collect()
}

type Listener = Arc<dyn Fn(Event) + Send + Sync>;

static LISTENER: Mutex<Option<Listener>> = Mutex::new(None);

pub fn listen(listener: Listener) {
    *LISTENER.lock().unwrap_or_else(PoisonError::into_inner) = Some(listener);
}

pub fn tell(event: Event) {
    let listener = LISTENER.lock().unwrap_or_else(PoisonError::into_inner).clone();
    if let Some(listener) = listener {
        listener(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_part_is_null_and_an_empty_list_is_not() {
        type Parts = (u32, bool, bool, bool);
        static PARTS: Mutex<Vec<Parts>> = Mutex::new(Vec::new());
        extern "C" fn record(event: LoomPortalEvent) {
            PARTS.lock().unwrap().push((event.id, event.text.is_some(), event.session.is_some(), !event.items.data.is_null()));
        }

        Event::answer(1).send(record);
        Event { text: Some(String::new()), items: Some(Vec::new()), ..Event::answer(2) }.send(record);
        Event { text: Some("a\0b".into()), session: Some("s".into()), ..Event::answer(3) }.send(record);
        let expected = [(1, false, false, false), (2, true, false, true), (3, false, true, false)];
        assert_eq!(*PARTS.lock().unwrap(), expected);
    }
}
