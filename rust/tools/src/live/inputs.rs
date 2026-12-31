use super::baseline::Baselines;
use super::paths::{native, path_text};
use super::rules::LiveChange;
use crate::files::{module_file, module_text, openable, text_resource};
use loom_compiler::{
    Document, ModuleSource, Options, Prelude, Trust, Value, compile_with_assets, libraries::Libraries,
    loads_only_modules,
};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const MEBIBYTE: u64 = 1_048_576;

fn canonical(path: &Path) -> PathBuf {
    fs::canonicalize(path).map(native).unwrap_or_else(|_| {
        let mut normal = PathBuf::new();
        for part in path.components() {
            match part {
                std::path::Component::ParentDir => {
                    normal.pop();
                }
                std::path::Component::CurDir => {}
                other => normal.push(other.as_os_str()),
            }
        }
        normal
    })
}

pub fn root_path(path: &Path) -> String {
    path_text(&canonical(path))
}

pub fn read_source(root: &Path, path: &Path) -> Option<Vec<u8>> {
    let file = canonical(path);
    if !file.starts_with(root) || file == root {
        return None;
    }
    let info = fs::metadata(&file).ok()?;
    if !info.is_file() || info.len() > MEBIBYTE {
        return None;
    }
    let data = fs::read(&file).ok()?;
    (data.len() as u64 <= MEBIBYTE).then_some(data)
}

#[derive(Default)]
pub struct Inputs {
    previous: BTreeMap<String, Input>,
    notified: BTreeMap<String, Vec<u8>>,
    compilations: BTreeMap<String, u64>,
    baselines: Baselines,
    libraries: Libraries,
    modules: BTreeMap<String, String>,
    declarations: u64,
    bundled_prelude: String,
    pub prelude: Option<Arc<str>>,
}

struct Input {
    bytes: Vec<u8>,
    prelude: Option<Arc<str>>,
    declarations: u64,
    modules: BTreeMap<PathBuf, Vec<u8>>,
    imports: bool,
    failed: bool,
}

pub struct Screen<'a> {
    pub root: &'a Path,
    pub id: &'a str,
    pub path: Option<&'a Path>,
    pub bundled: Option<&'a Path>,
    pub retry: bool,
}

pub enum Reload {
    Keep,
    Revert,
    Publish(Vec<u8>),
    Failed(String),
}

struct Reader<'a> {
    directory: &'a Path,
    host: &'a BTreeMap<String, String>,
    read: RefCell<BTreeMap<PathBuf, Vec<u8>>>,
}

impl Reader<'_> {
    fn file(&self, name: &str, importer: Option<&str>) -> Result<(PathBuf, Vec<u8>), String> {
        let (path, bytes) = module_file(self.directory, name, importer)?;
        self.read.borrow_mut().insert(path.clone(), bytes.clone());
        Ok((path, bytes))
    }

    fn module(&self, name: &str, importer: Option<&str>) -> Result<ModuleSource, String> {
        if let Some(text) = self.host.get(name) {
            return Ok(ModuleSource { id: name.into(), text: text.clone() });
        }
        let (path, bytes) = self.file(name, importer)?;
        Ok(ModuleSource { id: path_text(&path), text: module_text(bytes)? })
    }

    fn matches_bundle(&self, bundled: &Path) -> bool {
        let (Ok(root), Some(built)) = (self.directory.canonicalize(), bundled.parent()) else {
            return false;
        };
        self.read.borrow().iter().all(|(file, bytes)| {
            file.strip_prefix(&root)
                .is_ok_and(|name| fs::read(built.join(name)).ok().as_ref() == Some(bytes))
        })
    }
}

impl Inputs {
    pub fn imports(&self, id: &str) -> bool {
        self.previous.get(id).is_some_and(|input| input.imports)
    }

    pub fn importing(&self) -> impl Iterator<Item = &String> {
        self.previous
            .iter()
            .filter_map(|(id, input)| input.imports.then_some(id))
    }

    pub fn compilations(&self, id: &str) -> u64 {
        self.compilations.get(id).copied().unwrap_or(0)
    }

    pub fn notifications(
        &mut self,
        root: &Path,
        paths: &BTreeMap<String, String>,
        change: &LiveChange,
        sources: &[String],
        observed: BTreeSet<String>,
    ) -> Vec<String> {
        observed
            .into_iter()
            .filter(|key| {
                let Some(id) = key.strip_prefix(".source:") else {
                    return false;
                };
                if !change.rescan && !sources.iter().any(|source| source == id) {
                    return false;
                }
                match paths
                    .get(id)
                    .and_then(|path| read_source(root, Path::new(path)))
                {
                    Some(bytes) if self.notified.get(id) == Some(&bytes) => return false,
                    Some(bytes) => {
                        self.notified.insert(id.to_owned(), bytes);
                    }
                    None => {
                        self.notified.remove(id);
                    }
                }
                true
            })
            .collect()
    }

    pub fn declare(
        &mut self,
        libraries: Libraries,
        modules: BTreeMap<String, String>,
        prelude: &str,
    ) {
        self.libraries = libraries;
        self.modules = modules;
        self.bundled_prelude = prelude.to_owned();
        self.declarations += 1;
    }

    pub fn reload(&mut self, screen: &Screen<'_>) -> Reload {
        let Some(path) = screen.path.filter(|path| path.exists()) else {
            self.previous.remove(screen.id);
            return Reload::Revert;
        };
        let Some(bytes) = read_source(screen.root, path) else {
            return Reload::Keep;
        };
        if let Some(previous) = self.previous.get(screen.id)
            && previous.bytes == bytes
            && previous.prelude == self.prelude
            && previous.declarations == self.declarations
            && !(previous.failed && screen.retry)
            && previous
                .modules
                .iter()
                .all(|(file, old)| fs::read(file).ok().as_ref() == Some(old))
        {
            return Reload::Keep;
        }
        let source = String::from_utf8_lossy(&bytes).into_owned();
        let source_id = path_text(&canonical(path));
        let imports = source.contains(".loom") && source.contains("import");
        let reader = Reader {
            directory: path.parent().unwrap_or(screen.root),
            host: &self.modules,
            read: RefCell::default(),
        };
        let is_bundled = screen.bundled.is_some_and(|bundled| {
            self.prelude.is_none()
                && fs::read(bundled).ok().as_ref() == Some(&bytes)
                && (!imports
                    || loads_only_modules(&source, &|name, from| reader.module(name, from), Some(&source_id)) == Ok(true)
                        && reader.matches_bundle(bundled))
        });
        let result = if is_bundled {
            Reload::Revert
        } else {
            reader.read.borrow_mut().clear();
            *self.compilations.entry(screen.id.to_owned()).or_default() += 1;
            catch_unwind(AssertUnwindSafe(|| self.compile(path, &source, &source_id, &reader)))
                .unwrap_or_else(|_| Err("the compiler stopped".into()))
                .and_then(|document| {
                    let slots = document.state.iter().map(|slot| &*slot.name);
                    let sensitive = document.meta.get("sensitive").is_some_and(Value::is_truthy);
                    let problem = screen.bundled.and_then(|bundled| {
                        self.baselines.problem(screen.id, bundled, slots, sensitive)
                    });
                    problem.map_or_else(|| document.encoded().map_err(str::to_owned), Err)
                })
                .map_or_else(Reload::Failed, Reload::Publish)
        };
        let input = Input {
            bytes,
            prelude: self.prelude.clone(),
            declarations: self.declarations,
            modules: reader.read.into_inner(),
            imports,
            failed: matches!(result, Reload::Failed(_)),
        };
        self.previous.insert(screen.id.to_owned(), input);
        result
    }

    fn compile(
        &self,
        path: &Path,
        source: &str,
        source_id: &str,
        reader: &Reader<'_>,
    ) -> Result<Document, String> {
        let prelude = self.prelude.as_deref().unwrap_or(&self.bundled_prelude);
        let prelude = Prelude::parse(prelude).map_err(|error| error.to_string())?;
        let options = Options {
            trust: Trust::App,
            prelude: Some(&prelude),
            libraries: &self.libraries,
            resolver: Some(&|name, importer| reader.module(name, importer)),
            source_id: Some(source_id),
            lints: false,
            pixels: false,
        };
        let resource = |name: &str| text_resource(path, name);
        let binary = |name: &str, importer: Option<&str>| Ok(reader.file(name, importer)?.1);
        compile_with_assets(source, &options, &resource, &binary, None, false)
            .and_then(|compiled| openable(compiled, Trust::App))
            .map(|compiled| compiled.document)
            .map_err(|error| format!("{}:{error}", error.file.as_deref().unwrap_or(source_id)))
    }
}
