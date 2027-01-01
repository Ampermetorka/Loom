use loom_compiler::{Record, Value, json, language::Fields};
use loom_tools::live::{
    Appearance, LiveChange, LiveRules, Watch,
    inputs::{self, Inputs, Reload, Screen},
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

#[derive(Default)]
struct Checkout {
    watch: Watch,
    appearance: Appearance,
    inputs: Inputs,
    paths: BTreeMap<String, String>,
    batch: Option<LiveChange>,
    debounce: Duration,
    longest: Duration,
}

pub(super) fn open(request: &Value) -> crate::LoomBridgeAnswer {
    let duration = |key| {
        request
            .field(key)
            .as_finite_double()
            .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
            .unwrap_or_default()
    };
    crate::keep(
        |_| 0,
        || {
            Some(Mutex::new(Checkout {
                debounce: duration("debounce"),
                longest: duration("longest"),
                ..Default::default()
            }))
        },
    )
}

fn index_value(index: &BTreeMap<String, String>) -> Value {
    Value::Record(Record::from_pairs(
        index
            .iter()
            .map(|(name, path)| (name.as_str().into(), Value::string(path))),
    ))
}

fn list(strings: impl IntoIterator<Item = String>) -> Value {
    Value::list(strings.into_iter().map(|s| Value::string(&s)).collect())
}

fn edits(current: &mut Appearance, path: Option<&str>) -> Value {
    if !current.refresh(path) {
        return Value::Null;
    }
    let mut result = Record::empty();
    if let Some(colors) = &current.colors {
        let colors = colors.iter().filter_map(|(name, value)| {
            Some((
                name.as_str().into(),
                Value::Int(Appearance::rgba(value)?.into()),
            ))
        });
        result.set("colors", Value::Record(Record::from_pairs(colors)));
    }
    if let Some(fonts) = &current.fonts {
        let fonts = fonts.iter().map(|(name, font)| {
            let mut entry = Record::empty();
            entry.set("size", Value::Double(font.size));
            entry.set("weight", Value::string(&font.weight));
            (name.as_str().into(), Value::Record(entry))
        });
        result.set("fonts", Value::Record(Record::from_pairs(fonts)));
    }
    Value::Record(result)
}

fn response(request: &Value) -> Option<Value> {
    let path = |key| request.string(key).map(str::to_owned);
    let rules = LiveRules {
        theme_path: path("theme"),
        prelude_path: path("prelude"),
        libraries_path: path("libraries"),
        prelude_families_directory: path("families"),
    };
    let action = request.string("action")?;
    let handle = crate::find::<Mutex<Checkout>>(request.integer("watch")?.try_into().ok()?)?;
    let mut guard = handle.lock().unwrap_or_else(PoisonError::into_inner);
    let checkout = &mut *guard;
    let index = || Some(rules.index_sources(Path::new(request.string("root")?)));
    if action == "appearance" {
        return Some(edits(&mut checkout.appearance, rules.theme_path.as_deref()));
    }
    if action == "index" {
        checkout.paths = index()?;
        if matches!(request.field("poll"), Value::Bool(true)) {
            checkout
                .watch
                .configure(&rules, request.string("localization"));
        }
        return Some(index_value(&checkout.paths));
    }
    let names = |key| {
        request
            .field(key)
            .as_list()?
            .iter()
            .map(|item| item.as_str().map(str::to_owned))
            .collect::<Option<BTreeSet<_>>>()
    };
    let flag = |key| matches!(request.field(key), Value::Bool(true));
    if action == "compilations" {
        return Some(Value::Int(
            checkout.inputs.compilations(request.string("id")?) as i64,
        ));
    }
    if matches!(action, "watch" | "poll") {
        let now = Duration::from_nanos(request.integer("now")?.try_into().ok()?);
        let changes = if action == "poll" {
            let mut ids = names("registered")?;
            ids.extend(
                names("observed")?
                    .iter()
                    .filter_map(|id| id.strip_prefix(".source:").map(str::to_owned)),
            );
            checkout.watch.poll(ids.iter().filter_map(|id| {
                Some((
                    checkout.paths.get(id)?.as_str(),
                    checkout.inputs.imports(id),
                ))
            }))
        } else {
            names("changes")?.into_iter().collect()
        };
        let due = checkout.watch.deliver(
            &rules,
            &changes,
            flag("rescan"),
            now,
            checkout.debounce,
            checkout.longest,
        );
        return Some(Value::Int(
            due.map_or(0, |time| time.as_nanos().min(i64::MAX as u128) as i64),
        ));
    }
    let mut result = Record::empty();
    if action == "effects" {
        let (paths, rescan) = checkout.watch.take();
        let change = LiveChange::new(&paths, rescan, &rules);
        result.set("reloadsPrelude", Value::Bool(change.reloads_prelude));
        result.set("reloadsLibraries", Value::Bool(change.reloads_libraries));
        result.set("reloadsAppearance", Value::Bool(change.reloads_appearance));
        result.set("reloadsMocks", Value::Bool(change.reloads_mocks));
        checkout.batch = Some(change);
    } else if action == "plan" {
        let change = checkout.batch.take()?;
        let old = if change.needs_index(&checkout.paths.values().cloned().collect()) {
            let files = index()?;
            result.set("index", index_value(&files));
            Some(std::mem::replace(&mut checkout.paths, files))
        } else {
            None
        };
        let location = |id: &str| {
            checkout
                .paths
                .get(id)
                .or_else(|| old.as_ref()?.get(id))
                .cloned()
        };
        let sources = change.source_ids(location);
        let dependents = checkout
            .inputs
            .importing()
            .filter(|id| location(id).is_some_and(|path| change.touches_imports(&path)))
            .cloned()
            .collect();
        let (compile, retry) = change.recompiles(
            &names("known")?,
            &sources,
            &dependents,
            flag("librariesChanged"),
        );
        let notifications = checkout.inputs.notifications(
            Path::new(request.string("root")?),
            &checkout.paths,
            &change,
            &sources,
            names("observed")?,
        );
        result.set("notifications", list(notifications));
        result.set("compile", list(compile));
        result.set("retry", list(retry));
    } else {
        return None;
    }
    Some(Value::Record(result))
}

fn declare(request: &Value) -> Result<String, String> {
    let declared = super::runs::environment(request.field("host"))?;
    let prelude = request.string("bundledPrelude").ok_or("missing prelude")?;
    let watch = request.integer("watch").and_then(|id| id.try_into().ok());
    let handle = watch.and_then(crate::find::<Mutex<Checkout>>).ok_or("missing watch")?;
    let mut checkout = handle.lock().unwrap_or_else(PoisonError::into_inner);
    checkout.inputs.declare(declared.libraries, declared.modules, prelude);
    Ok("true".into())
}

pub(super) fn call(request: &Value) -> Result<String, String> {
    match request.string("action") {
        Some("root") => {
            let root = request.string("root").ok_or("missing root")?;
            return Ok(inputs::root_path(Path::new(root)));
        }
        Some("declare") => return declare(request),
        _ => {}
    }
    let mut text = String::new();
    json::write_value(&response(request).ok_or("invalid live request")?, &mut text);
    Ok(text)
}

pub(super) fn input(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut parts = bytes.splitn(2, |&b| b == 0);
    let request = json::read(parts.next()?, 4096 + 32, 2, true)?;
    let payload = parts.next().unwrap_or_default();
    let action = request.string("action")?;
    let path = |key| request.string(key).map(Path::new);
    if action == "source" {
        return inputs::read_source(path("root")?, path("path")?);
    }
    let handle = crate::find::<Mutex<Checkout>>(request.integer("watch")?.try_into().ok()?)?;
    let mut guard = handle.lock().unwrap_or_else(PoisonError::into_inner);
    let checkout = &mut *guard;
    let flag = |key| matches!(request.field(key), Value::Bool(true));
    if action == "prelude" {
        checkout.inputs.prelude = if flag("bundled") {
            None
        } else {
            Some(std::str::from_utf8(payload).ok()?.into())
        };
        return Some(Vec::new());
    }
    if action != "reload" {
        return None;
    }
    let id = request.string("id")?;
    let screen = Screen {
        root: path("root")?,
        id,
        path: checkout.paths.get(id).map(Path::new),
        bundled: path("bundled"),
        retry: flag("retry"),
    };
    let inputs = &mut checkout.inputs;
    let result = std::thread::scope(|scope| {
        let worker = std::thread::Builder::new().stack_size(16 << 20);
        worker.spawn_scoped(scope, || inputs.reload(&screen)).ok()?.join().ok()
    })?;
    Some(match result {
        Reload::Keep => Vec::new(),
        Reload::Revert => vec![1],
        Reload::Publish(document) => [&[2], &*document].concat(),
        Reload::Failed(message) => [&[0], message.as_bytes()].concat(),
    })
}

#[cfg(test)]
mod tests;
