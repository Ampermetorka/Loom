use std::collections::{BTreeMap, HashMap};
use zbus::zvariant::Value;

pub(super) const DEFAULT_SOUND: &str = "message-new-instant";

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Capabilities {
    pub(super) actions: bool,
    pub(super) body: bool,
    pub(super) body_markup: bool,
    pub(super) inhibitions: bool,
    pub(super) inline_reply: bool,
    pub(super) sound: bool,
}

impl Capabilities {
    pub(super) fn from_names(names: &[String]) -> Self {
        let has = |name: &str| names.iter().any(|item| item == name);
        Self {
            actions: has("actions"),
            body: has("body"),
            body_markup: has("body-markup"),
            inhibitions: has("inhibitions"),
            inline_reply: has("inline-reply"),
            sound: has("sound"),
        }
    }

    #[cfg(test)]
    pub(super) fn from_strs(names: &[&str]) -> Self {
        Self {
            actions: names.contains(&"actions"),
            body: names.contains(&"body"),
            body_markup: names.contains(&"body-markup"),
            inhibitions: names.contains(&"inhibitions"),
            inline_reply: names.contains(&"inline-reply"),
            sound: names.contains(&"sound"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct OwnedReply {
    pub(super) title: String,
    pub(super) placeholder: String,
    pub(super) submit: String,
}

#[derive(Clone, Copy)]
pub(super) struct Reply<'a> {
    pub(super) title: &'a str,
    pub(super) placeholder: &'a str,
    pub(super) submit: &'a str,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct OwnedRequest {
    pub(super) title: String,
    pub(super) subtitle: Option<String>,
    pub(super) body: String,
    pub(super) sound: Option<String>,
    pub(super) dismiss: Option<String>,
    pub(super) reply: Option<OwnedReply>,
}

impl OwnedRequest {
    pub(super) fn as_ref(&self) -> Request<'_> {
        Request {
            title: &self.title,
            subtitle: self.subtitle.as_deref(),
            body: &self.body,
            sound: self.sound.as_deref(),
            dismiss: self.dismiss.as_deref(),
            reply: self.reply.as_ref().map(|reply| Reply {
                title: &reply.title,
                placeholder: &reply.placeholder,
                submit: &reply.submit,
            }),
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Request<'a> {
    pub(super) title: &'a str,
    pub(super) subtitle: Option<&'a str>,
    pub(super) body: &'a str,
    pub(super) sound: Option<&'a str>,
    pub(super) dismiss: Option<&'a str>,
    pub(super) reply: Option<Reply<'a>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Open,
    Dismiss,
    Reply,
}

impl Action {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Open => "default",
            Self::Dismiss => "dismiss",
            Self::Reply => "inline-reply",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Hint {
    Text(String),
    Flag(bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Call {
    pub(super) summary: String,
    pub(super) body: String,
    pub(super) actions: Vec<(Action, String)>,
    pub(super) hints: BTreeMap<&'static str, Hint>,
}

fn bus_text(s: &str) -> String {
    s.replace('\0', "\u{FFFD}")
}

fn body(request: Request<'_>, caps: Capabilities) -> String {
    if !caps.body {
        return String::new();
    }
    let subtitle = request.subtitle.unwrap_or_default();
    let mut result = String::with_capacity(subtitle.len() + request.body.len());
    for part in [subtitle, request.body].into_iter().filter(|s| !s.is_empty()) {
        if !result.is_empty() {
            result.push('\n');
        }
        for c in part.chars() {
            match c {
                '\0' => result.push('\u{FFFD}'),
                '&' if caps.body_markup => result.push_str("&amp;"),
                '<' if caps.body_markup => result.push_str("&lt;"),
                '>' if caps.body_markup => result.push_str("&gt;"),
                _ => result.push(c),
            }
        }
    }
    result
}

pub(in crate::desktop) fn is_file(sound: &str) -> bool {
    let bytes = sound.as_bytes();
    !bytes.contains(&0) && (matches!(bytes.first(), Some(b'/' | b'\\')) || bytes.get(1) == Some(&b':'))
}

impl Call {
    pub(super) fn new(request: Request<'_>, caps: Capabilities) -> Self {
        let mut actions = Vec::new();
        let mut hints = BTreeMap::from([("category", Hint::Text("im.received".into()))]);
        if caps.actions {
            actions.push((Action::Open, String::new()));
            if let Some(title) = request.dismiss {
                actions.push((Action::Dismiss, bus_text(title)));
            }
            if let Some(reply) = request.reply.filter(|_| caps.inline_reply) {
                actions.push((Action::Reply, bus_text(reply.title)));
                hints.insert("x-kde-reply-placeholder-text", Hint::Text(bus_text(reply.placeholder)));
                hints.insert("x-kde-reply-submit-button-text", Hint::Text(bus_text(reply.submit)));
            }
        }
        if caps.sound {
            let (name, value) = match request.sound {
                Some(file) if is_file(file) => ("sound-file", Hint::Text(file.into())),
                Some(_) => ("sound-name", Hint::Text(DEFAULT_SOUND.into())),
                None => ("suppress-sound", Hint::Flag(true)),
            };
            hints.insert(name, value);
        }
        Self { summary: bus_text(request.title), body: body(request, caps), actions, hints }
    }

    pub(super) fn dbus_actions(&self) -> Vec<&str> {
        self.actions.iter().flat_map(|(action, title)| [action.name(), title.as_str()]).collect()
    }

    pub(super) fn dbus_hints<'a>(&'a self, entry: &'a str, sound_file: impl Fn(&str) -> Option<String>) -> HashMap<&'a str, Value<'a>> {
        let mut values = HashMap::with_capacity(self.hints.len() + 1);
        for (&name, hint) in &self.hints {
            let (key, value) = match hint {
                Hint::Flag(flag) => (name, Value::from(*flag)),
                Hint::Text(text) if name == "sound-file" => {
                    sound_file(text).map_or(("sound-name", Value::from(DEFAULT_SOUND)), |file| (name, Value::from(file)))
                }
                Hint::Text(text) => (name, Value::from(text.as_str())),
            };
            values.insert(key, value);
        }
        values.insert("desktop-entry", Value::from(entry));
        values
    }

    #[cfg(test)]
    pub(super) fn offers(&self, action: Action) -> bool {
        self.actions.iter().any(|(offered, _)| *offered == action)
    }
}
