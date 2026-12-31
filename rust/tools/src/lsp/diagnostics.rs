use super::{
    navigation::{self, ByPath},
    server::{Host, Local, Open, range},
    text::Text,
};
use crate::{
    Value,
    check::{Environment, editor_issues, exemptions},
    files, fixture, profile,
};
use loom_compiler::{CompileError, Options, Prelude};
use loom_wire_bytes::xxhash64;
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    rc::Rc,
};

#[derive(Default)]
pub(super) struct Report {
    pub revision: Option<u64>,
    pub issues: Vec<Value>,
    saved: Option<Box<(PathBuf, u64)>>,
}

pub(super) type Found = BTreeMap<String, Report>;

pub(super) fn single(uri: String, issues: Vec<Value>) -> Found {
    let report = Report {
        issues,
        ..Report::default()
    };
    BTreeMap::from([(uri, report)])
}

pub(super) fn remove_saved(reports: &mut BTreeMap<String, Found>, uri: &str) -> bool {
    let mut removed = false;
    for found in reports.values_mut() {
        if found.get(uri).is_some_and(|report| report.saved.is_some()) {
            found.remove(uri);
            removed = true;
        }
    }
    removed
}

pub(super) fn refresh_saved(reports: &mut BTreeMap<String, Found>) {
    let mut current = BTreeMap::new();
    for (uri, report) in reports.values_mut().flatten() {
        let Some((path, saved)) = report.saved.as_deref() else {
            continue;
        };
        let actual = current.entry(uri).or_insert_with(|| {
            if path.canonicalize().ok()? != *path {
                return None;
            }
            Some(xxhash64(&files::bytes(path, 1 << 20, true).ok()?))
        });
        if actual.as_ref() != Some(saved) {
            *report = Report::default();
        }
    }
}

pub(super) fn issue(text: &Text, error: &CompileError, is_error: bool) -> Value {
    let (units, line) = text.diagnostic_line(error.line.saturating_sub(1) as usize);
    let place = loom_compiler::error_range(line, error.column.max(1));
    let range = range(text, units + place.start, units + place.end);
    super::server::diagnostic(range, is_error, &error.message)
}

pub(super) fn local(file: &Path, env: &Environment) -> Result<Option<Local>, CompileError> {
    let path = file.with_extension("libraries.json");
    if !path.exists() {
        return Ok(None);
    }
    let (library, manifest) = profile::manifest(&path).map_err(|e| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        CompileError::new(format!("{name}: {e}"), 1, 1)
    })?;
    if env.libraries.has_library(&library.name) {
        return Ok(None);
    }
    let mut libraries = env.libraries.clone();
    libraries.declare(library);
    Ok(Some(Local {
        libraries,
        manifest,
    }))
}

fn module_path<'a>(host: &'a Host, id: &'a str) -> &'a Path {
    host.module_paths
        .get(id)
        .map_or_else(|| Path::new(id), |path| path.as_path())
}

pub(super) fn resolve(
    file: Option<&Path>,
    docs: &ByPath<'_>,
    env: &Environment,
    host: &Host,
    name: &str,
    from: Option<&str>,
) -> Result<loom_compiler::ModuleSource, String> {
    if let Some(path) = host.module_paths.get(name) {
        return Ok(loom_compiler::ModuleSource {
            id: name.into(),
            text: docs.profile_module(path)?,
        });
    }
    let root = files::module_root(file.unwrap_or(Path::new("")));
    match env.resolve(root, name, from) {
        Ok(mut module) => {
            if let Some((_, open)) = docs.find(Path::new(&module.id)) {
                module.text = open.text.source().into();
            }
            Ok(module)
        }
        Err(error) => {
            let (path, _, open) = from
                .and_then(|id| docs.unsaved_module(root, name, Path::new(id)))
                .ok_or(error)?;
            Ok(loom_compiler::ModuleSource {
                id: path.to_string_lossy().into_owned(),
                text: open.text.source().into(),
            })
        }
    }
}

pub(super) struct Nearby {
    pub uri: String,
    pub open: Rc<Open>,
    pub parsed: Result<Prelude, CompileError>,
}

#[derive(Default)]
pub(super) struct Preludes {
    // Keep only prelude paths here. Looking up each missing candidate in ByPath
    // would resolve every open document on each keystroke.
    pub open: HashMap<String, PathBuf>,
    pub parsed: RefCell<HashMap<PathBuf, Rc<Nearby>>>,
}

impl Preludes {
    fn unsaved(&self, path: &Path) -> bool {
        if self.open.is_empty() {
            return false;
        }
        let opened = |target: &Path| self.open.values().any(|open| open == target);
        // A linked assets folder may have a different name in the editor.
        (opened(path)
            || (path.parent().is_some_and(Path::is_dir) && opened(&navigation::resolved(path))))
            && path
                .symlink_metadata()
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    }
}

pub(super) fn nearby(
    preludes: &Preludes,
    page: Option<&Path>,
    docs: &ByPath<'_>,
    env: &Environment,
    host: &Host,
) -> Option<Rc<Nearby>> {
    if host.prelude_path.is_some() || host.prelude.is_some() {
        return None;
    }
    let page = page?;
    let path = crate::runner::nearby_prelude_with(page, env, |path| {
        path.is_file() || preludes.unsaved(path)
    })?;
    let path = navigation::resolved(&path);
    if path == page {
        return None;
    }
    if let Some(known) = preludes.parsed.borrow().get(&path) {
        return Some(known.clone());
    }
    let (uri, open, read) = match docs.find(&path) {
        Some((uri, doc)) => (uri.clone(), doc.clone(), Ok(())),
        None => {
            let (text, read) = match profile::read_text(&path) {
                Ok(text) => (text, Ok(())),
                Err(e) => (String::new(), Err(CompileError::new(e.to_string(), 1, 1))),
            };
            (navigation::uri(&path), Rc::new(Open::saved(text)), read)
        }
    };
    let parsed = read
        .and_then(|()| Prelude::parse(open.text.source()))
        .map_err(|mut error| {
            error.file = Some(path.to_string_lossy().into_owned());
            error
        });
    let found = Rc::new(Nearby { uri, open, parsed });
    preludes.parsed.borrow_mut().insert(path, found.clone());
    Some(found)
}

pub(super) fn has_modules(file: Option<&Path>, source: &str, env: &Environment) -> bool {
    file.is_some()
        || !env.modules.is_empty()
            && loom_compiler::parse(source).is_ok_and(|parsed| {
                let mut paths = parsed.module_imports.iter().map(|i| &i.path);
                paths.all(|path| path.starts_with("loom:") || env.modules.contains_key(path))
            })
}

pub(super) fn check(
    uri: &str,
    doc: &Open,
    docs: &BTreeMap<String, Rc<Open>>,
    env: &Environment,
    host: &Host,
    prelude_error: Option<&CompileError>,
    preludes: &Preludes,
) -> (Found, bool) {
    let file = navigation::file(uri);
    let docs = &ByPath::new(docs);
    let name = file
        .as_deref()
        .and_then(Path::file_name)
        .and_then(|n| n.to_str())
        .unwrap_or("");
    let source = doc.text.source();
    let mut errors = Vec::new();
    let mut stops = false;
    let (local, manifest_error) = match file.as_deref().map(|f| local(f, env)) {
        Some(Ok(local)) => (local, None),
        Some(Err(error)) => (None, Some((true, error))),
        None => (None, None),
    };
    if name.ends_with(".test.loom") || name.ends_with(".mock.loom") {
        let test = name.ends_with(".test.loom");
        let error = |(row, message): (u32, String)| (true, CompileError::new(message, row, 1));
        match fixture::parse(source, if test { "test" } else { "scenario" }) {
            Err(e) => {
                stops = true;
                errors.push((true, e))
            }
            Ok(blocks) if test && blocks.is_empty() => {
                errors.push((true, CompileError::new("expected at least one test", 1, 1)));
            }
            Ok(blocks) if test => errors.extend(blocks.iter().flat_map(fixture::check).map(error)),
            Ok(blocks) => errors.extend(
                blocks
                    .iter()
                    .flat_map(crate::scenario::check_steps)
                    .map(error),
            ),
        }
    } else if prelude_error.is_some() && host.prelude_path.is_some() {
        if let Err(error) = loom_compiler::parse(source) {
            stops = true;
            errors.push((true, error))
        }
    } else {
        let imported = RefCell::new(HashMap::new());
        let resolve = |name: &str, from: Option<&str>| {
            let module = resolve(file.as_deref(), docs, env, host, name, from)?;
            let exemptions = exemptions::scan(&module.text);
            if !exemptions.is_empty() {
                imported
                    .borrow_mut()
                    .insert(module.id.clone().into(), exemptions);
            }
            Ok(module)
        };
        let nearby = nearby(preludes, file.as_deref(), docs, env, host);
        let nearby = nearby.as_deref().map(|found| found.parsed.as_ref());
        let options = Options {
            trust: env.trust,
            prelude: match nearby {
                Some(nearby) => nearby.ok(),
                None => env.prelude.as_ref(),
            },
            libraries: local.as_ref().map_or(&env.libraries, |l| &l.libraries),
            source_id: file.as_deref().and_then(Path::to_str),
            resolver: if has_modules(file.as_deref(), source, env) {
                Some(&resolve)
            } else {
                None
            },
            lints: true,
            pixels: false,
        };
        let broken = prelude_error.or(nearby.and_then(Result::err));
        let compiled = match broken {
            Some(error) => Err(error.clone()),
            None => files::check(source, &options, host.theme.as_ref(), &mut || {
                crate::check::localization::unknown(source, &host.strings, |text, line| {
                    errors.push((true, CompileError::new(text, line, 1)))
                })
            }),
        };
        match compiled {
            Err(e) if e.message == "no views" && e.file.is_none() && files::is_module(source) => {
                if let Some(warnings) = e.into_module_warnings() {
                    errors.extend(warnings.into_iter().map(|e| (e.strict, e)));
                }
            }
            Err(mut e) => {
                e.file = e
                    .file
                    .filter(|file| file != "prelude" && !file.starts_with("prelude/"));
                stops = e.file.is_none() || e.file.as_deref() == options.source_id;
                errors.push((true, e))
            }
            Ok(c) => errors.extend(editor_issues(
                c,
                file.as_deref().unwrap_or(Path::new("")),
                source,
                &imported.borrow(),
            )),
        }
        if nearby.is_some_and(|nearby| nearby.is_err())
            && let Err(error) = loom_compiler::parse(source)
        {
            stops = true;
            errors.push((true, error))
        }
    }
    doc.local.get_or_init(|| local.map(Rc::new));
    if let Some(e) = manifest_error {
        errors.insert(0, e)
    }
    let mut found = single(uri.into(), vec![]);
    let mut closed: BTreeMap<String, Text> = BTreeMap::new();
    for (severity, e) in errors.into_iter().take(500) {
        let target = e
            .file
            .as_deref()
            .filter(|&f| Some(Path::new(f)) != file.as_deref() && f != name);
        let (uri, text) = if let Some(target) = target {
            let target = module_path(host, target);
            if let Some((u, d)) = docs.find(target) {
                (u.to_owned(), &d.text)
            } else {
                let u = navigation::uri(target);
                let text = closed.entry(u.clone()).or_insert_with(|| {
                    let bytes = files::bytes(target, 1 << 20, true);
                    if target.is_absolute()
                        && let Ok(data) = &bytes
                    {
                        found.entry(u.clone()).or_default().saved =
                            Some(Box::new((target.to_owned(), xxhash64(data))));
                    }
                    let body = bytes
                        .and_then(files::module_text)
                        .unwrap_or_else(|_| source.into());
                    Text::new(body)
                });
                (u, &*text)
            }
        } else {
            (uri.into(), &doc.text)
        };
        found
            .entry(uri)
            .or_default()
            .issues
            .push(issue(text, &e, severity))
    }
    (found, stops)
}
