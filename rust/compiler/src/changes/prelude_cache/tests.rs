use super::{super::signing::mac, *};
use std::{
    cell::RefCell,
    sync::atomic::{AtomicU64, Ordering},
};

const OWN_KEY: [u8; KEY_LENGTH] = [7; KEY_LENGTH];
const BUNDLED_KEY: [u8; KEY_LENGTH] = [0; KEY_LENGTH];
const SKIN: &str = "/skins/ocean.loomskin";
const BUNDLED_ABI: &str = "bundled 1 9";

struct Root(PathBuf);

impl Root {
    fn new() -> Self {
        static NUMBER: AtomicU64 = AtomicU64::new(0);
        let name = format!("prelude-cache-{}-{}", std::process::id(), NUMBER.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn own(&self) -> PathBuf {
        self.0.join("own")
    }

    fn pages(&self) -> PathBuf {
        self.0.join("pages")
    }

    fn folder(&self, abi: &str, key: [u8; KEY_LENGTH]) -> Option<Folder> {
        Some(Folder { path: self.own(), abi: abi.into(), key })
    }

    fn bundled(&self, abi: &str) -> Option<Folder> {
        Some(Folder { path: self.pages(), abi: abi.into(), key: BUNDLED_KEY })
    }

    fn cache(&self) -> PreludeCache {
        PreludeCache::new(build(), self.folder("abi-1", OWN_KEY), None, None)
    }

    fn cache_with_pages(&self) -> PreludeCache {
        PreludeCache::new(build(), self.folder("abi-1", OWN_KEY), self.bundled(BUNDLED_ABI), None)
    }

    fn pack(&self) -> PreludeCache {
        let folder = Folder { path: self.pages(), abi: BUNDLED_ABI.into(), key: BUNDLED_KEY };
        PreludeCache::new(build(), Some(folder), None, None)
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn build() -> Build {
    Build { version: 3, trust: 2, refuses_sensitive: false }
}

fn entry(served_key: &str, key: &str, compiled: Compiled) -> Entry {
    Entry { served_key: served_key.into(), key: key.into(), compiled }
}

fn failure(reason: &str) -> Compiled {
    Compiled::Failure(reason.into())
}

fn copy(key: &str, compiled: Compiled) -> StoredCopy {
    let modules = [("/m/a.loom", "h1"), ("/m/b.loom", "h2")];
    let modules = modules.map(|(path, hash)| (path.to_owned(), hash.to_owned())).into();
    StoredCopy { entry: entry("", key, compiled), modules }
}

fn table(entries: Vec<(&str, Entry)>, ineligible: &[&str]) -> Table {
    Table {
        prelude: "prelude".into(),
        components: SKIN.into(),
        entries: entries.into_iter().map(|(id, entry)| (id.to_owned(), entry)).collect(),
        ineligible: set(ineligible),
    }
}

fn screens() -> Vec<(&'static str, Entry)> {
    vec![
        ("settings.main", entry("s1", "k1", Compiled::File)),
        ("settings.rows", entry("s2", "", Compiled::Served)),
        ("chat.list", entry("", "k3", failure("unknown name"))),
    ]
}

fn set(keys: &[&str]) -> BTreeSet<String> {
    keys.iter().map(|key| (*key).to_owned()).collect()
}

fn header(path: &Path) -> Record {
    let bytes = fs::read(path).unwrap();
    let length = u32::from_be_bytes(bytes[..4].try_into().unwrap()) as usize;
    read_object(&bytes[4..4 + length]).unwrap()
}

fn sign(path: &Path, key: &[u8], json: &[u8]) {
    let name = path.file_name().unwrap().to_str().unwrap();
    fs::write(signature_path(path), signing::encode(&mac(key, name, json))).unwrap();
}

fn rewrite(path: &Path, header: &Record, body: &[u8]) {
    let json = printed(&Value::Record(header.clone())).into_bytes();
    let mut bytes = (json.len() as u32).to_be_bytes().to_vec();
    bytes.extend_from_slice(&json);
    bytes.extend_from_slice(body);
    fs::write(path, bytes).unwrap();
    sign(path, &OWN_KEY, &json);
}

fn changed(header: &Record, name: &str, value: Value) -> Record {
    let mut header = header.clone();
    header.set(name, value);
    header
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> =
        fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

#[test]
fn a_launch_index_comes_back_as_the_same_table() {
    let root = Root::new();
    let written = table(screens(), &["auth.code", "auth.phone"]);
    assert!(root.cache().store_index(&written));
    assert_eq!(root.cache().restore("prelude", SKIN, false), Some(written));

    let digest = sha256_hex(b"");
    let json = format!(
        r#"{{"abi":"abi-1","body":"{digest}","bytes":0,"components":"\/skins\/ocean.loomskin","entries":{{"chat.list":["failure","","k3","unknown name"],"settings.main":["file","s1","k1"],"settings.rows":["served","s2",""]}},"ineligible":["auth.code","auth.phone"],"prelude":"prelude","sensitive":false,"trust":2,"v":3}}"#
    );
    let mut bytes = (json.len() as u32).to_be_bytes().to_vec();
    bytes.extend_from_slice(json.as_bytes());
    let path = root.own().join("launch.index");
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let signature = signing::encode(&mac(&OWN_KEY, "launch.index", json.as_bytes()));
    assert_eq!(fs::read(signature_path(&path)).unwrap(), signature);
}

#[test]
fn only_copies_on_disk_are_listed() {
    let root = Root::new();
    let unlisted = vec![
        ("a", entry("", "k", Compiled::Memory)),
        ("b", entry("", "", Compiled::File)),
        ("c", entry("", "", failure("no source"))),
    ];
    let cache = root.cache();
    assert!(!cache.store_index(&table(unlisted.clone(), &["auth.code"])));
    assert!(!root.own().exists());
    assert!(cache.store_index(&table(unlisted.into_iter().chain(screens()).collect(), &[])));
    assert_eq!(cache.restore("prelude", SKIN, false).unwrap().entries, table(screens(), &[]).entries);
}

#[test]
fn an_index_of_another_build_skin_or_trust_is_not_taken() {
    let root = Root::new();
    let written = table(screens(), &[]);
    root.cache().store_index(&written);
    let with = |abi: &str, trust, refuses_sensitive| {
        PreludeCache::new(
            Build { version: 3, trust, refuses_sensitive },
            root.folder(abi, OWN_KEY),
            root.bundled(BUNDLED_ABI),
            None,
        )
    };
    let rebuilt = with("abi-2", 2, false);
    assert_eq!(rebuilt.restore("prelude", SKIN, false), None);
    assert_eq!(rebuilt.restore("prelude", SKIN, true).unwrap(), written);
    assert_eq!(with("abi-1", 1, false).restore("prelude", SKIN, true), None);
    assert_eq!(with("abi-1", 2, true).restore("prelude", SKIN, true), None);
    assert_eq!(root.cache().restore("changed prelude", SKIN, true), None);
    assert_eq!(root.cache().restore("prelude", "/skins/night.loomskin", true), None);
    let other_key = PreludeCache::new(build(), root.folder("abi-1", [9; KEY_LENGTH]), None, None);
    assert_eq!(other_key.restore("prelude", SKIN, true), None);

    let path = root.own().join("launch.index");
    let stored = header(&path);
    for field in ["v", "abi", "trust", "sensitive", "prelude", "components", "entries", "bytes"] {
        let mut broken = stored.clone();
        broken.remove(field);
        rewrite(&path, &broken, &[]);
        assert_eq!(root.cache().restore("prelude", SKIN, true), None, "{field}");
    }
    rewrite(&path, &changed(&stored, "v", Value::Int(2)), &[]);
    assert_eq!(root.cache().restore("prelude", SKIN, true), None);
    rewrite(&path, &stored, b"x");
    assert_eq!(root.cache().restore("prelude", SKIN, true), None);
    rewrite(&path, &stored, &[]);
    assert_eq!(root.cache().restore("prelude", SKIN, false), Some(written));
}

#[test]
fn broken_entries_and_screen_ids_are_left_out() {
    let root = Root::new();
    root.cache().store_index(&table(screens(), &[]));
    let path = root.own().join("launch.index");
    let list = |fields: &[&str]| Value::list(fields.iter().map(|field| Value::string(field)).collect());
    let entries = object(vec![
        ("kept.file", list(&["file", "", "k"])),
        ("kept.served", list(&["served", "s", ""])),
        ("kept.failure", list(&["failure", "", "k", "reason"])),
        ("../escape", list(&["file", "", "k"])),
        ("keyless.file", list(&["file", "", ""])),
        ("keyless.failure", list(&["failure", "", "", "reason"])),
        ("long.file", list(&["file", "", "k", "x"])),
        ("short.failure", list(&["failure", "", "k"])),
        ("other", list(&["memory", "", "k"])),
        ("short", list(&["file", ""])),
        ("empty", list(&[])),
    ]);
    let stored = changed(&header(&path), "entries", Value::Record(entries));
    rewrite(&path, &changed(&stored, "ineligible", list(&["auth.code", "../auth"])), &[]);
    let expected = vec![
        ("kept.file", entry("", "k", Compiled::File)),
        ("kept.served", entry("s", "", Compiled::Served)),
        ("kept.failure", entry("", "k", failure("reason"))),
    ];
    assert_eq!(root.cache().restore("prelude", SKIN, false), Some(table(expected, &["auth.code"])));
}

#[test]
fn an_unchanged_index_is_not_written_again() {
    let root = Root::new();
    let written = table(screens(), &[]);
    let path = root.own().join("launch.index");
    let cache = root.cache();
    cache.store_index(&written);
    let restored = root.cache();
    restored.restore("prelude", SKIN, false).unwrap();
    let reopened = PreludeCache::new(build(), root.folder("abi-1", OWN_KEY), None, Some(&cache));
    fs::remove_file(&path).unwrap();
    for cache in [&cache, &restored, &reopened] {
        assert!(cache.store_index(&written));
        assert!(!path.exists());
    }
    assert!(cache.store_index(&table(screens(), &["auth.code"])));
    assert!(path.exists());
}

#[test]
fn a_copy_is_read_back_with_the_modules_it_was_compiled_with() {
    let root = Root::new();
    let cache = root.cache();
    let body = b"compiled";
    assert!(cache.store("a", &copy("k", Compiled::Memory), body));
    assert_eq!(cache.load("a", "k"), Some(copy("k", Compiled::File)));
    assert_eq!(cache.document("a", "k").unwrap(), body);
    assert_eq!(cache.load("b", "k"), None);
    assert_eq!(cache.load("a", "l"), None);

    let path = root.own().join("k.loomc");
    let digest = sha256_hex(body);
    let json = format!(
        r#"{{"body":"{digest}","bytes":8,"id":"a","key":"k","modules":{{"\/m\/a.loom":"h1","\/m\/b.loom":"h2"}},"v":3}}"#
    );
    let mut bytes = (json.len() as u32).to_be_bytes().to_vec();
    bytes.extend_from_slice(json.as_bytes());
    bytes.extend_from_slice(body);
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn failures_and_served_screens_are_headers_without_a_document() {
    let root = Root::new();
    let cache = root.cache();
    let path = root.own().join("k.loomc");
    for compiled in [failure("unknown name"), Compiled::Served] {
        assert!(cache.store("a", &copy("k", compiled.clone()), b""));
        assert_eq!(cache.load("a", "k"), Some(copy("k", compiled)));
        rewrite(&path, &header(&path), b"x");
        assert_eq!(cache.load("a", "k"), None);
        rewrite(&path, &header(&path), b"");
        assert!(cache.load("a", "k").is_some());
        assert_eq!(cache.document("a", "k"), None);
        assert!(names(&root.own()).is_empty());
    }
    assert!(!cache.store("a", &copy("k", Compiled::File), b""));
}

#[test]
fn a_copy_that_does_not_match_is_refused_and_removed_when_it_is_opened() {
    let root = Root::new();
    let cache = root.cache();
    let path = root.own().join("k.loomc");
    let store = || assert!(cache.store("a", &copy("k", Compiled::Memory), b"compiled"));
    store();
    let (whole, stored) = (fs::read(&path).unwrap(), header(&path));
    let flipped = |at: usize| {
        let mut bytes = whole.clone();
        bytes[at] ^= 1;
        bytes
    };
    let broken = [
        (flipped(whole.len() - 1), true),
        (flipped(3), false),
        (flipped(20), false),
        ([&whole[..], b"\0"].concat(), false),
        (whole[..whole.len() - 1].to_vec(), false),
        (whole[..3].to_vec(), false),
        (Vec::new(), false),
    ];
    for (bytes, is_loaded) in broken {
        store();
        fs::write(&path, &bytes).unwrap();
        assert_eq!(cache.load("a", "k").is_some(), is_loaded);
        assert!(path.exists());
        assert_eq!(cache.document("a", "k"), None);
        assert!(names(&root.own()).is_empty());
    }
    let signed = [
        changed(&stored, "v", Value::Int(2)),
        changed(&stored, "id", Value::string("b")),
        changed(&stored, "key", Value::string("l")),
        changed(&stored, "bytes", Value::Int(7)),
        changed(&stored, "bytes", Value::Int(-1)),
        changed(&stored, "bytes", Value::Int(i64::MAX)),
        changed(&stored, "bytes", Value::Double(8.5)),
        changed(&stored, "bytes", Value::Bool(true)),
    ];
    for header in signed {
        rewrite(&path, &header, b"compiled");
        assert_eq!(cache.load("a", "k"), None, "{header:?}");
        assert_eq!(cache.document("a", "k"), None, "{header:?}");
        assert!(!path.exists());
    }
    rewrite(&path, &changed(&stored, "modules", Value::string("none")), b"compiled");
    assert_eq!(cache.load("a", "k"), None);
    for body in [b"Compiled".as_slice(), b"compile"] {
        rewrite(&path, &stored, body);
        assert_eq!(cache.document("a", "k"), None);
    }
}

#[test]
fn only_the_right_signature_of_the_same_name_is_taken() {
    let root = Root::new();
    let cache = root.cache();
    let path = root.own().join("k.loomc");
    cache.store("a", &copy("k", Compiled::Memory), b"compiled");
    let json = printed(&Value::Record(header(&path))).into_bytes();
    for key in [&[9; 32][..], &[0; 32], &[]] {
        sign(&path, key, &json);
        assert_eq!(cache.load("a", "k"), None);
    }
    fs::write(signature_path(&path), signing::encode(&mac(&OWN_KEY, "l.loomc", &json))).unwrap();
    assert_eq!(cache.load("a", "k"), None);
    fs::write(signature_path(&path), "not a signature").unwrap();
    assert_eq!(cache.load("a", "k"), None);
    fs::remove_file(signature_path(&path)).unwrap();
    assert_eq!(cache.load("a", "k"), None);
    sign(&path, &OWN_KEY, &json);
    assert!(cache.load("a", "k").is_some());
}

#[cfg(unix)]
#[test]
fn a_link_a_folder_or_an_unreadable_file_is_not_a_copy() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let root = Root::new();
    let cache = root.cache();
    let path = root.own().join("k.loomc");
    let target = root.0.join("target");
    cache.store("a", &copy("k", Compiled::Memory), b"compiled");
    fs::rename(&path, &target).unwrap();
    symlink(&target, &path).unwrap();
    assert_eq!(cache.load("a", "k"), None);
    assert_eq!(cache.document("a", "k"), None);
    assert!(fs::symlink_metadata(&path).is_err());
    assert!(target.exists());

    fs::create_dir(&path).unwrap();
    fs::write(path.join("inside"), "x").unwrap();
    assert_eq!(cache.load("a", "k"), None);
    assert_eq!(cache.document("a", "k"), None);
    assert!(!path.exists());

    cache.store("a", &copy("k", Compiled::Memory), b"compiled");
    fs::set_permissions(&path, fs::Permissions::from_mode(0)).unwrap();
    if fs::File::open(&path).is_err() {
        assert_eq!(cache.load("a", "k"), None);
        assert_eq!(cache.document("a", "k"), None);
        assert!(!path.exists());
    }
}

#[test]
fn a_key_is_never_a_path() {
    let root = Root::new();
    let cache = root.cache();
    fs::write(root.0.join("outside.loomc"), "x").unwrap();
    for key in ["../outside", "", "a/b", "a.b", "a\\b"] {
        assert!(!cache.store("a", &copy(key, Compiled::Memory), b"compiled"));
        assert_eq!(cache.document("a", key), None);
        cache.discard(key);
    }
    assert!(root.0.join("outside.loomc").exists());
    assert!(!root.own().exists());
}

#[test]
fn files_over_the_limits_are_not_written() {
    let root = Root::new();
    let cache = root.cache();
    let reason = "x".repeat(MAX_HEADER_BYTES);
    assert!(!cache.store("a", &copy("k", failure(&reason)), b""));
    assert!(!cache.store("a", &copy("k", Compiled::Memory), &vec![0; MAX_FILE_BYTES]));
    assert!(!root.own().exists());
    assert_eq!(payload(b"{}", &vec![0; MAX_FILE_BYTES - 6]).unwrap().len(), MAX_FILE_BYTES);
    assert_eq!(payload(b"{}", &vec![0; MAX_FILE_BYTES - 5]), None);
}

#[test]
fn an_exact_fit_includes_the_length_prefix() {
    assert_eq!(payload_size(2, MAX_FILE_BYTES - 6), Some(MAX_FILE_BYTES));
    assert_eq!(payload_size(2, MAX_FILE_BYTES - 5), None);
    assert_eq!(payload_size(2, usize::MAX), None);
    assert_eq!(payload_size(0, 0), None);
    assert_eq!(payload_size(usize::MAX, 0), None);
    assert_eq!(payload_size(MAX_HEADER_BYTES, 0), Some(4 + MAX_HEADER_BYTES));
    assert_eq!(payload_size(MAX_HEADER_BYTES + 1, 0), None);
}

#[test]
fn a_header_is_a_bounded_big_endian_length_inside_the_file() {
    let prefix = [0, 1, 2, 3];
    assert_eq!(header_size(prefix, 66055), Some(66051));
    assert_eq!(header_size(prefix, 66054), None);
    assert_eq!(header_size([0; 4], 1024), None);
    assert_eq!(header_size([0, 4, 0, 0], 1 << 20), Some(MAX_HEADER_BYTES));
    assert_eq!(header_size([0, 4, 0, 1], 1 << 20), None);
    assert_eq!(header_size([255; 4], usize::MAX), None);
}

#[test]
fn only_a_cache_file_or_its_sidecar_identifies_a_copy() {
    assert_eq!(copy_key("0af.loomc"), Some("0af"));
    assert_eq!(copy_key(".loomc"), Some(""));
    assert_eq!(copy_key("0af.loomc.sig"), Some("0af"));
    assert_eq!(copy_key("a.b.loomc.loomc.sig"), Some("a.b.loomc"));
    for name in [
        "launch.index",
        "launch.index.sig",
        "0af.sig",
        "0af.loomc.tmp",
        "loomc",
        ".DS_Store",
        "x.loomc.sig.sig",
        "a.loomc\0",
    ] {
        assert_eq!(copy_key(name), None, "{name}");
    }
}

#[test]
fn the_last_three_skins_are_remembered() {
    let mut recent = Vec::new();
    for (skin, key) in [("a", "1"), ("b", "2"), ("a", "3"), ("c", "4"), ("d", "5")] {
        remember(skin, &set(&[key]), &mut recent);
    }
    let expected = [("d", "5"), ("c", "4"), ("a", "3")].map(|(skin, key)| (skin.to_owned(), set(&[key])));
    assert_eq!(recent, expected);
}

#[test]
fn older_copies_fill_the_budget_and_active_ones_always_stay() {
    let sizes: BTreeMap<_, _> = [("old", 60), ("older", 50), ("small", 40), ("empty", 0), ("active", 1000)].into();
    let asked = RefCell::new(Vec::new());
    let older =
        [set(&["old", "active"]), set(&["older"]), set(&["old"]), set(&["empty"]), set(&["gone"]), set(&["small"])];
    let kept = kept_keys(set(&["active"]), older.into_iter(), 100, |key| {
        asked.borrow_mut().push(key.to_owned());
        sizes.get(key).copied()
    });
    assert_eq!(kept, set(&["active", "old", "small"]));
    assert_eq!(asked.into_inner(), ["old", "older", "empty", "gone", "small"]);
    let kept = |size| kept_keys(set(&["a"]), [set(&["b"])].into_iter(), OLDER_BYTES, |_| Some(size));
    assert_eq!(kept(32 << 20), set(&["a", "b"]));
    assert_eq!(kept((32 << 20) + 1), set(&["a"]));
}

#[test]
fn cleaning_removes_only_the_copies_nobody_refers_to() {
    let root = Root::new();
    let cache = root.cache();
    let using = |prelude: &str, key: &str| Table {
        prelude: prelude.into(),
        ..table(vec![("a", entry("", key, Compiled::File))], &[])
    };
    for key in ["1", "2", "3", "4", "5", "stashed", "gone"] {
        cache.store("a", &copy(key, Compiled::Memory), b"compiled");
    }
    cache.store_index(&using("one", "1"));
    fs::write(root.own().join("other.txt"), "x").unwrap();
    fs::create_dir_all(root.own().join("folder.loomc/inside")).unwrap();
    cache.clean(&using("one", "1"), vec![set(&["2", "3", "4", "5", "stashed", "folder"])], true);
    let left = names(&root.own());
    assert!(!left.iter().any(|name| name.starts_with("gone") || name.starts_with("folder")), "{left:?}");
    assert_eq!(left.len(), 6 * 2 + 3);
    for (skin, key) in [("two", "2"), ("three", "3")] {
        cache.clean(&using(skin, key), vec![set(&["3", "4", "5"])], true);
    }
    assert!(root.own().join("1.loomc").exists());
    assert!(!root.own().join("stashed.loomc").exists());
    let reopened = PreludeCache::new(build(), root.folder("abi-1", OWN_KEY), None, Some(&cache));
    reopened.clean(&using("four", "4"), vec![], true);
    reopened.clean(&using("components", "5"), vec![], false);
    let left = names(&root.own());
    let expected = ["2.loomc", "2.loomc.sig", "3.loomc", "3.loomc.sig", "4.loomc", "4.loomc.sig"];
    assert_eq!(left, [&expected[..], &["launch.index", "launch.index.sig", "other.txt"]].concat());
}

#[test]
fn the_folder_of_the_app_is_read_with_its_own_key_and_never_changed() {
    let root = Root::new();
    let packed = table(vec![("settings.main", entry("", "k", Compiled::File))], &[]);
    root.pack().store("settings.main", &copy("k", Compiled::Memory), b"compiled");
    assert!(root.pack().store_index(&packed));
    assert_eq!(
        names(&root.pages()),
        ["k.loomc", "k.loomc.sig", "ocean.loomskin.launch.index", "ocean.loomskin.launch.index.sig"]
    );
    let index = root.pages().join("ocean.loomskin.launch.index");
    assert!(is_text(header(&index).get("components"), "ocean.loomskin"));

    let moved = "/elsewhere/ocean.loomskin";
    let cache = root.cache_with_pages();
    let restored = cache.restore("prelude", moved, false).unwrap();
    assert_eq!((restored.components.as_str(), &restored.entries), (moved, &packed.entries));
    assert_eq!(cache.restore("prelude", "/skins/night.loomskin", false), None);
    assert_eq!(cache.document("settings.main", "k").unwrap(), b"compiled");
    assert!(!cache.store("settings.main", &copy("k", Compiled::Memory), b"changed"));
    let other = PreludeCache::new(build(), None, root.bundled("bundled 2 9"), None);
    assert_eq!(other.restore("prelude", SKIN, true), None);
    let alone = PreludeCache::new(build(), None, root.bundled(BUNDLED_ABI), None);
    assert!(alone.restore("prelude", SKIN, false).is_some());
    assert_eq!(alone.document("settings.main", "k").unwrap(), b"compiled");

    let page = root.pages().join("k.loomc");
    let mut bytes = fs::read(&page).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    fs::write(&page, &bytes).unwrap();
    assert!(cache.load("settings.main", "k").is_some());
    assert_eq!(cache.document("settings.main", "k"), None);
    assert_eq!(cache.load("settings.main", "k"), None);
    assert!(cache.store("settings.main", &copy("k", Compiled::Memory), b"repaired"));
    assert_eq!(cache.document("settings.main", "k").unwrap(), b"repaired");
    cache.clean(&table(vec![], &[]), vec![], false);
    assert_eq!(names(&root.own()), Vec::<String>::new());
    assert_eq!(fs::read(&page).unwrap(), bytes);

    let reopened = PreludeCache::new(build(), root.folder("abi-1", OWN_KEY), root.bundled(BUNDLED_ABI), Some(&cache));
    assert!(reopened.load("settings.main", "k").is_some());
}

#[test]
fn an_own_folder_that_is_the_folder_of_the_app_is_never_written() {
    let root = Root::new();
    root.pack().store("a", &copy("k", Compiled::Memory), b"compiled");
    let own = Folder { path: root.own().join("../pages"), abi: "abi-1".into(), key: OWN_KEY };
    fs::create_dir_all(root.own()).unwrap();
    let cache = PreludeCache::new(build(), Some(own), root.bundled(BUNDLED_ABI), None);
    cache.clean(&table(vec![], &[]), vec![], false);
    assert!(!cache.store_index(&table(screens(), &[])));
    assert!(!cache.store("a", &copy("new", Compiled::Memory), b"compiled"));
    assert_eq!(names(&root.pages()), ["k.loomc", "k.loomc.sig"]);
}

#[test]
fn a_broken_own_index_lets_the_one_of_the_app_be_taken() {
    let root = Root::new();
    let packed = table(vec![("settings.main", entry("", "packed", Compiled::File))], &[]);
    let own = table(vec![("settings.main", entry("", "own", Compiled::File))], &[]);
    root.pack().store_index(&packed);
    root.cache().store_index(&own);
    assert_eq!(root.cache_with_pages().restore("prelude", SKIN, false), Some(own.clone()));
    let index = root.own().join("launch.index");
    let bytes = fs::read(&index).unwrap();
    let mut forged = bytes.clone();
    forged[bytes.len() - 2] ^= 1;
    fs::write(&index, forged).unwrap();
    assert_eq!(root.cache_with_pages().restore("prelude", SKIN, false), Some(packed.clone()));
    fs::write(&index, bytes).unwrap();
    let rebuilt = PreludeCache::new(build(), root.folder("abi-2", OWN_KEY), root.bundled(BUNDLED_ABI), None);
    assert_eq!(rebuilt.restore("prelude", SKIN, true), Some(packed));
    let rebuilt = PreludeCache::new(build(), root.folder("abi-2", OWN_KEY), root.bundled("bundled 2 9"), None);
    assert_eq!(rebuilt.restore("prelude", SKIN, true), Some(own));
}
