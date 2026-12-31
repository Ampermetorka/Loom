use loom_strings::search_words as words;
use safer_ffi::prelude::*;
use serde::de::{Deserialize, Deserializer, Error, SeqAccess, Visitor};
use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError, atomic::{AtomicBool, Ordering}},
};
use zbus::{
    blocking::{Connection, connection::Builder},
    fdo, interface,
    message::Header,
    zvariant::{Signature, Type, Value},
};

type Call = extern "C" fn(u64, c_slice::Raw<u8>, c_slice::Raw<u8>);
type Meta = HashMap<&'static str, Value<'static>>;

struct Search {
    token: u64,
    call: Call,
}

static CONNECTION: Mutex<Option<(u64, Connection)>> = Mutex::new(None);

static ACTIVE: Mutex<Option<(u64, Index)>> = Mutex::new(None);

struct Activation {
    token: u64,
    call: Call,
    id: Option<String>,
    terms: Vec<u8>,
}

static ACTIVATIONS: Mutex<Vec<Activation>> = Mutex::new(Vec::new());
static ACTIVATION_PENDING: AtomicBool = AtomicBool::new(false);

fn queue_activation(activation: Activation) -> bool {
    let mut queue = ACTIVATIONS.lock().unwrap_or_else(PoisonError::into_inner);
    queue.push(activation);
    !ACTIVATION_PENDING.swap(true, Ordering::Release)
}

fn enqueue(activation: Activation) {
    if queue_activation(activation) {
        super::window::loom_host_signal();
    }
}

pub(super) fn attend() {
    if !ACTIVATION_PENDING.load(Ordering::Acquire) { return }
    let pending = {
        let mut queue = ACTIVATIONS.lock().unwrap_or_else(PoisonError::into_inner);
        ACTIVATION_PENDING.store(false, Ordering::Release);
        std::mem::take(&mut *queue)
    };
    for Activation { token, call, id, terms } in pending {
        let Some(known) = with_index(token, |index| {
            Some(id.as_ref().is_some_and(|id| index.0.contains_key(loom_strings::canonical(id).as_ref())))
        }) else { continue };
        let mut bytes = Vec::new();
        if known && let Some(id) = id {
            bytes.extend_from_slice(id.as_bytes());
            bytes.push(0);
        }
        call(token, c_slice::Ref::from(bytes.as_slice()).into(), c_slice::Ref::from(terms.as_slice()).into());
    }
}

#[derive(Default)]
struct Index(HashMap<String, Entry>);

struct Entry {
    id: String,
    name: String,
    detail: String,
    title_words: Vec<String>,
    detail_words: Vec<String>,
    icon: Option<Value<'static>>,
}

impl Entry {
    fn rank(&self, query: &[String]) -> Option<(usize, usize)> {
        let (mut details, mut positions) = (0, 0);
        for word in query {
            if let Some(position) = self.title_words.iter().position(|s| s.starts_with(word)) {
                positions += position;
            } else if self.detail_words.iter().any(|s| s.starts_with(word)) {
                details += 1;
            } else {
                return None;
            }
        }
        Some((details, positions))
    }

    fn meta(&self) -> Meta {
        let mut meta = HashMap::from([
            ("id", Value::from(self.id.clone())),
            ("name", Value::from(self.name.chars().take(4096).collect::<String>())),
            ("description", Value::from(self.detail.chars().take(4096).collect::<String>())),
        ]);
        if let Some(icon) = &self.icon {
            meta.insert("icon-data", icon.clone());
        }
        meta
    }
}

fn valid_id(id: &str) -> bool {
    id.len() <= 1024 && !id.contains('\0')
}

impl Index {
    fn search(&self, terms: &str) -> Vec<String> {
        let query = terms.split_terminator('\0').flat_map(words).take(33).collect::<Vec<_>>();
        if !(1..=32).contains(&query.len()) {
            return Vec::new();
        }
        const LIMIT: usize = 100;
        type Hit<'a> = ((usize, usize), &'a Entry);
        let order = |(a, left): &Hit<'_>, (b, right): &Hit<'_>| {
            a.cmp(b).then_with(|| loom_strings::order(&left.name, &right.name))
                .then_with(|| loom_strings::order(&left.id, &right.id))
        };
        let mut found = Vec::new();
        for entry in self.0.values() {
            let Some(rank) = entry.rank(&query) else { continue };
            found.push((rank, entry));
            if found.len() == 2 * LIMIT {
                found.select_nth_unstable_by(LIMIT, order);
                found.truncate(LIMIT);
            }
        }
        found.sort_unstable_by(order);
        found.into_iter().take(LIMIT).filter(|(_, r)| valid_id(&r.id)).map(|(_, r)| r.id.clone()).collect()
    }

    fn metas(&self, ids: &str) -> Vec<Meta> {
        ids.split_terminator('\0').take(100)
            .filter_map(|id| self.0.get(loom_strings::canonical(id).as_ref()))
            .filter(|r| valid_id(&r.id)).map(Entry::meta).collect()
    }
}

fn with_index<T: Default>(token: u64, read: impl FnOnce(&Index) -> T) -> T {
    let active = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner);
    active.as_ref().filter(|(id, _)| *id == token).map(|(_, index)| read(index)).unwrap_or_default()
}

struct Words<const COUNT: usize, const BYTES: usize>(Vec<u8>);
type Terms = Words<32, 1024>;
type Ids = Words<100, { 100 * 1024 }>;

impl<const COUNT: usize, const BYTES: usize> Type for Words<COUNT, BYTES> {
    const SIGNATURE: &'static Signature = <[&str]>::SIGNATURE;
}

impl<'de, const COUNT: usize, const BYTES: usize> Deserialize<'de> for Words<COUNT, BYTES> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_seq(Self(Vec::new()))
    }
}

impl<'de, const COUNT: usize, const BYTES: usize> Visitor<'de> for Words<COUNT, BYTES> {
    type Value = Self;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "at most {COUNT} search strings within {BYTES} bytes")
    }

    fn visit_seq<A: SeqAccess<'de>>(mut self, mut seq: A) -> Result<Self, A::Error> {
        let mut count = 0;
        while let Some(value) = seq.next_element::<&str>()? {
            if count == COUNT || value.len() > 1024 || self.0.len() - count + value.len() > BYTES || value.contains('\0') {
                return Err(A::Error::custom("Invalid search arguments"));
            }
            self.0.extend_from_slice(value.as_bytes());
            self.0.push(0);
            count += 1;
        }
        Ok(self)
    }
}

impl Search {
    async fn authorize(&self, connection: &zbus::Connection, header: &Header<'_>) -> fdo::Result<()> {
        let bus = fdo::DBusProxy::new(connection).await?;
        let owner = bus.get_name_owner("org.gnome.Shell".try_into().map_err(zbus::Error::from)?).await;
        if let (Some(sender), Ok(owner)) = (header.sender(), owner) {
            if sender.as_str() == owner.as_str() {
                return Ok(());
            }
        }
        Err(fdo::Error::AccessDenied("Only GNOME Shell can search".into()))
    }
}

#[interface(name = "org.gnome.Shell.SearchProvider2")]
impl Search {
    async fn get_initial_result_set(
        &self,
        terms: Terms,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<Vec<String>> {
        self.authorize(connection, &header).await?;
        Ok(with_index(self.token, |index| index.search(std::str::from_utf8(&terms.0).unwrap())))
    }

    async fn get_subsearch_result_set(
        &self,
        previous_results: Ids,
        terms: Terms,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<Vec<String>> {
        drop(previous_results);
        self.get_initial_result_set(terms, connection, header).await
    }

    async fn get_result_metas(
        &self,
        identifiers: Ids,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<Vec<Meta>> {
        self.authorize(connection, &header).await?;
        Ok(with_index(self.token, |index| index.metas(std::str::from_utf8(&identifiers.0).unwrap())))
    }

    async fn activate_result(
        &self,
        identifier: &str,
        terms: Terms,
        _timestamp: u32,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        if identifier.len() > 1024 || identifier.contains('\0') {
            return Err(fdo::Error::InvalidArgs("Invalid search identifier".into()));
        }
        self.authorize(connection, &header).await?;
        enqueue(Activation { token: self.token, call: self.call, id: Some(identifier.to_owned()), terms: terms.0 });
        Ok(())
    }

    async fn launch_search(
        &self,
        terms: Terms,
        _timestamp: u32,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        self.authorize(connection, &header).await?;
        enqueue(Activation { token: self.token, call: self.call, id: None, terms: terms.0 });
        Ok(())
    }
}

#[ffi_export]
pub fn loom_search_connect(name: char_p::Ref<'_>, path: char_p::Ref<'_>, token: u64, call: extern "C" fn(u64, c_slice::Raw<u8>, c_slice::Raw<u8>)) {
    update(&mut ACTIVE.lock().unwrap_or_else(PoisonError::into_inner), token, Vec::new());
    let connect = || {
        Builder::session()?
            .replace_existing_names(false)
            .allow_name_replacements(false)
            .name(name.to_str())?
            .serve_at(path.to_str(), Search { token, call })?
            .build()
    };
    *CONNECTION.lock().unwrap_or_else(PoisonError::into_inner) = connect().ok().map(|connection| (token, connection));
}

#[ffi_export]
pub fn loom_search_disconnect(token: u64) {
    let mut active = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner);
    if active.as_ref().is_none_or(|(id, _)| *id <= token) {
        *active = Some((token.saturating_add(1), Index::default()));
    }
    drop(active);
    CONNECTION.lock().unwrap_or_else(PoisonError::into_inner).take_if(|(id, _)| *id == token);
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LoomSearchRange {
    offset: usize,
    length: usize,
}

impl LoomSearchRange {
    fn get(self, bytes: &[u8]) -> Option<&[u8]> {
        bytes.get(self.offset..self.offset.checked_add(self.length)?)
    }
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LoomSearchRow {
    id: LoomSearchRange,
    name: LoomSearchRange,
    detail: LoomSearchRange,
    pixels: LoomSearchRange,
    width: i32,
    height: i32,
    remove: bool,
}

impl LoomSearchRow {
    fn decode(self, bytes: &[u8]) -> Option<(String, Option<Entry>)> {
        let text = |field: LoomSearchRange| std::str::from_utf8(field.get(bytes)?).ok();
        let id = text(self.id)?;
        let key = loom_strings::canonical(id).into_owned();
        if self.remove {
            return Some((key, None));
        }
        let name = text(self.name)?;
        let detail = text(self.detail)?;
        let pixels = self.pixels.get(bytes)?;
        let (w, h) = (self.width, self.height);
        let icon = ((1..=64).contains(&w) && (1..=64).contains(&h) && pixels.len() == (w * h * 4) as usize).then(|| {
            let mut rgba = pixels.to_vec();
            for pixel in rgba.chunks_exact_mut(4) {
                let alpha = u32::from(pixel[3]);
                if (1..255).contains(&alpha) {
                    for channel in &mut pixel[..3] {
                        *channel = ((u32::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
                    }
                }
            }
            Value::from((w, h, w * 4, true, 8i32, 4i32, rgba))
        });
        Some((key, Some(Entry {
            id: id.to_owned(), name: name.replace('\0', "\u{fffd}"), detail: detail.replace('\0', "\u{fffd}"),
            title_words: words(name), detail_words: words(detail), icon,
        })))
    }
}

fn update(active: &mut Option<(u64, Index)>, token: u64, changes: Vec<(String, Option<Entry>)>) {
    if active.as_ref().is_none_or(|(id, _)| *id < token) {
        *active = Some((token, Index::default()));
    }
    if let Some((id, index)) = active && *id == token {
        for (key, change) in changes {
            if let Some(record) = change {
                index.0.insert(key, record);
            } else {
                index.0.remove(&key);
            }
        }
    }
}

#[ffi_export]
pub fn loom_search_update(token: u64, rows: c_slice::Ref<'_, LoomSearchRow>, bytes: c_slice::Ref<'_, u8>) {
    if let Some(changes) = rows.iter().map(|row| row.decode(&bytes)).collect::<Option<Vec<_>>>() {
        update(&mut ACTIVE.lock().unwrap_or_else(PoisonError::into_inner), token, changes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    static STATE_TEST: Mutex<()> = Mutex::new(());
    static DELIVERED: Mutex<Vec<(u64, usize, usize)>> = Mutex::new(Vec::new());

    extern "C" fn record_activation(token: u64, ids: c_slice::Raw<u8>, terms: c_slice::Raw<u8>) {
        DELIVERED.lock().unwrap().push((token, ids.len, terms.len));
    }

    fn range(offset: usize, length: usize) -> LoomSearchRange {
        LoomSearchRange { offset, length }
    }

    fn row(offset: usize, length: usize) -> LoomSearchRow {
        LoomSearchRow { id: range(offset, length), ..Default::default() }
    }

    fn put(index: &mut Index, id: &str, name: &str, detail: &str) {
        let bytes = format!("{id}{name}{detail}");
        let input = LoomSearchRow {
            name: range(id.len(), name.len()), detail: range(id.len() + name.len(), detail.len()), ..row(0, id.len())
        };
        let (key, record) = input.decode(bytes.as_bytes()).unwrap();
        index.0.insert(key, record.unwrap());
    }

    #[test]
    fn ids_keep_order_and_apply_count_before_validation() {
        let mut index = Index::default();
        let max = "😀".repeat(256);
        for id in [&max[..], &format!("{max}x"), "", "a\0z", "a", "z"] {
            put(&mut index, id, "Chat", "");
        }
        let ids = format!("{max}\0{max}x\0\0missing\0{}z\0", "a\0".repeat(96));
        let metas = index.metas(&ids);
        let mut expected = vec![Value::from(max), Value::from("")];
        expected.extend(vec![Value::from("a"); 96]);
        assert_eq!(metas.iter().map(|m| m["id"].clone()).collect::<Vec<_>>(), expected);
        assert!(index.metas("").is_empty());
        assert_eq!(index.search("chat").len(), 4);
        for i in 0..105 {
            put(&mut index, &format!("{i:03}"), "Z chat", "");
        }
        assert_eq!(index.search("chat").len(), 98);
    }

    #[test]
    fn common_prefix_keeps_the_first_hundred_before_checking_ids() {
        let mut index = Index::default();
        for i in (0..600).rev() {
            put(&mut index, &format!("detail{i:03}"), "A", "Team");
            put(&mut index, &format!("second{i:03}"), "A Team", "");
        }
        for i in (0..60).rev() {
            put(&mut index, &format!("first{i:03}"), "Team", "");
        }
        put(&mut index, "bad\0id", "Team", "");
        put(&mut index, "last", "Team Z", "");
        let mut expected: Vec<_> = (0..60).map(|i| format!("first{i:03}")).collect();
        expected.push("last".to_owned());
        expected.extend((0..38).map(|i| format!("second{i:03}")));
        assert_eq!(index.search("tea"), expected);
    }

    #[test]
    fn fields_can_overlap_and_arrive_in_any_order() {
        let first = LoomSearchRow {
            name: range(4, 3), detail: range(5, 2), pixels: range(0, 4),
            width: 1, height: 1, ..row(7, 1)
        };
        let bytes = b"\xff\0\x80\xffabc1";
        let mut index = Index::default();
        for r in [first, row(4, 3), first] {
            let (key, record) = r.decode(bytes).unwrap();
            index.0.insert(key, record.unwrap());
        }
        let metas = index.metas("1\0abc\01\0");
        assert_eq!(metas.len(), 3);
        assert_eq!(metas[0], metas[2]);
        assert_eq!(metas[0]["id"], Value::from("1"));
        assert_eq!(metas[0]["name"], Value::from("abc"));
        assert_eq!(metas[0]["description"], Value::from("bc"));
        assert_eq!(metas[0]["icon-data"], Value::from((1, 1, 4, true, 8, 4, vec![255u8, 0, 128, 255])));
        assert_eq!(metas[1]["id"], Value::from("abc"));
        assert!(!metas[1].contains_key("icon-data"));
    }

    #[test]
    fn reply_owns_text_and_pixels_after_return() {
        let text = "😀".repeat(4096);
        let mut index = Index::default();
        {
            let mut bytes = format!("12a\0b{text}x").into_bytes();
            let start = bytes.len();
            bytes.extend([64, 32, 0, 128].repeat(4096));
            bytes.push(1);
            let first = LoomSearchRow {
                name: range(2, 3), detail: range(5, text.len() + 1), pixels: range(start, 16384),
                width: 64, height: 64, ..row(0, 1)
            };
            let second = LoomSearchRow { id: range(1, 1), pixels: range(start, 16385), ..first };
            for r in [second, first] {
                let (key, record) = r.decode(&bytes).unwrap();
                index.0.insert(key, record.unwrap());
            }
        }
        let metas = index.metas("2\01\0");
        assert_eq!(metas[0]["id"], Value::from("2"));
        assert!(!metas[0].contains_key("icon-data"));
        assert_eq!(metas[1]["name"], Value::from("a\u{fffd}b"));
        assert_eq!(metas[1]["description"], Value::from(text));
        assert_eq!(metas[1]["icon-data"], Value::from((64, 64, 256, true, 8, 4, [128u8, 64, 0, 128].repeat(4096))));
        assert_eq!(index.search("x"), ["1", "2"]);
    }

    #[test]
    fn malformed_ranges_or_utf8_never_partially_update_the_index() {
        let _state = STATE_TEST.lock().unwrap();
        *ACTIVE.lock().unwrap() = None;
        let good = row(0, 1);
        let publish = |rows: &[LoomSearchRow], bytes: &[u8]| loom_search_update(7, rows.into(), bytes.into());
        for bad in [
            row(usize::MAX, 2), row(3, 0), row(1, 1),
            LoomSearchRow { name: range(1, 1), ..good },
            LoomSearchRow { detail: range(1, 2), ..good },
            LoomSearchRow { pixels: range(1, usize::MAX), ..good },
        ] {
            publish(&[good], b"x");
            publish(&[good, bad], b"a\xff");
            assert!(with_index(7, |i| i.metas("a")).is_empty());
            assert_eq!(with_index(7, |i| i.metas("x")).len(), 1);
        }
        publish(&[], &[]);
        assert!(with_index(7, |i| i.metas("")).is_empty());
        publish(&[LoomSearchRow { remove: true, ..good }], b"x");
        assert!(with_index(7, |i| i.metas("x")).is_empty());
        loom_search_update(8, [good].as_slice().into(), b"b".as_slice().into());
        publish(&[good], b"x");
        loom_search_disconnect(7);
        assert_eq!(with_index(8, |i| i.metas("b\0x")).len(), 1);
        assert!(with_index(7, |i| i.metas("b")).is_empty());
        loom_search_disconnect(8);
        loom_search_update(8, [good].as_slice().into(), b"b".as_slice().into());
        assert!(with_index(8, |i| i.metas("b")).is_empty());
    }

    #[test]
    fn queued_activation_rechecks_removal_and_generation_on_main_delivery() {
        let _state = STATE_TEST.lock().unwrap();
        *ACTIVE.lock().unwrap() = None;
        DELIVERED.lock().unwrap().clear();
        let mut index = Index::default();
        put(&mut index, "1", "Alice", "");
        *ACTIVE.lock().unwrap() = Some((19, index));
        let request = || Activation {
            token: 19, call: record_activation, id: Some("1".into()), terms: b"alice\0".to_vec(),
        };
        assert!(queue_activation(request()));
        assert!(DELIVERED.lock().unwrap().is_empty());
        ACTIVE.lock().unwrap().as_mut().unwrap().1.0.remove("1");
        attend();
        assert_eq!(*DELIVERED.lock().unwrap(), [(19, 0, 6)]);
        assert!(queue_activation(request()));
        *ACTIVE.lock().unwrap() = Some((20, Index::default()));
        attend();
        assert_eq!(*DELIVERED.lock().unwrap(), [(19, 0, 6)]);
        assert!(!ACTIVATION_PENDING.load(Ordering::Acquire));
        attend();
        assert_eq!(*DELIVERED.lock().unwrap(), [(19, 0, 6)]);
    }

    #[test]
    fn all_words_are_required_and_title_position_precedes_name_and_id() {
        let mut index = Index::default();
        for (id, title) in [("4", "Daily news"), ("3", "Alice"), ("5", "Bob"), ("1", "News of the day"), ("2", "Daily news")] {
            put(&mut index, id, title, "news");
        }
        assert_eq!(index.search("news"), ["1", "2", "4", "3", "5"]);
        assert_eq!(index.search("news\0dai"), ["2", "4"]);
        assert!(index.search("ews").is_empty());
        assert!(index.search("@").is_empty());
        assert!(index.search(&"news ".repeat(33)).is_empty());
        assert_eq!(index.search(&"news ".repeat(32)).len(), 5);
    }

    #[test]
    fn matching_and_identity_follow_the_provider() {
        let mut index = Index::default();
        for (id, text, query) in [
            ("1", "ÉMILE (Zoë)", "emile\0ZOE"), ("2", "Андрей Ёлкин", "АНДРЕИ\0елк"),
            ("3", "team_news-2026", "@team_news\02026"), ("4", "ﾃｽﾄ ＡＢＣ", "abc\0テスト"), ("5", "हिन्दी", "ह"),
        ] {
            put(&mut index, id, text, "");
            assert_eq!(index.search(query), [id]);
        }
        assert_eq!(index.search("e\u{301}mi"), ["1"]);
        put(&mut index, "é", "Anna", "");
        put(&mut index, "e\u{301}", "Berta", "");
        assert!(index.search("anna").is_empty());
        assert_eq!(index.search("ber"), ["e\u{301}"]);
        assert_eq!(index.metas("é")[0]["name"], Value::from("Berta"));
    }

    #[test]
    fn former_provider_queries_limits_and_incremental_updates() {
        let mut index = Index::default();
        for (id, title) in [("1", "Anna Smith → home"), ("2", "Anna Jones → home"), ("3", "Joanna Smith → work")] {
            put(&mut index, id, title, "Popular contact");
        }
        for (query, expected) in [
            ("anna", vec!["2", "1"]), ("smi\0ann", vec!["1"]), ("smith home", vec!["1"]),
            ("anna\0pop", vec!["2", "1"]), ("nna", vec![]), ("anna\0x", vec![]),
        ] {
            assert_eq!(index.search(query), expected);
        }
        index.0.clear();
        assert!(index.search("an").is_empty());
        put(&mut index, "1", "Anna", "");
        put(&mut index, "2", "Anton", "");
        assert_eq!(index.search("an"), ["1", "2"]);
        index.0.remove("2");
        assert_eq!(index.search("an"), ["1"]);
        assert!(index.search("ant").is_empty());
        assert_eq!(index.metas("1\02").len(), 1);
        put(&mut index, "2", "Anton", "");
        assert_eq!(index.search("ant"), ["2"]);
        put(&mut index, "1", "Berta", "");
        assert!(index.search("anna").is_empty());
        assert_eq!(index.search("berta"), ["1"]);
        index.0.clear();
        put(&mut index, "1", "a b", "");
        assert!(index.search("").is_empty());
        assert!(index.search("\0 \0→").is_empty());
        assert_eq!(index.search("a\0→"), ["1"]);
        index.0.clear();
        let titles = [("1", "News of the day"), ("2", "Daily news"), ("3", "Alice"), ("4", "Daily news"), ("5", "Bob")];
        for shift in 0..10 {
            index.0.clear();
            for (id, title) in titles.iter().cycle().skip(shift).take(titles.len()) {
                put(&mut index, id, title, "news");
            }
            assert_eq!(index.search("news"), ["1", "2", "4", "3", "5"]);
        }
        index.0.clear();
        let ids = (1000..1105).map(|i| i.to_string()).collect::<Vec<_>>();
        for id in &ids { put(&mut index, id, &format!("Chat {id}"), ""); }
        assert_eq!(index.search("chat"), ids[..100]);
        assert_eq!(index.search("chat\01104"), ["1104"]);
        assert_eq!(index.metas(&ids.join("\0")).len(), 100);
    }

    #[test]
    fn concurrent_batches_and_reads_keep_the_index_consistent() {
        let _state = STATE_TEST.lock().unwrap();
        *ACTIVE.lock().unwrap() = None;
        let mut bytes = Vec::new();
        let mut rows = Vec::new();
        for i in 0..20 {
            let id = i.to_string();
            let title = format!("Chat {id}");
            let start = bytes.len();
            bytes.extend(id.as_bytes());
            bytes.extend(title.as_bytes());
            rows.push(LoomSearchRow { id: range(start, id.len()), name: range(start + id.len(), title.len()), ..Default::default() });
        }
        let removals = rows.iter().map(|r| LoomSearchRow { remove: true, ..*r }).collect::<Vec<_>>();
        std::thread::scope(|scope| {
            for mode in 0..4 {
                let bytes = &bytes;
                let rows = &rows;
                let removals = &removals;
                scope.spawn(move || {
                    for _ in 0..50 {
                        match mode {
                            0 => loom_search_update(99, rows.as_slice().into(), bytes.as_slice().into()),
                            1 => loom_search_update(99, removals.as_slice().into(), bytes.as_slice().into()),
                            2 => assert!([0, 20].contains(&with_index(99, |i| i.search("chat")).len())),
                            _ => assert!([0, 2].contains(&with_index(99, |i| i.metas("1\02")).len())),
                        }
                    }
                });
            }
        });
        loom_search_update(99, removals.as_slice().into(), bytes.as_slice().into());
        assert!(with_index(99, |i| i.search("chat")).is_empty());
        loom_search_disconnect(99);
    }
}
