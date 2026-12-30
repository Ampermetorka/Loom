use safer_ffi::prelude::*;
use serde::de::{Deserialize, Deserializer, Error, SeqAccess, Visitor};
use std::{
    cell::RefCell,
    collections::HashMap,
    sync::{Mutex, PoisonError},
};
use zbus::{
    blocking::{Connection, connection::Builder},
    fdo, interface,
    message::Header,
    zvariant::{Signature, Type, Value},
};

type Call = extern "C" fn(u64, u32, c_slice::Raw<u8>, c_slice::Raw<u8>);
type Meta = HashMap<&'static str, Value<'static>>;

struct Search {
    token: u64,
    call: Call,
}

static CONNECTION: Mutex<Option<Connection>> = Mutex::new(None);

thread_local! {
    static REPLY: RefCell<Vec<Item>> = const { RefCell::new(Vec::new()) };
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
    async fn send(&self, connection: &zbus::Connection, header: &Header<'_>, kind: u32, ids: &[u8], terms: &[u8]) -> fdo::Result<()> {
        let bus = fdo::DBusProxy::new(connection).await?;
        let owner = bus.get_name_owner("org.gnome.Shell".try_into().map_err(zbus::Error::from)?).await;
        if let (Some(sender), Ok(owner)) = (header.sender(), owner) {
            if sender.as_str() == owner.as_str() {
                (self.call)(self.token, kind, c_slice::Ref::from(ids).into(), c_slice::Ref::from(terms).into());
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
        self.send(connection, &header, 0, &[], &terms.0).await?;
        Ok(result_ids())
    }

    async fn get_subsearch_result_set(
        &self,
        previous_results: Ids,
        terms: Terms,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<Vec<String>> {
        self.send(connection, &header, 1, &previous_results.0, &terms.0).await?;
        Ok(result_ids())
    }

    async fn get_result_metas(
        &self,
        identifiers: Ids,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<Vec<Meta>> {
        self.send(connection, &header, 2, &identifiers.0, &[]).await?;
        Ok(result_metas())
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
        let mut id = identifier.as_bytes().to_vec();
        id.push(0);
        self.send(connection, &header, 3, &id, &terms.0).await
    }

    async fn launch_search(
        &self,
        terms: Terms,
        _timestamp: u32,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        self.send(connection, &header, 4, &[], &terms.0).await
    }
}

#[ffi_export]
pub fn loom_search_connect(name: char_p::Ref<'_>, path: char_p::Ref<'_>, token: u64, call: extern "C" fn(u64, u32, c_slice::Raw<u8>, c_slice::Raw<u8>)) {
    let connect = || {
        Builder::session()?
            .replace_existing_names(false)
            .allow_name_replacements(false)
            .name(name.to_str())?
            .serve_at(path.to_str(), Search { token, call })?
            .build()
    };
    *CONNECTION.lock().unwrap_or_else(PoisonError::into_inner) = connect().ok();
}

#[ffi_export]
pub fn loom_search_disconnect() {
    CONNECTION.lock().unwrap_or_else(PoisonError::into_inner).take();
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
    stride: i32,
    bits: i32,
    channels: i32,
    alpha: bool,
    has_icon: bool,
}

struct Item {
    id: String,
    name: String,
    detail: String,
    icon: Option<Value<'static>>,
}

fn result_ids() -> Vec<String> {
    REPLY.take().into_iter().map(|item| item.id).collect()
}

fn result_metas() -> Vec<Meta> {
    REPLY.take().into_iter().map(|item| {
        let mut meta = HashMap::from([("id", item.id.into()), ("name", item.name.into()), ("description", item.detail.into())]);
        if let Some(icon) = item.icon {
            meta.insert("icon-data", icon);
        }
        meta
    }).collect()
}

fn display_text(bytes: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(bytes).ok()?;
    Some(text.chars().take(4096).take_while(|&c| c != '\0').collect())
}

fn items(rows: &[LoomSearchRow], bytes: &[u8]) -> Option<Vec<Item>> {
    let mut items = Vec::with_capacity(rows.len().min(100));
    for row in rows.iter().take(100) {
        let id = row.id.get(bytes)?;
        if id.len() > 1024 || id.contains(&0) {
            continue;
        }
        let pixels = row.pixels.get(bytes)?;
        let icon = (row.has_icon && pixels.len() <= 64 * 64 * 4)
            .then(|| Value::from((row.width, row.height, row.stride, row.alpha, row.bits, row.channels, pixels.to_vec())));
        items.push(Item {
            id: std::str::from_utf8(id).ok()?.to_owned(),
            name: display_text(row.name.get(bytes)?)?,
            detail: display_text(row.detail.get(bytes)?)?,
            icon,
        });
    }
    Some(items)
}

#[ffi_export]
pub fn loom_search_reply(rows: c_slice::Ref<'_, LoomSearchRow>, bytes: c_slice::Ref<'_, u8>) {
    REPLY.set(items(&rows, &bytes).unwrap_or_default());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(offset: usize, length: usize) -> LoomSearchRange {
        LoomSearchRange { offset, length }
    }

    fn row(offset: usize, length: usize) -> LoomSearchRow {
        LoomSearchRow { id: range(offset, length), ..Default::default() }
    }

    fn reply(rows: &[LoomSearchRow], bytes: &[u8]) {
        loom_search_reply(rows.into(), bytes.into());
    }

    #[test]
    fn ids_keep_order_and_apply_count_before_validation() {
        let max = "😀".repeat(256);
        let bytes = format!("{max}xa\0z");
        let mut rows = [row(1025, 1); 101];
        rows[0] = row(0, 1024);
        rows[1] = row(0, 1025);
        rows[2] = row(bytes.len(), 0);
        rows[3] = row(1025, 2);
        rows[100] = row(1027, 1);
        reply(&rows, bytes.as_bytes());
        let mut expected = vec![max, String::new()];
        expected.extend(vec!["a".to_owned(); 96]);
        assert_eq!(result_ids(), expected);
        assert!(result_ids().is_empty());
    }

    #[test]
    fn fields_can_overlap_and_arrive_in_any_order() {
        let first = LoomSearchRow {
            name: range(3, 3), detail: range(4, 2), pixels: range(0, 3),
            width: 1, height: 1, stride: 3, bits: 8, channels: 3, has_icon: true,
            ..row(6, 1)
        };
        reply(&[first, row(3, 3), first], b"\xff\0\x80abc1");
        let metas = result_metas();
        assert_eq!(metas.len(), 3);
        assert_eq!(metas[0], metas[2]);
        assert_eq!(metas[0]["id"], Value::from("1"));
        assert_eq!(metas[0]["name"], Value::from("abc"));
        assert_eq!(metas[0]["description"], Value::from("bc"));
        assert_eq!(metas[0]["icon-data"], Value::from((1, 1, 3, false, 8, 3, vec![255u8, 0, 128])));
        assert_eq!(metas[1]["id"], Value::from("abc"));
        assert!(!metas[1].contains_key("icon-data"));
    }

    #[test]
    fn reply_owns_text_and_pixels_after_return() {
        let text = "😀".repeat(4096);
        {
            let mut bytes = format!("12a\0b{text}x").into_bytes();
            let start = bytes.len();
            bytes.extend([42; 16385]);
            let first = LoomSearchRow {
                name: range(2, 3), detail: range(5, text.len() + 1), pixels: range(start, 16384),
                width: 64, height: 64, stride: 256, bits: 8, channels: 4, alpha: true, has_icon: true,
                ..row(0, 1)
            };
            let second = LoomSearchRow { id: range(1, 1), pixels: range(start, 16385), ..first };
            reply(&[second, first], &bytes);
        }
        let metas = result_metas();
        assert_eq!(metas[0]["id"], Value::from("2"));
        assert!(!metas[0].contains_key("icon-data"));
        assert_eq!(metas[1]["name"], Value::from("a"));
        assert_eq!(metas[1]["description"], Value::from(text));
        assert_eq!(metas[1]["icon-data"], Value::from((64, 64, 256, true, 8, 4, vec![42u8; 16384])));
    }

    #[test]
    fn malformed_ranges_or_utf8_leave_no_previous_or_partial_reply() {
        let good = row(0, 1);
        for bad in [
            row(usize::MAX, 2), row(3, 0), row(1, 1),
            LoomSearchRow { name: range(1, 1), ..good },
            LoomSearchRow { detail: range(1, 2), ..good },
            LoomSearchRow { pixels: range(1, usize::MAX), has_icon: true, ..good },
        ] {
            reply(&[good], b"x");
            reply(&[good, bad], b"a\xff");
            assert!(result_metas().is_empty());
        }
        reply(&[good], b"x");
        reply(&[], &[]);
        assert!(result_ids().is_empty());
    }
}
