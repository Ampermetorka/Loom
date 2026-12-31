use super::{
    COUNT_LIMIT, URI_LIMIT,
    events::{Event, plain},
    location::request_handle,
};
use icu_segmenter::GraphemeClusterSegmenter;
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    env, fs,
    io::Read,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, PoisonError},
    thread,
};
use zbus::zvariant::{OwnedValue, Value};

pub const INTERFACE: &str = "org.freedesktop.portal.FileChooser";
pub const CODE_OK: u32 = 0;
pub const CODE_CANCELLED: u32 = 1;
const COMPONENT_LIMIT: usize = 255;
const SMALL_EXTENSION_LIMIT: usize = 16;
const FALLBACK_SEPARATOR: &str = "//\n";
const HEX: &[u8; 16] = b"0123456789ABCDEF";
const MEDIA: [(&str, &str, &str, &[&str]); 3] = [
    (
        "public.image",
        "Images",
        "image/*",
        &["jpg", "jpeg", "jpe", "jfif", "png", "heic", "heif", "tiff", "tif", "gif", "webp", "bmp", "ico", "psd", "svg"],
    ),
    (
        "public.movie",
        "Videos",
        "video/*",
        &["mp4", "mpg4", "3gp", "3gpp", "3g2", "3gp2", "mov", "qt", "m4v", "mkv", "webm", "avi"],
    ),
    (
        "public.audio",
        "Audio",
        "audio/*",
        &["mp3", "wav", "m4a", "ogg", "aac", "aiff", "aif", "flac", "caf", "opus", "oga"],
    ),
];

pub type PortalFilter = (String, Vec<(u32, String)>);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilterRule {
    Glob(String),
    MimeType(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileFilter {
    pub name: String,
    pub rules: Vec<FilterRule>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spec {
    pub save: bool,
    pub modal: bool,
    pub multiple: bool,
    pub directory: bool,
    pub parent: String,
    pub title: String,
    pub accept_label: Option<String>,
    pub current_folder: Option<String>,
    pub current_name: Option<String>,
    pub filters: Vec<FileFilter>,
}

impl Spec {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        save: bool,
        modal: bool,
        multiple: bool,
        directory: bool,
        parent: &str,
        title: &str,
        button: &str,
        folder: &str,
        name: &str,
        extensions: Option<&[&str]>,
        content_types: Option<&[&str]>,
    ) -> Self {
        let directory = !save && directory;
        let multiple = !save && multiple;
        let filters = if save {
            extensions.and_then(filter_from_extensions).into_iter().collect()
        } else if directory {
            Vec::new()
        } else if let Some(extensions) = extensions {
            filter_from_extensions(extensions).into_iter().collect()
        } else if let Some(types) = content_types {
            filter_from_media(types).into_iter().collect()
        } else {
            Vec::new()
        };
        let current_name = if save { suggested_name(name, extensions.unwrap_or(&[])) } else { None };
        Self {
            save,
            modal,
            multiple,
            directory,
            parent: label(parent).unwrap_or_default().to_owned(),
            title: label(title).unwrap_or_default().to_owned(),
            accept_label: label(button).map(|text| text.replace('_', "__")),
            current_folder: folder_path(folder),
            current_name,
            filters,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn from_ffi(
        save: bool,
        modal: bool,
        multiple: bool,
        directory: bool,
        parent: &str,
        title: &str,
        button: &str,
        folder: &str,
        name: &str,
        filters: &str,
    ) -> Self {
        let mut extensions = Vec::new();
        let mut content_types = Vec::new();
        let mut has_extensions = false;
        let mut has_types = false;
        for line in filters.lines() {
            if let Some(ext) = line.strip_prefix("e:") {
                has_extensions = true;
                extensions.push(ext);
            } else if let Some(kind) = line.strip_prefix("t:") {
                has_types = true;
                content_types.push(kind);
            }
        }
        Self::new(
            save,
            modal,
            multiple,
            directory,
            parent,
            title,
            button,
            folder,
            name,
            has_extensions.then_some(extensions.as_slice()),
            has_types.then_some(content_types.as_slice()),
        )
    }

    pub fn member(&self) -> &'static str {
        if self.save { "SaveFile" } else { "OpenFile" }
    }

    pub fn portal_options<'a>(&'a self, token: &'a str) -> HashMap<&'static str, Value<'a>> {
        let mut options = HashMap::new();
        options.insert("handle_token", Value::from(token));
        options.insert("modal", Value::from(self.modal));
        if !self.save {
            options.insert("multiple", Value::from(self.multiple));
            options.insert("directory", Value::from(self.directory));
        }
        if let Some(folder) = &self.current_folder {
            let mut bytes = Vec::with_capacity(folder.len() + 1);
            bytes.extend_from_slice(folder.as_bytes());
            bytes.push(0);
            options.insert("current_folder", Value::from(bytes));
        }
        if self.save
            && let Some(name) = &self.current_name
        {
            options.insert("current_name", Value::from(name.as_str()));
        }
        if let Some(label) = &self.accept_label {
            options.insert("accept_label", Value::from(label.as_str()));
        }
        if !self.filters.is_empty() {
            let filters: Vec<PortalFilter> = self
                .filters
                .iter()
                .map(|filter| {
                    let rules = filter
                        .rules
                        .iter()
                        .map(|rule| match rule {
                            FilterRule::Glob(pattern) => (0u32, pattern.clone()),
                            FilterRule::MimeType(mime) => (1u32, mime.clone()),
                        })
                        .collect();
                    (filter.name.clone(), rules)
                })
                .collect();
            options.insert("filters", Value::from(filters));
        }
        options
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Chosen { id: u32, paths: Vec<String> },
    Cancelled(u32),
    Failed(u32),
}

impl Outcome {
    pub fn into_event(self) -> Event {
        match self {
            Self::Chosen { id, paths } => Event { code: CODE_OK, items: Some(plain(paths)), ..Event::answer(id) },
            Self::Cancelled(id) => Event { code: CODE_CANCELLED, ..Event::answer(id) },
            Self::Failed(id) => Event::failure(id),
        }
    }
}

#[derive(Default)]
struct FallbackSlot {
    cancelled: bool,
    child: Option<Child>,
}

#[derive(Clone, Default)]
pub struct FallbackHandle(Arc<Mutex<FallbackSlot>>);

impl FallbackHandle {
    pub fn cancel(&self) {
        let mut slot = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        slot.cancelled = true;
        if let Some(child) = slot.child.as_mut() {
            let _ = child.kill();
        }
    }

    fn is_cancelled(&self) -> bool {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).cancelled
    }

    fn attach(&self, mut child: Child) -> bool {
        let mut slot = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if slot.cancelled {
            let _ = child.kill();
            let _ = child.wait();
            return false;
        }
        slot.child = Some(child);
        true
    }

    fn take(&self) -> Option<Child> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).child.take()
    }
}

pub enum Action {
    Call { id: u32, token: String, spec: Spec },
    CloseRequest(String),
    RunFallback { id: u32, spec: Spec, handle: FallbackHandle, folders: Option<Vec<PathBuf>> },
    CancelFallback(FallbackHandle),
    Finish(Outcome),
}

enum Stage {
    Calling { expected_handle: String, spec: Spec },
    Waiting { handle: String, spec: Spec },
    Fallback { handle: FallbackHandle },
}

impl Stage {
    fn response_handle(&self) -> Option<&str> {
        match self {
            Self::Calling { expected_handle, .. } => Some(expected_handle),
            Self::Waiting { handle, .. } => Some(handle),
            Self::Fallback { .. } => None,
        }
    }

    fn into_spec(self) -> Option<Spec> {
        match self {
            Self::Calling { spec, .. } | Self::Waiting { spec, .. } => Some(spec),
            Self::Fallback { .. } => None,
        }
    }
}

#[derive(Default)]
pub struct Manager {
    next_token: u64,
    requests: HashMap<u32, Stage>,
    cancelled_calling: HashMap<u32, String>,
    fallback_folders: Option<Vec<PathBuf>>,
}

impl Manager {
    #[cfg(test)]
    pub fn set_fallback_folders(&mut self, folders: Option<Vec<PathBuf>>) {
        self.fallback_folders = folders;
    }

    pub fn start(&mut self, id: u32, spec: Spec, unique_name: &str) -> Vec<Action> {
        let mut actions = self.cancel(id);
        self.cancelled_calling.remove(&id);
        let token = self.make_token();
        let expected_handle = request_handle(unique_name, &token);
        self.requests.insert(id, Stage::Calling { expected_handle, spec: spec.clone() });
        actions.push(Action::Call { id, token, spec });
        actions
    }

    pub fn on_reply(&mut self, id: u32, actual: Option<String>, missing: bool) -> Vec<Action> {
        if self.cancelled_calling.remove(&id).is_some() {
            return actual.map_or_else(Vec::new, |handle| vec![Action::CloseRequest(handle)]);
        }
        let Some(stage) = self.requests.remove(&id) else {
            return Vec::new();
        };
        let Stage::Calling { spec, .. } = stage else {
            self.requests.insert(id, stage);
            return Vec::new();
        };
        if let Some(handle) = actual {
            self.requests.insert(id, Stage::Waiting { handle, spec });
            return Vec::new();
        }
        if missing {
            let handle = FallbackHandle::default();
            self.requests.insert(id, Stage::Fallback { handle: handle.clone() });
            return vec![Action::RunFallback { id, spec, handle, folders: self.fallback_folders.clone() }];
        }
        vec![Action::Finish(Outcome::Failed(id))]
    }

    pub fn on_timeout(&mut self, id: u32) -> Vec<Action> {
        if let Some(expected) = self.cancelled_calling.remove(&id) {
            return vec![Action::CloseRequest(expected)];
        }
        if !matches!(self.requests.get(&id), Some(Stage::Calling { .. })) {
            return Vec::new();
        }
        let Some(Stage::Calling { expected_handle, .. }) = self.requests.remove(&id) else {
            return Vec::new();
        };
        vec![Action::CloseRequest(expected_handle), Action::Finish(Outcome::Failed(id))]
    }

    pub fn on_response(&mut self, handle: &str, code: u32, results: Option<&HashMap<String, OwnedValue>>) -> Option<Vec<Action>> {
        let id = self.requests.iter().find_map(|(&id, stage)| (stage.response_handle() == Some(handle)).then_some(id))?;
        let spec = self.requests.remove(&id)?.into_spec()?;
        let outcome = parse_response(id, code, results, spec.multiple, spec.save);
        Some(vec![Action::Finish(outcome)])
    }

    pub fn on_fallback_finished(&mut self, id: u32, outcome: Outcome) -> Vec<Action> {
        if !matches!(self.requests.get(&id), Some(Stage::Fallback { .. })) {
            return Vec::new();
        }
        self.requests.remove(&id);
        vec![Action::Finish(outcome)]
    }

    pub fn cancel(&mut self, id: u32) -> Vec<Action> {
        match self.requests.remove(&id) {
            Some(Stage::Calling { expected_handle, .. }) => {
                self.cancelled_calling.insert(id, expected_handle);
                Vec::new()
            }
            Some(Stage::Waiting { handle, .. }) => vec![Action::CloseRequest(handle)],
            Some(Stage::Fallback { handle }) => vec![Action::CancelFallback(handle)],
            None => Vec::new(),
        }
    }

    pub fn service_lost(&mut self) -> Vec<Action> {
        self.cancelled_calling.clear();
        let mut ids: Vec<u32> = self
            .requests
            .iter()
            .filter_map(|(&id, stage)| matches!(stage, Stage::Calling { .. } | Stage::Waiting { .. }).then_some(id))
            .collect();
        ids.sort_unstable();
        for &id in &ids {
            self.requests.remove(&id);
        }
        ids.into_iter().map(|id| Action::Finish(Outcome::Failed(id))).collect()
    }

    pub fn connection_lost(&mut self) -> Vec<Action> {
        self.cancelled_calling.clear();
        let mut entries: Vec<(u32, Stage)> = self.requests.drain().collect();
        entries.sort_by_key(|(id, _)| *id);
        let mut actions = Vec::new();
        for (id, stage) in entries {
            if let Stage::Fallback { handle } = stage {
                actions.push(Action::CancelFallback(handle));
            }
            actions.push(Action::Finish(Outcome::Failed(id)));
        }
        actions
    }

    fn make_token(&mut self) -> String {
        self.next_token += 1;
        format!("loom_dlg_{}", self.next_token)
    }
}

pub fn label(text: &str) -> Option<&str> {
    (!text.is_empty() && !text.contains('\0')).then_some(text)
}

fn clusters(text: &str) -> impl Iterator<Item = &str> {
    let mut breaks = GraphemeClusterSegmenter::new().segment_str(text);
    let mut start = breaks.next().unwrap_or(0);
    std::iter::from_fn(move || {
        let end = breaks.next()?;
        let cluster = &text[start..end];
        start = end;
        Some(cluster)
    })
}

fn is_bidi_control(letter: char) -> bool {
    matches!(letter, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

fn is_control(letter: char) -> bool {
    let value = u32::from(letter);
    if value >> 16 == 0xe {
        return matches!(value & 0xff, 0x01 | 0x20..=0x7f);
    }
    letter.is_control()
        || matches!(
            letter,
            '\u{ad}'
                | '\u{600}'..='\u{605}'
                | '\u{61c}'
                | '\u{6dd}'
                | '\u{70f}'
                | '\u{890}'..='\u{891}'
                | '\u{8e2}'
                | '\u{180e}'
                | '\u{200b}'..='\u{200f}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{2064}'
                | '\u{2066}'..='\u{206f}'
                | '\u{feff}'
                | '\u{fff9}'..='\u{fffb}'
                | '\u{110bd}'
                | '\u{110cd}'
                | '\u{13430}'..='\u{1343f}'
                | '\u{1bca0}'..='\u{1bca3}'
                | '\u{1d173}'..='\u{1d17a}'
        )
}

fn is_unsafe_ascii(byte: u8) -> bool {
    byte <= b' ' || byte == 0x7f || matches!(byte, b'<' | b'>' | b':' | b'"' | b'/' | b'\\' | b'|' | b'?' | b'*' | b';' | b'[' | b']')
}

fn ends_with_a_dot(item: &str) -> bool {
    let bytes = item.as_bytes();
    if bytes.last() != Some(&b'.') {
        return false;
    }
    if bytes.len() == 1 || (0x20..=0x7e).contains(&bytes[bytes.len() - 2]) {
        return true;
    }
    clusters(item).last() == Some(".")
}

fn folded(text: &str) -> Cow<'_, str> {
    if text.as_bytes().iter().any(u8::is_ascii_uppercase) {
        text.to_ascii_lowercase().into()
    } else {
        text.into()
    }
}

pub fn usable<'a>(extensions: &[&'a str]) -> Vec<&'a str> {
    let is_unsafe = |letter: char| letter == ' ' || is_control(letter) || "<>:\"/\\|?*;[]".contains(letter) || is_bidi_control(letter);
    let mut small: Vec<Cow<'a, str>> = Vec::new();
    let mut large: Option<HashSet<Cow<'a, str>>> = None;
    let mut kept: Vec<&str> = Vec::with_capacity(extensions.len().min(SMALL_EXTENSION_LIMIT));
    let compare_directly = extensions.len() <= SMALL_EXTENSION_LIMIT;
    for &raw in extensions {
        let item = raw.trim_start_matches('.');
        if item.is_empty() || ends_with_a_dot(item) {
            continue;
        }
        let unsafe_char = if item.is_ascii() {
            item.as_bytes().iter().copied().any(is_unsafe_ascii)
        } else {
            item.chars().any(is_unsafe)
        };
        if unsafe_char {
            continue;
        }
        if compare_directly {
            if !kept.iter().any(|existing| existing.eq_ignore_ascii_case(item)) {
                kept.push(item);
            }
            continue;
        }
        let key = folded(item);
        if let Some(seen) = &mut large {
            if seen.insert(key) {
                kept.push(item);
            }
        } else if !small.iter().any(|existing| existing == &key) {
            if small.len() == SMALL_EXTENSION_LIMIT {
                let mut seen = HashSet::with_capacity(extensions.len());
                seen.extend(small.drain(..));
                seen.insert(key);
                large = Some(seen);
            } else {
                small.push(key);
            }
            kept.push(item);
        }
    }
    kept
}

fn glob(suffix: &str) -> String {
    let mut out = String::with_capacity(2 + suffix.len() * 4);
    out.push_str("*.");
    for cluster in clusters(suffix) {
        if cluster.len() == 1 && cluster.as_bytes()[0].is_ascii_alphabetic() {
            let byte = cluster.as_bytes()[0];
            out.push('[');
            out.push(byte.to_ascii_lowercase() as char);
            out.push(byte.to_ascii_uppercase() as char);
            out.push(']');
        } else {
            out.push_str(cluster);
        }
    }
    out
}

fn filter_from_extensions(extensions: &[&str]) -> Option<FileFilter> {
    let usable = usable(extensions);
    if usable.is_empty() {
        return None;
    }
    let name = usable.iter().map(|ext| format!("*.{ext}")).collect::<Vec<_>>().join(", ");
    let rules = usable.into_iter().map(|ext| FilterRule::Glob(glob(ext))).collect();
    Some(FileFilter { name, rules })
}

fn filter_from_media(types: &[&str]) -> Option<FileFilter> {
    let mut mask = 0u8;
    for &kind in types {
        let bit = match kind {
            "public.image" => 1,
            "public.movie" => 2,
            "public.audio" => 4,
            _ => return None,
        };
        mask |= bit;
    }
    if mask == 0 {
        return None;
    }
    let mut names = Vec::new();
    let mut rules = Vec::new();
    for (index, &(_, name, mime, _)) in MEDIA.iter().enumerate() {
        if mask & (1 << index) != 0 {
            names.push(name);
            rules.push(FilterRule::MimeType(mime.to_owned()));
        }
    }
    Some(FileFilter { name: names.join(", "), rules })
}

fn globs_for_rule(rule: &FilterRule) -> Vec<String> {
    match rule {
        FilterRule::Glob(pattern) => vec![pattern.clone()],
        FilterRule::MimeType(mime) => MEDIA
            .iter()
            .find(|&&(_, _, kind, _)| kind == mime)
            .map(|&(_, _, _, extensions)| extensions.iter().map(|ext| glob(ext)).collect())
            .unwrap_or_default(),
    }
}

fn component(name: &str) -> Option<Cow<'_, str>> {
    let is_illegal = |letter: char| letter == '/' || letter == '\0' || is_bidi_control(letter);
    let has_illegal = if name.is_ascii() {
        name.contains('/') || name.contains('\0')
    } else {
        name.chars().any(is_illegal)
    };
    let name: Cow<'_, str> = if has_illegal { name.replace(is_illegal, "_").into() } else { name.into() };
    Some(name).filter(|name| !matches!(name.as_ref(), "" | "." | ".."))
}

fn ending(name: &str, extensions: &[&str]) -> Option<usize> {
    let bytes = name.as_bytes();
    let mut found = None;
    let mut best_len = 0;
    for &extension in extensions {
        let need = extension.len() + 1;
        if need <= best_len || need > bytes.len() {
            continue;
        }
        let start = bytes.len() - need;
        if bytes[start] == b'.' && bytes[start + 1..].eq_ignore_ascii_case(extension.as_bytes()) {
            best_len = need;
            found = Some(start);
        }
    }
    found
}

fn complete<'a>(name: &'a str, extensions: &[&str]) -> Option<Cow<'a, str>> {
    let name = component(name)?;
    match extensions.first() {
        Some(first) if ending(&name, extensions).is_none() => {
            let mut out = String::with_capacity(name.len() + 1 + first.len());
            out.push_str(&name);
            out.push('.');
            out.push_str(first);
            Some(Cow::Owned(out))
        }
        _ => Some(name),
    }
}

fn shortened(name: &str, extensions: &[&str]) -> Option<String> {
    let dot = || name.rfind('.').filter(|&place| place > 0);
    let start = ending(name, extensions).or_else(dot).unwrap_or(name.len());
    let (stem, suffix) = name.split_at(start);
    let mut room = COMPONENT_LIMIT.checked_sub(suffix.len())?;
    let end = if stem.is_ascii() && !stem.as_bytes().contains(&b'\r') {
        room.min(stem.len())
    } else {
        let mut kept = 0;
        for cluster in clusters(stem) {
            let Some(left) = room.checked_sub(cluster.len()) else { break };
            (room, kept) = (left, kept + cluster.len());
        }
        kept
    };
    if end == 0 {
        return None;
    }
    let mut out = String::with_capacity(end + suffix.len());
    out.push_str(&stem[..end]);
    out.push_str(suffix);
    Some(out)
}

pub fn suggested_name(wished: &str, extensions: &[&str]) -> Option<String> {
    let extensions = usable(extensions);
    let name = complete(wished, &extensions)?;
    if name.len() <= COMPONENT_LIMIT {
        return Some(name.into_owned());
    }
    let trimmed = shortened(&name, &extensions)?;
    let name = complete(&trimmed, &extensions)?;
    Some(name.into_owned()).filter(|name| name.len() <= COMPONENT_LIMIT)
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hi = hex_nibble(*bytes.get(i + 1)?)?;
            let lo = hex_nibble(*bytes.get(i + 2)?)?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn contains_percent_slash(uri: &str) -> bool {
    uri.as_bytes().windows(3).any(|w| w[0] == b'%' && w[1] == b'2' && matches!(w[2], b'f' | b'F'))
}

pub fn file_path(uri: &str) -> Option<String> {
    if uri.len() > URI_LIMIT
        || uri.chars().any(char::is_control)
        || uri.len() < 6
        || !uri.as_bytes()[..6].eq_ignore_ascii_case(b"file:/")
        || contains_percent_slash(uri)
        || uri.contains('?')
        || uri.contains('#')
    {
        return None;
    }
    let location = &uri[5..];
    let rest = location.strip_prefix("//").unwrap_or(location);
    let slash = rest.find('/')?;
    let host = &rest[..slash];
    if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") {
        return None;
    }
    let path = percent_decode(&rest[slash..])?;
    (!path.contains('\0')).then_some(path)
}

pub fn folder_path(uri: &str) -> Option<String> {
    let mut path = file_path(uri)?;
    while path.len() > 1 && path.ends_with('/') {
        path.pop();
    }
    Some(path)
}

fn file_url_string(path: &str) -> String {
    let mut out = String::with_capacity(7 + path.len());
    out.push_str("file://");
    for &byte in path.as_bytes() {
        let keep = byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'/' | b'-' | b'.' | b'_' | b'~' | b'!' | b'$' | b'&' | b'\'' | b'(' | b')' | b'*' | b'+' | b',' | b';' | b'=' | b':' | b'@'
            );
        if keep {
            out.push(byte as char);
        } else {
            out.push('%');
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 0x0f) as usize] as char);
        }
    }
    out
}

pub fn parse_uris(id: u32, code: u32, uris: Vec<String>, multiple: bool, save: bool) -> Outcome {
    match code {
        0 => {
            if uris.is_empty() || uris.len() > COUNT_LIMIT || (uris.len() > 1 && !(multiple && !save)) {
                return Outcome::Failed(id);
            }
            let mut paths = Vec::with_capacity(uris.len());
            for uri in &uris {
                let Some(path) = file_path(uri) else {
                    return Outcome::Failed(id);
                };
                paths.push(path);
            }
            Outcome::Chosen { id, paths }
        }
        1 | 2 => Outcome::Cancelled(id),
        _ => Outcome::Failed(id),
    }
}

pub fn parse_response(id: u32, code: u32, results: Option<&HashMap<String, OwnedValue>>, multiple: bool, save: bool) -> Outcome {
    if code != 0 {
        return parse_uris(id, code, Vec::new(), multiple, save);
    }
    let Some(uris) = results
        .and_then(|results| results.get("uris"))
        .and_then(|value| value.try_clone().ok())
        .and_then(|value| Vec::<String>::try_from(value).ok())
    else {
        return Outcome::Failed(id);
    };
    parse_uris(id, 0, uris, multiple, save)
}

fn default_folders() -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = env::var_os("PATH")
        .map(|path| env::split_paths(&path).collect())
        .unwrap_or_default();
    for fallback in ["/usr/bin", "/usr/local/bin", "/bin"] {
        folders.push(PathBuf::from(fallback));
    }
    folders
}

fn is_executable_file(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

fn find_program(names: &[&str], folders: &[PathBuf]) -> Option<PathBuf> {
    for &name in names {
        for folder in folders {
            if !folder.is_absolute() {
                continue;
            }
            let candidate = folder.join(name);
            if is_executable_file(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

fn fallback_place(spec: &Spec, home: &str) -> Option<String> {
    if spec.current_folder.is_none() && spec.current_name.is_none() {
        return None;
    }
    let folder = spec.current_folder.as_deref().unwrap_or(home);
    let name = spec.current_name.as_deref().unwrap_or("");
    Some(format!("{folder}/{name}"))
}

fn fallback_filters(spec: &Spec, format_arg: impl Fn(&str, &str) -> String) -> Vec<String> {
    spec.filters
        .iter()
        .filter_map(|filter| {
            let globs: Vec<String> = filter.rules.iter().flat_map(globs_for_rule).collect();
            (!globs.is_empty()).then(|| format_arg(&filter.name, &globs.join(" ")))
        })
        .collect()
}

fn zenity_args(spec: &Spec, home: &str) -> Vec<String> {
    let mut args = vec!["--file-selection".to_owned()];
    if let Some(place) = fallback_place(spec, home) {
        args.push(format!("--filename={place}"));
    }
    if spec.save {
        args.push("--save".to_owned());
        args.push("--confirm-overwrite".to_owned());
    }
    if spec.directory {
        args.push("--directory".to_owned());
    }
    if spec.multiple {
        args.push("--multiple".to_owned());
        args.push(format!("--separator={FALLBACK_SEPARATOR}"));
    }
    args.extend(fallback_filters(spec, |name, globs| format!("--file-filter={name} | {globs}")));
    args
}

fn kdialog_args(spec: &Spec, home: &str, urls: bool) -> Vec<String> {
    let place = fallback_place(spec, home).unwrap_or_else(|| home.to_owned());
    if spec.directory {
        return vec!["--getexistingdirectory".to_owned(), place];
    }
    let filters = fallback_filters(spec, |_, globs| globs.to_owned());
    let mut args = if spec.save {
        vec!["--getsavefilename".to_owned(), file_url_string(&place)]
    } else if urls {
        vec!["--getopenurl".to_owned(), place]
    } else {
        vec!["--getopenfilename".to_owned(), place]
    };
    args.extend(filters);
    if urls {
        args.push("--multiple".to_owned());
        args.push("--separate-output".to_owned());
    }
    args
}

fn fallback_outcome(id: u32, spec: &Spec, zenity: bool, urls: bool, code: u32, data: &[u8]) -> Outcome {
    if code != 0 || data.last() != Some(&b'\n') {
        return parse_uris(id, code, Vec::new(), spec.multiple, spec.save);
    }
    let Ok(text) = std::str::from_utf8(&data[..data.len() - 1]) else {
        return Outcome::Failed(id);
    };
    if urls {
        let uris: Vec<String> = text.split('\n').map(str::to_owned).collect();
        return parse_uris(id, 0, uris, spec.multiple, spec.save);
    }
    let paths: Vec<String> = if zenity && spec.multiple {
        text.split(FALLBACK_SEPARATOR).map(str::to_owned).collect()
    } else {
        vec![text.to_owned()]
    };
    let valid = !paths.is_empty()
        && paths.len() <= COUNT_LIMIT
        && (paths.len() == 1 || (spec.multiple && !spec.save))
        && paths.iter().all(|path| path.starts_with('/') && !path.contains('\0'));
    if valid {
        Outcome::Chosen { id, paths }
    } else {
        Outcome::Failed(id)
    }
}

pub fn run_fallback(
    id: u32,
    spec: Spec,
    handle: FallbackHandle,
    folders: Option<Vec<PathBuf>>,
    done: impl FnOnce(Outcome) + Send + 'static,
) {
    let folders = folders.unwrap_or_else(default_folders);
    let programs: [&str; 2] = if spec.multiple && spec.directory { ["zenity", "kdialog"] } else { ["kdialog", "zenity"] };
    let Some(program) = find_program(&programs, &folders) else {
        done(Outcome::Failed(id));
        return;
    };
    let zenity = program.file_name().and_then(|name| name.to_str()) == Some("zenity");
    let urls = !zenity && spec.multiple && !spec.directory;
    let home = env::var("HOME").unwrap_or_default();
    let args = if zenity { zenity_args(&spec, &home) } else { kdialog_args(&spec, &home, urls) };
    let finish = Arc::new(Mutex::new(Some(done)));
    let report = {
        let finish = finish.clone();
        move |outcome| {
            if let Some(done) = finish.lock().unwrap_or_else(PoisonError::into_inner).take() {
                done(outcome);
            }
        }
    };
    let spawned = thread::Builder::new().name("loom-file-dialog".into()).spawn(move || {
        if handle.is_cancelled() {
            report(Outcome::Cancelled(id));
            return;
        }
        let Ok(mut child) = Command::new(&program)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        else {
            report(Outcome::Failed(id));
            return;
        };
        let Some(mut stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            report(Outcome::Failed(id));
            return;
        };
        if !handle.attach(child) {
            report(Outcome::Cancelled(id));
            return;
        }
        let mut data = Vec::new();
        let _ = stdout.read_to_end(&mut data);
        let status = handle.take().and_then(|mut child| child.wait().ok());
        let code = status.and_then(|status| status.code()).and_then(|code| u32::try_from(code).ok()).unwrap_or(2);
        report(fallback_outcome(id, &spec, zenity, urls, code, &data));
    });
    if spawned.is_err()
        && let Some(done) = finish.lock().unwrap_or_else(PoisonError::into_inner).take()
    {
        done(Outcome::Failed(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::test_folder::TestFolder;
    use std::{sync::mpsc, time::Duration};

    const SENDER: &str = ":1.7";

    fn open_spec(
        multiple: bool,
        directory: bool,
        extensions: Option<&[&str]>,
        content_types: Option<&[&str]>,
        folder: &str,
        title: &str,
        button: &str,
    ) -> Spec {
        Spec::new(false, true, multiple, directory, "", title, button, folder, "", extensions, content_types)
    }

    fn save_spec(name: &str, extensions: Option<&[&str]>, folder: &str) -> Spec {
        Spec::new(true, true, false, false, "", "", "", folder, name, extensions, None)
    }

    fn results_map(uris: &[&str]) -> HashMap<String, OwnedValue> {
        let uris: Vec<String> = uris.iter().map(|uri| uri.to_string()).collect();
        HashMap::from([("uris".into(), OwnedValue::try_from(Value::from(uris)).unwrap())])
    }

    fn install_script(folder: &TestFolder, name: &str, body: &str) {
        let log = folder.path("log");
        let script = format!("#!/bin/sh\nprintf '%s\\0' {name} \"$@\" > '{log}'\n{body}\n");
        folder.write(name, &script);
        fs::set_permissions(folder.path(name), fs::Permissions::from_mode(0o700)).unwrap();
    }

    fn read_logged_args(folder: &TestFolder) -> Vec<String> {
        let Ok(bytes) = fs::read(folder.path("log")) else {
            return Vec::new();
        };
        bytes
            .split(|&byte| byte == 0)
            .filter(|part| !part.is_empty())
            .map(|part| String::from_utf8(part.to_vec()).unwrap())
            .collect()
    }

    fn run_fallback_sync(folder: &TestFolder, spec: Spec) -> (Outcome, Vec<String>) {
        let _ = fs::remove_file(folder.path("log"));
        let (tx, rx) = mpsc::channel();
        let folders = Some(vec![PathBuf::from("relative"), PathBuf::from(folder.path("")).parent().unwrap().join(Path::new(&folder.path("")).file_name().unwrap())]);
        run_fallback(1, spec, FallbackHandle::default(), folders, move |outcome| {
            let _ = tx.send(outcome);
        });
        let outcome = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        (outcome, read_logged_args(folder))
    }

    fn start_call(manager: &mut Manager, id: u32, spec: Spec) -> String {
        let actions = manager.start(id, spec, SENDER);
        match actions.as_slice() {
            [Action::Call { id: got, token, .. }] if *got == id => request_handle(SENDER, token),
            _ => panic!("expected single Call action"),
        }
    }

    fn assert_idle(manager: &Manager) {
        assert!(manager.requests.is_empty());
        assert!(manager.cancelled_calling.is_empty());
    }

    #[test]
    fn save_name_matches_filter_and_fits_linux_file_component() {
        assert_eq!(suggested_name("report.É", &["é"]), Some("report.É.é".into()));
        let decomposed = suggested_name("report.e\u{301}", &["é"]).unwrap();
        assert_eq!(decomposed.as_bytes(), "report.e\u{301}.é".as_bytes());
        let stem = "猫".repeat(83);
        assert_eq!(suggested_name(&format!("{stem}ab.png"), &[]), Some(format!("{stem}ab.png")));
        assert_eq!(suggested_name(&format!("{stem}👩‍💻x"), &["png"]), Some(format!("{stem}.png")));
        let archive = "a".repeat(248);
        assert_eq!(suggested_name(&format!("{archive}long.Tar.GZ"), &["gz", "tar.gz"]), Some(format!("{archive}.Tar.GZ")));
        assert_eq!(suggested_name(&format!("a.{}", "x".repeat(254)), &[]), None);
        assert_eq!(suggested_name("report/\u{301}01.txt", &[]), Some("report_\u{301}01.txt".into()));

        let folder = TestFolder::new();
        for (option, expected) in [
            (suggested_name(&format!("{stem}猫猫.png"), &[]), format!("{stem}.png")),
            (suggested_name("report/\u{301}01.txt", &["txt"]), "report_\u{301}01.txt".into()),
        ] {
            let name = option.unwrap();
            assert_eq!(name.as_bytes(), expected.as_bytes());
            folder.write(&name, "x");
        }
    }

    #[test]
    fn requests_match_the_ones_the_recorded_portal_accepted() {
        let files = "file:///home/runner/portal/files/";
        let folder = "file:///home/runner/portal/%D0%9F%D0%B0%D0%BF%D0%BA%D0%B0%20%D1%81%20%D1%84%D0%B0%D0%B9%D0%BB%D0%B0%D0%BC%D0%B8/";
        let txt_filter: Vec<PortalFilter> = vec![("*.txt".into(), vec![(0, "*.[tT][xX][tT]".into())])];

        let exchanges: [(&str, Spec, &str, HashMap<&str, Value<'static>>); 7] = [
            (
                "open_file",
                open_spec(false, false, Some(&["txt"]), None, files, "", ""),
                "OpenFile",
                HashMap::from([
                    ("current_folder", Value::from(b"/home/runner/portal/files\0".to_vec())),
                    ("directory", Value::from(false)),
                    ("filters", Value::from(txt_filter.clone())),
                    ("handle_token", Value::from("tg_open_file")),
                    ("modal", Value::from(true)),
                    ("multiple", Value::from(false)),
                ]),
            ),
            (
                "open_files",
                open_spec(true, false, Some(&["txt"]), None, files, "", ""),
                "OpenFile",
                HashMap::from([
                    ("current_folder", Value::from(b"/home/runner/portal/files\0".to_vec())),
                    ("directory", Value::from(false)),
                    ("filters", Value::from(txt_filter.clone())),
                    ("handle_token", Value::from("tg_open_files")),
                    ("modal", Value::from(true)),
                    ("multiple", Value::from(true)),
                ]),
            ),
            (
                "open_folder",
                open_spec(false, true, None, None, folder, "", ""),
                "OpenFile",
                HashMap::from([
                    ("current_folder", Value::from("/home/runner/portal/Папка с файлами\0".as_bytes().to_vec())),
                    ("directory", Value::from(true)),
                    ("handle_token", Value::from("tg_open_folder")),
                    ("modal", Value::from(true)),
                    ("multiple", Value::from(false)),
                ]),
            ),
            (
                "save_file",
                save_spec("Отчёт 2.txt", Some(&["txt"]), files),
                "SaveFile",
                HashMap::from([
                    ("current_folder", Value::from(b"/home/runner/portal/files\0".to_vec())),
                    ("current_name", Value::from("Отчёт 2.txt")),
                    ("filters", Value::from(txt_filter)),
                    ("handle_token", Value::from("tg_save_file")),
                    ("modal", Value::from(true)),
                ]),
            ),
            (
                "cancel_button",
                open_spec(false, false, None, None, files, "", ""),
                "OpenFile",
                HashMap::from([
                    ("current_folder", Value::from(b"/home/runner/portal/files\0".to_vec())),
                    ("directory", Value::from(false)),
                    ("handle_token", Value::from("tg_cancel_button")),
                    ("modal", Value::from(true)),
                    ("multiple", Value::from(false)),
                ]),
            ),
            (
                "escape",
                open_spec(false, false, None, None, files, "", ""),
                "OpenFile",
                HashMap::from([
                    ("current_folder", Value::from(b"/home/runner/portal/files\0".to_vec())),
                    ("directory", Value::from(false)),
                    ("handle_token", Value::from("tg_escape")),
                    ("modal", Value::from(true)),
                    ("multiple", Value::from(false)),
                ]),
            ),
            (
                "closed_by_caller",
                open_spec(false, false, None, None, files, "", ""),
                "OpenFile",
                HashMap::from([
                    ("current_folder", Value::from(b"/home/runner/portal/files\0".to_vec())),
                    ("directory", Value::from(false)),
                    ("handle_token", Value::from("tg_closed_by_caller")),
                    ("modal", Value::from(true)),
                    ("multiple", Value::from(false)),
                ]),
            ),
        ];

        for (name, spec, method, expected_options) in exchanges {
            let token = format!("tg_{name}");
            assert_eq!(spec.member(), method, "{name}");
            assert_eq!(spec.portal_options(&token), expected_options, "{name}");
        }
    }

    #[test]
    fn recorded_responses_keep_order_and_unicode_names() {
        let open_file = parse_uris(
            1,
            0,
            vec!["file:///home/runner/portal/files/%D0%9E%D1%82%D1%87%D1%91%D1%82%20%E2%84%961.txt".into()],
            false,
            false,
        );
        assert_eq!(open_file, Outcome::Chosen { id: 1, paths: vec!["/home/runner/portal/files/Отчёт №1.txt".into()] });

        let open_files = parse_uris(
            2,
            0,
            vec![
                "file:///home/runner/portal/files/a%20b.txt".into(),
                "file:///home/runner/portal/files/c%231%25.txt".into(),
                "file:///home/runner/portal/files/%D0%9E%D1%82%D1%87%D1%91%D1%82%20%E2%84%961.txt".into(),
            ],
            true,
            false,
        );
        let Outcome::Chosen { paths, .. } = open_files else { panic!("expected chosen") };
        let names: Vec<&str> = paths.iter().map(|path| Path::new(path).file_name().unwrap().to_str().unwrap()).collect();
        assert_eq!(names, ["a b.txt", "c#1%.txt", "Отчёт №1.txt"]);

        let open_folder = parse_uris(
            3,
            0,
            vec!["file:///home/runner/portal/%D0%9F%D0%B0%D0%BF%D0%BA%D0%B0%20%D1%81%20%D1%84%D0%B0%D0%B9%D0%BB%D0%B0%D0%BC%D0%B8".into()],
            false,
            false,
        );
        assert_eq!(open_folder, Outcome::Chosen { id: 3, paths: vec!["/home/runner/portal/Папка с файлами".into()] });

        let save_file = parse_uris(
            4,
            0,
            vec!["file:///home/runner/portal/files/%D0%9E%D1%82%D1%87%D1%91%D1%82%202.txt".into()],
            false,
            true,
        );
        assert_eq!(save_file, Outcome::Chosen { id: 4, paths: vec!["/home/runner/portal/files/Отчёт 2.txt".into()] });

        assert_eq!(parse_uris(5, 1, Vec::new(), false, false), Outcome::Cancelled(5));
        assert_eq!(parse_uris(6, 2, Vec::new(), false, false), Outcome::Cancelled(6));
    }

    #[test]
    fn unusable_responses_fail() {
        let rejected = [
            "https://example.com/a",
            "smb://host/a",
            "file://host/a",
            "file:relative",
            "file:localhost/a",
            "file:/bad%ZZ",
            "file:///a?b",
            "file:///a#b",
            "file:///a%00b",
            "file:///a%2Fb",
            "file:/a%2fb",
            "file:///%FF",
            "/a",
            "",
            "file:///a\n",
            "é",
        ];
        for uri in rejected {
            assert_eq!(parse_uris(1, 0, vec![uri.into()], false, false), Outcome::Failed(1), "{uri}");
            assert_eq!(parse_uris(2, 0, vec!["file:///ok".into(), uri.into()], true, false), Outcome::Failed(2), "{uri}");
        }
        assert_eq!(parse_uris(3, 0, Vec::new(), true, false), Outcome::Failed(3));
        assert_eq!(parse_uris(4, 0, vec!["file:///a".into(), "file:///b".into()], false, false), Outcome::Failed(4));
        assert_eq!(parse_uris(5, 3, vec!["file:///a".into()], false, false), Outcome::Failed(5));
        assert_eq!(parse_uris(6, 0, vec![format!("file:///{}", "a".repeat(URI_LIMIT))], false, false), Outcome::Failed(6));
        assert_eq!(parse_uris(7, 0, vec!["file:///a".into(); COUNT_LIMIT + 1], true, false), Outcome::Failed(7));
        let accepted = parse_uris(
            8,
            0,
            vec!["FILE://localhost/a".into(), "FILE:/b%20c".into(), "file:///d%252Fe".into()],
            true,
            false,
        );
        assert_eq!(accepted, Outcome::Chosen { id: 8, paths: vec!["/a".into(), "/b c".into(), "/d%2Fe".into()] });
    }

    #[test]
    fn parents_and_modality() {
        let sheet = Spec::new(false, true, false, false, "x11:1a", "", "", "", "", None, None);
        assert_eq!(sheet.parent, "x11:1a");
        assert_eq!(sheet.portal_options("t").get("modal"), Some(&Value::from(true)));

        let plain_sheet = Spec::new(false, true, false, false, "", "", "", "", "", None, None);
        assert_eq!(plain_sheet.parent, "");

        let floating = Spec::new(false, false, false, false, "", "", "", "", "", None, None);
        assert_eq!(floating.parent, "");
        assert_eq!(floating.portal_options("t").get("modal"), Some(&Value::from(false)));

        assert_eq!(request_handle(":1.42", "t1"), "/org/freedesktop/portal/desktop/request/1_42/t1");
    }

    #[test]
    fn filters_map_media_types_and_extensions() {
        let images = open_spec(false, false, None, Some(&["public.image", "public.movie"]), "", "", "");
        assert_eq!(
            images.filters,
            vec![FileFilter {
                name: "Images, Videos".into(),
                rules: vec![FilterRule::MimeType("image/*".into()), FilterRule::MimeType("video/*".into())],
            }]
        );
        assert!(open_spec(false, false, None, Some(&["public.image", "org.example.unknown"]), "", "", "").filters.is_empty());
        assert!(open_spec(false, false, Some(&[]), None, "", "", "").filters.is_empty());
        assert!(open_spec(false, true, Some(&["png"]), None, "", "", "").filters.is_empty());

        let mixed = open_spec(false, false, Some(&["png", "mp4"]), None, "", "", "");
        assert!(!mixed.directory);
        assert_eq!(
            mixed.filters,
            vec![FileFilter {
                name: "*.png, *.mp4".into(),
                rules: vec![FilterRule::Glob("*.[pP][nN][gG]".into()), FilterRule::Glob("*.[mM][pP]4".into())],
            }]
        );
    }

    #[test]
    fn extensions_use_the_same_literal_suffixes_for_open_and_save() {
        let extensions = [".", "a/b", "bad\0ext", "*", ".png", "PNG", ".tar.gz"];
        let picker = open_spec(false, false, Some(&extensions), None, "", "", "");
        assert_eq!(
            picker.filters,
            vec![FileFilter {
                name: "*.png, *.tar.gz".into(),
                rules: vec![FilterRule::Glob("*.[pP][nN][gG]".into()), FilterRule::Glob("*.[tT][aA][rR].[gG][zZ]".into())],
            }]
        );
        for (name, expected) in [("photo", "photo.png"), ("photo.PNG", "photo.PNG"), ("archive.tar.gz", "archive.tar.gz")] {
            let request = save_spec(name, Some(&extensions), "");
            assert_eq!(request.current_name.as_deref(), Some(expected));
            assert_eq!(request.filters, picker.filters);
        }
        let invalid = save_spec("photo", Some(&["", "../bad"]), "");
        assert_eq!(invalid.current_name.as_deref(), Some("photo"));
        assert!(invalid.filters.is_empty());
    }

    #[test]
    fn filters_preserve_distinct_unicode_suffixes() {
        let extensions = [".é", "É", "e\u{301}", "é", "é.tar", "é.TAR", "É.tar"];
        let expected_globs = ["*.é", "*.É", "*.e\u{301}", "*.é.[tT][aA][rR]", "*.É.[tT][aA][rR]"];
        let open_req = open_spec(false, false, Some(&extensions), None, "", "", "");
        let existing_name = save_spec("archive.É.TAR", Some(&extensions), "");
        let new_name = save_spec("archive", Some(&extensions), "");
        for request in [&open_req, &existing_name, &new_name] {
            let file_filter = request.filters.first().unwrap();
            assert_eq!(file_filter.name.as_bytes(), "*.é, *.É, *.e\u{301}, *.é.tar, *.É.tar".as_bytes());
            let rule_bytes: Vec<&[u8]> = file_filter
                .rules
                .iter()
                .map(|rule| match rule {
                    FilterRule::Glob(pattern) => pattern.as_bytes(),
                    FilterRule::MimeType(_) => &[],
                })
                .collect();
            let expected_bytes: Vec<&[u8]> = expected_globs.iter().map(|pattern| pattern.as_bytes()).collect();
            assert_eq!(rule_bytes, expected_bytes);
        }
        assert_eq!(existing_name.current_name.as_deref(), Some("archive.É.TAR"));
        assert_eq!(new_name.current_name.as_deref(), Some("archive.é"));
    }

    #[test]
    fn initial_folder_requires_an_absolute_local_file_path() {
        for value in [
            "file://server/share",
            "file:///tmp/a%00b",
            "file:///tmp/a?b",
            "file:///tmp/a#b",
            "file://user@localhost/tmp",
        ] {
            assert_eq!(open_spec(false, false, None, None, value, "", "").current_folder, None, "{value}");
            assert_eq!(save_spec("", None, value).current_folder, None, "{value}");
        }
        let local = save_spec("", None, "file://localhost/tmp/a%23b%2500");
        assert_eq!(local.portal_options("t").get("current_folder"), Some(&Value::from(b"/tmp/a#b%00\0".to_vec())));
    }

    #[test]
    fn embedded_nul_does_not_reach_portal_strings() {
        let request = open_spec(false, false, None, None, "", "Pick\0file", "Use\0_it");
        assert_eq!(request.title, "");
        assert_eq!(request.accept_label, None);
        assert_eq!(suggested_name("été\0a/b.TXT", &["txt"]), Some("été_a_b.TXT".into()));
    }

    #[test]
    fn labels_and_suggested_names() {
        let labelled = open_spec(false, false, None, None, "https://example.com/a", "Pick", "Use_it");
        assert_eq!(labelled.title, "Pick");
        assert_eq!(labelled.accept_label.as_deref(), Some("Use__it"));
        assert_eq!(labelled.current_folder, None);
        for (suggested, expected) in [("theme", "theme.tgskin"), ("theme.TGSKIN", "theme.TGSKIN"), ("a/b", "a_b.tgskin")] {
            assert_eq!(suggested_name(suggested, &["tgskin"]), Some(expected.into()));
        }
        assert_eq!(suggested_name("", &["tgskin"]), None);
        assert_eq!(suggested_name(".", &[]), None);
        assert_eq!(suggested_name("..", &[]), None);
        assert_eq!(suggested_name(".profile", &[]), Some(".profile".into()));
    }

    #[test]
    fn zenity_opens_and_saves_without_a_portal() {
        let folder = TestFolder::new();
        fs::create_dir_all(folder.path("kdialog")).unwrap();
        install_script(
            &folder,
            "zenity",
            "printf '%s//\\n%s//\\n%s\\n' '/tmp/мои файлы/a b.png' '/tmp/100% #1.png' '/tmp/two\n/lines.png'",
        );
        let files = open_spec(true, false, Some(&["png", "jpg"]), None, "file:///tmp/%D0%BC%D0%BE%D0%B8%20%D1%84%D0%B0%D0%B9%D0%BB%D1%8B", "", "");
        let (opened, args) = run_fallback_sync(&folder, files);
        assert_eq!(
            opened,
            Outcome::Chosen {
                id: 1,
                paths: vec!["/tmp/мои файлы/a b.png".into(), "/tmp/100% #1.png".into(), "/tmp/two\n/lines.png".into()],
            }
        );
        assert_eq!(
            args,
            [
                "zenity",
                "--file-selection",
                "--filename=/tmp/мои файлы/",
                "--multiple",
                "--separator=//\n",
                "--file-filter=*.png, *.jpg | *.[pP][nN][gG] *.[jJ][pP][gG]",
            ]
        );

        install_script(&folder, "zenity", "echo '/tmp/отчёт 1.pdf'");
        let home = env::var("HOME").unwrap_or_default();
        let (saved, args) = run_fallback_sync(&folder, save_spec("отчёт.pdf", None, ""));
        assert_eq!(saved, Outcome::Chosen { id: 1, paths: vec!["/tmp/отчёт 1.pdf".into()] });
        assert_eq!(args, ["zenity", "--file-selection", &format!("--filename={home}/отчёт.pdf"), "--save", "--confirm-overwrite"]);

        let (_, args) = run_fallback_sync(&folder, open_spec(false, true, None, None, "", "", ""));
        assert_eq!(args, ["zenity", "--file-selection", "--directory"]);
    }

    #[test]
    fn kdialog_comes_first() {
        let folder = TestFolder::new();
        install_script(&folder, "zenity", "exit 1");
        install_script(&folder, "kdialog", "printf '%s\\n' 'file:///tmp/a%0A/-b.png' 'file:///tmp/б.png'");
        let dir = "file:///tmp/x%20y";
        let (opened, args) = run_fallback_sync(&folder, open_spec(true, false, Some(&["png"]), None, dir, "", ""));
        assert_eq!(opened, Outcome::Chosen { id: 1, paths: vec!["/tmp/a\n/-b.png".into(), "/tmp/б.png".into()] });
        assert_eq!(args, ["kdialog", "--getopenurl", "/tmp/x y/", "*.[pP][nN][gG]", "--multiple", "--separate-output"]);

        let (_, args) = run_fallback_sync(&folder, open_spec(false, false, None, None, dir, "", ""));
        assert_eq!(args, ["kdialog", "--getopenfilename", "/tmp/x y/"]);

        install_script(&folder, "kdialog", "printf '%s\\n' '/tmp/x y/-a\nb.txt'");
        let (saved, args) = run_fallback_sync(&folder, save_spec("-a\nb.txt", Some(&["txt"]), dir));
        assert_eq!(args, ["kdialog", "--getsavefilename", "file:///tmp/x%20y/-a%0Ab.txt", "*.[tT][xX][tT]"]);
        assert_eq!(saved, Outcome::Chosen { id: 1, paths: vec!["/tmp/x y/-a\nb.txt".into()] });

        let home = env::var("HOME").unwrap_or_default();
        let (_, args) = run_fallback_sync(&folder, open_spec(false, true, None, None, "", "", ""));
        assert_eq!(args, ["kdialog", "--getexistingdirectory", &home]);
    }

    #[test]
    fn photo_filter_and_multiple_folders() {
        let folder = TestFolder::new();
        install_script(&folder, "zenity", "printf '/tmp/a//\\n/tmp/b\\n'");
        install_script(&folder, "kdialog", "echo /tmp/a.jpg");

        let (_, args) = run_fallback_sync(&folder, open_spec(false, false, None, Some(&["public.image", "public.movie"]), "", "", ""));
        let globs = args.last().unwrap();
        assert!(globs.contains("*.[jJ][pP][gG]"));
        assert!(globs.contains("*.[mM][pP]4"));

        let (folders, args) = run_fallback_sync(&folder, open_spec(true, true, None, None, "", "", ""));
        assert_eq!(args, ["zenity", "--file-selection", "--directory", "--multiple", "--separator=//\n"]);
        assert_eq!(folders, Outcome::Chosen { id: 1, paths: vec!["/tmp/a".into(), "/tmp/b".into()] });
    }

    #[test]
    fn portal_error_does_not_open_another_dialog() {
        let mut manager = Manager::default();
        let expected = start_call(&mut manager, 1, open_spec(false, false, None, None, "", "", ""));
        assert!(manager.on_reply(1, Some(expected.clone()), false).is_empty());
        let actions = manager.on_response(&expected, 3, None).unwrap();
        assert!(matches!(actions.as_slice(), [Action::Finish(Outcome::Failed(1))]));
        assert_idle(&manager);

        let _expected = start_call(&mut manager, 2, open_spec(false, false, None, None, "", "", ""));
        let actions = manager.on_reply(2, None, false);
        assert!(matches!(actions.as_slice(), [Action::Finish(Outcome::Failed(2))]));
        assert_idle(&manager);

        let expected = start_call(&mut manager, 3, open_spec(false, false, None, None, "", "", ""));
        let actions = manager.on_response(&expected, 2, None).unwrap();
        assert!(matches!(actions.as_slice(), [Action::Finish(Outcome::Cancelled(3))]));
        assert!(manager.on_reply(3, None, true).is_empty());
        assert_idle(&manager);
    }

    #[test]
    fn cancelled_failed_and_missing_programs() {
        let folder = TestFolder::new();
        let empty = open_spec(false, false, None, None, "", "", "");
        assert_eq!(run_fallback_sync(&folder, empty.clone()).0, Outcome::Failed(1));
        install_script(&folder, "zenity", "exit 1");
        assert_eq!(run_fallback_sync(&folder, empty.clone()).0, Outcome::Cancelled(1));
        install_script(&folder, "zenity", "exit 255");
        assert_eq!(run_fallback_sync(&folder, empty).0, Outcome::Failed(1));
    }

    #[test]
    fn closing_the_sheet_ends_the_program() {
        let folder = TestFolder::new();
        install_script(&folder, "zenity", "exec tail -f /dev/null");
        let handle = FallbackHandle::default();
        let (tx, rx) = mpsc::channel();
        let dir = PathBuf::from(folder.path("")).parent().unwrap().join(Path::new(&folder.path("")).file_name().unwrap());
        run_fallback(
            1,
            open_spec(false, false, None, None, "", "", ""),
            handle.clone(),
            Some(vec![dir.clone()]),
            move |outcome| {
                let _ = tx.send(outcome);
            },
        );
        handle.cancel();
        assert_eq!(rx.recv_timeout(Duration::from_secs(10)).unwrap(), Outcome::Cancelled(1));

        let mut manager = Manager::default();
        manager.set_fallback_folders(Some(vec![dir]));
        let _expected = start_call(&mut manager, 2, open_spec(false, false, None, None, "", "", ""));
        let actions = manager.on_reply(2, None, true);
        let [Action::RunFallback { handle: fb_handle, spec, folders, .. }] = actions.as_slice() else {
            panic!("expected RunFallback");
        };
        let (tx2, rx2) = mpsc::channel();
        run_fallback(2, spec.clone(), fb_handle.clone(), folders.clone(), move |outcome| {
            let _ = tx2.send(outcome);
        });
        let cancel_actions = manager.cancel(2);
        assert!(matches!(cancel_actions.as_slice(), [Action::CancelFallback(_)]));
        for action in cancel_actions {
            if let Action::CancelFallback(h) = action {
                h.cancel();
            }
        }
        assert_eq!(rx2.recv_timeout(Duration::from_secs(10)).unwrap(), Outcome::Cancelled(2));
        assert!(manager.on_fallback_finished(2, Outcome::Cancelled(2)).is_empty());
        assert_idle(&manager);
    }

    #[test]
    fn single_photo_cancellation_closes_the_portal() {
        let mut manager = Manager::default();
        let spec = Spec::new(false, true, false, false, "x11:2b", "", "", "", "", None, Some(&["public.image", "public.movie"]));
        assert!(!spec.multiple);
        let _expected = start_call(&mut manager, 1, spec);
        assert!(manager.on_reply(1, Some("/photo".into()), false).is_empty());
        let actions = manager.cancel(1);
        assert!(matches!(actions.as_slice(), [Action::CloseRequest(handle)] if handle == "/photo"));
        assert!(manager.on_response("/photo", 0, Some(&results_map(&["file:///late.jpg"]))).is_none());
        assert_idle(&manager);
    }

    #[test]
    fn chosen_files_folder_and_save_requests() {
        let mut manager = Manager::default();
        let expected = start_call(&mut manager, 1, open_spec(true, false, None, None, "", "", ""));
        assert!(manager.on_reply(1, Some(expected.clone()), false).is_empty());
        let results = results_map(&["file:///b", "file:///%D0%B0", "file:///b"]);
        let actions = manager.on_response(&expected, 0, Some(&results)).unwrap();
        assert!(matches!(actions.as_slice(), [Action::Finish(Outcome::Chosen { id: 1, paths })] if paths == &["/b", "/а", "/b"]));
        assert!(manager.on_response(&expected, 1, None).is_none());

        let expected = start_call(&mut manager, 2, open_spec(false, true, None, None, "", "", ""));
        assert!(manager.on_reply(2, Some(expected.clone()), false).is_empty());
        let actions = manager.on_response(&expected, 0, Some(&results_map(&["file:///folder"]))).unwrap();
        assert!(matches!(actions.as_slice(), [Action::Finish(Outcome::Chosen { id: 2, paths })] if paths == &["/folder"]));

        let expected = start_call(&mut manager, 3, save_spec("a.txt", None, ""));
        assert!(manager.on_reply(3, Some(expected.clone()), false).is_empty());
        let actions = manager.on_response(&expected, 0, Some(&results_map(&["file:///a.txt"]))).unwrap();
        assert!(matches!(actions.as_slice(), [Action::Finish(Outcome::Chosen { id: 3, paths })] if paths == &["/a.txt"]));
        assert_idle(&manager);
    }

    #[test]
    fn early_response_unexpected_handle_and_stale_callback() {
        let mut manager = Manager::default();
        let expected = start_call(&mut manager, 1, open_spec(false, false, None, None, "", "", ""));
        let actions = manager.on_response(&expected, 0, Some(&results_map(&["file:///early"]))).unwrap();
        assert!(matches!(actions.as_slice(), [Action::Finish(Outcome::Chosen { id: 1, paths })] if paths == &["/early"]));
        assert!(manager.on_reply(1, Some(expected), false).is_empty());

        let expected = start_call(&mut manager, 2, open_spec(false, false, None, None, "", "", ""));
        assert!(manager.on_reply(2, Some("/other".into()), false).is_empty());
        assert!(manager.on_response(&expected, 0, Some(&results_map(&["file:///stale"]))).is_none());
        let actions = manager.on_response("/other", 0, Some(&results_map(&["file:///a"]))).unwrap();
        assert!(matches!(actions.as_slice(), [Action::Finish(Outcome::Chosen { id: 2, paths })] if paths == &["/a"]));
        assert!(manager.cancel(2).is_empty());
        assert_idle(&manager);
    }

    #[test]
    fn cancel_before_and_after_reply_and_service_loss_and_unsupported_scheme() {
        let mut manager = Manager::default();
        let _ = start_call(&mut manager, 1, open_spec(false, false, None, None, "", "", ""));
        assert!(manager.on_reply(1, Some("/request".into()), false).is_empty());
        let closed = manager.cancel(1);
        assert!(matches!(closed.as_slice(), [Action::CloseRequest(handle)] if handle == "/request"));
        assert!(manager.on_response("/request", 0, Some(&results_map(&["file:///late"]))).is_none());

        let _ = start_call(&mut manager, 2, open_spec(false, false, None, None, "", "", ""));
        assert!(manager.cancel(2).is_empty());
        let late_close = manager.on_reply(2, Some("/late".into()), false);
        assert!(matches!(late_close.as_slice(), [Action::CloseRequest(handle)] if handle == "/late"));

        let _ = start_call(&mut manager, 3, open_spec(false, false, None, None, "", "", ""));
        let refused = manager.on_reply(3, None, false);
        assert!(matches!(refused.as_slice(), [Action::Finish(Outcome::Failed(3))]));

        let _ = start_call(&mut manager, 4, open_spec(false, false, None, None, "", "", ""));
        assert!(manager.on_reply(4, Some("/open".into()), false).is_empty());
        let _ = start_call(&mut manager, 5, open_spec(false, false, None, None, "", "", ""));
        let lost = manager.service_lost();
        assert!(matches!(lost.as_slice(), [Action::Finish(Outcome::Failed(4)), Action::Finish(Outcome::Failed(5))]));

        let expected = start_call(&mut manager, 6, open_spec(false, false, None, None, "", "", ""));
        assert!(manager.on_reply(6, Some(expected.clone()), false).is_empty());
        let bad = manager.on_response(&expected, 0, Some(&results_map(&["https://example.com/a"]))).unwrap();
        assert!(matches!(bad.as_slice(), [Action::Finish(Outcome::Failed(6))]));
        assert_idle(&manager);
    }

    #[test]
    fn sheet_parent_identifier_and_close_cancellation() {
        let mut manager = Manager::default();
        let spec = Spec::new(false, true, false, false, "x11:2b", "", "", "", "", None, None);
        assert_eq!(spec.parent, "x11:2b");
        let _ = start_call(&mut manager, 1, spec);
        assert!(manager.on_reply(1, Some("/sheet".into()), false).is_empty());
        let actions = manager.cancel(1);
        assert!(matches!(actions.as_slice(), [Action::CloseRequest(handle)] if handle == "/sheet"));
        assert_idle(&manager);
    }
}
