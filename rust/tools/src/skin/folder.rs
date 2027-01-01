use super::*;
use std::fs;

const PARTS: [&str; 4] = ["manifest.json", "theme.json", "style.json", "palette.json"];
const SINGLE: &str = "skin.json";
const FOLDER_LIMIT: usize = 16 << 20;
const SOURCE_GROUPS: [(&str, &str, &str); 4] = [
    ("screens", "", ".loom"),
    ("replacements", "replacements", ".loom"),
    ("components", "components", ".loom"),
    ("icons", "icons", ".svg"),
];

fn read(dir: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut entries = BTreeMap::new();
    let mut size = 0;
    let mut add = |name: &str| -> Result<(), String> {
        let path = dir.join(name);
        if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
            return Ok(());
        }
        let large = || format!("Reduce the skin folder to {FOLDER_LIMIT} bytes.");
        if entries.len() >= 4096 {
            return Err(large());
        }
        let bytes = files::bytes(&path, FOLDER_LIMIT - size, true).map_err(|_| large())?;
        size += bytes.len();
        let text = String::from_utf8(bytes).map_err(|_| format!("Save {name} as UTF-8."))?;
        entries.insert(name.to_owned(), text.replace("\r\n", "\n"));
        Ok(())
    };
    for file in [SINGLE].into_iter().chain(PARTS) {
        add(file)?
    }
    for (_, folder, suffix) in SOURCE_GROUPS {
        let path = dir.join(folder);
        if path.is_symlink() {
            continue;
        }
        let Ok(items) = fs::read_dir(path) else {
            continue;
        };
        for entry in items.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.ends_with(suffix)
                && !name.ends_with(".test.loom")
                && !name.ends_with(".mock.loom")
            {
                if folder.is_empty() {
                    add(&name)?
                } else {
                    add(&format!("{folder}/{name}"))?
                }
            }
        }
    }
    Ok(entries)
}

fn stops(bytes: &[u8]) -> String {
    if json::read(bytes, 1 << 20, 64, false).is_some() {
        return String::new();
    }
    let (line, column) = json::error_position(bytes, 1 << 20, 64);
    format!(" It stops being JSON at line {line}, column {column}.")
}

fn parse(text: &str, name: &str) -> Result<Record, String> {
    match json::read(text.as_bytes(), 1 << 20, 64, false) {
        Some(Value::Record(r)) => Ok(r),
        _ => Err(format!("Make {name} a JSON object.{}", stops(text.as_bytes()))),
    }
}

fn palette(style: &mut Record, text: &str) -> Result<(), String> {
    for (group, value) in parse(text, "palette.json")?.iter() {
        let Some(colors) = value
            .as_record()
            .filter(|_| matches!(&**group, "loom" | "native"))
        else {
            return Err("Use the palette.json groups loom, native.".into());
        };
        let mut native = record(style.get("palette"));
        let target = if &**group == "loom" {
            &mut *style
        } else {
            &mut native
        };
        for (name, pair) in colors.iter() {
            let Some(pair) = pair
                .as_record()
                .filter(|p| p.iter().all(|(k, _)| matches!(&**k, "day" | "night")))
            else {
                return Err(format!(
                    "Give palette.json {group}.{name} day and night values."
                ));
            };
            for (side, v) in pair.iter() {
                let mut values = record(target.get(side));
                values.set(name, v.clone());
                target.set(side, Value::Record(values));
            }
        }
        if &**group == "native" {
            style.set("palette", Value::Record(native))
        }
    }
    Ok(())
}

fn assemble(files: BTreeMap<String, String>, catalog: &Value) -> Result<Value, String> {
    let split = !files.contains_key(SINGLE);
    let mut package = if let Some(s) = files.get(SINGLE) {
        if PARTS.iter().any(|p| files.contains_key(*p)) {
            return Err(format!("Keep either {SINGLE} or {}.", PARTS.join(", ")));
        }
        parse(s, SINGLE)?
    } else {
        let mut root = Record::empty();
        let mut manifest = parse(
            files.get("manifest.json").ok_or("Add manifest.json.")?,
            "manifest.json",
        )?;
        if let Some(v) = manifest.get("formatVersion") {
            root.set("formatVersion", v.clone());
            manifest.remove("formatVersion");
        }
        root.set("manifest", Value::Record(manifest));
        if let Some(s) = files.get("theme.json") {
            let mut theme = parse(s, "theme.json")?;
            if let Some(slots) = theme.get("slots") {
                root.set("slots", slots.clone());
                theme.remove("slots")
            }
            if !theme.is_empty() {
                root.set("theme", Value::Record(theme))
            }
        }
        let mut style = files
            .get("style.json")
            .map(|s| parse(s, "style.json"))
            .transpose()?;
        if let Some(s) = files.get("palette.json") {
            palette(style.get_or_insert_with(Record::empty), s)?
        }
        if let Some(style) = style {
            root.set("style", Value::Record(style))
        }
        root
    };
    for (key, dir, suffix) in SOURCE_GROUPS {
        let mut group = record(package.get(key));
        let mut contracts = Record::empty();
        for (path, text) in &files {
            let (parent, file) = path.split_once('/').unwrap_or(("", path));
            if parent != dir {
                continue;
            }
            let Some(stem) = file.strip_suffix(suffix) else {
                continue;
            };
            group.set(stem, Value::string(text));
            if split
                && key == "components"
                && let Some(v) = catalog.field("versions").integer(stem)
            {
                contracts.set(stem, Value::Int(v))
            }
        }
        if !group.is_empty() {
            package.set(key, Value::Record(group))
        }
        if !contracts.is_empty() {
            let mut manifest = record(package.get("manifest"));
            let explicit = record(manifest.get("contracts"));
            manifest.set("contracts", Value::Record(contracts.merging(&explicit)));
            package.set("manifest", Value::Record(manifest));
        }
    }
    Ok(Value::Record(package))
}

pub(super) fn load(path: &Path, catalog: &Value) -> Result<Value, String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let limit = |size: u64| {
        format!("{name} packs to {size} bytes; the app opens skins up to {MAX_INPUT} bytes")
    };
    if [SINGLE]
        .into_iter()
        .chain(PARTS)
        .any(|p| path.join(p).exists())
    {
        let data = assemble(read(path)?, catalog)?;
        let n = encode(&data).len();
        return if n > MAX_INPUT {
            Err(limit(n as u64))
        } else {
            Ok(data)
        };
    }
    if let Ok(meta) = path.metadata()
        && meta.len() > MAX_INPUT as u64
    {
        return Err(limit(meta.len()));
    }
    let bytes = files::bytes(path, MAX_INPUT, true)?;
    json::read(&bytes, 1 << 20, 64, false).ok_or_else(|| format!("Expected a source skin package.{}", stops(&bytes)))
}
