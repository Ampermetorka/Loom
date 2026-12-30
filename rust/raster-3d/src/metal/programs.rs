use super::{commands::Sampler, pipelines::Pipeline, resources::Resource};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError, Weak};

#[derive(Debug)]
pub struct Program {
    pub(super) id: u64,
    pub(super) pipeline: Pipeline,
    head: String,
    source: String,
    text: OnceLock<String>,
}

static KNOWN: LazyLock<Mutex<HashMap<String, Weak<Program>>>> = LazyLock::new(Mutex::default);

impl Program {
    pub fn material(name: &str, source: String) -> Option<Arc<Self>> {
        Self::known(Pipeline::Material, ["loom3dMaterialVertex", name], source)
    }

    pub fn sprites(place: &str, paint: &str, source: String) -> Option<Arc<Self>> {
        Self::known(Pipeline::Sprites, [place, paint], source)
    }

    fn known(pipeline: Pipeline, names: [&str; 2], source: String) -> Option<Arc<Self>> {
        let is_name = |name: &str| {
            let mut letters = name.bytes();
            letters.next().is_some_and(|first| first.is_ascii_alphabetic() || first == b'_')
                && letters.all(|letter| letter.is_ascii_alphanumeric() || letter == b'_')
        };
        if !names.into_iter().all(is_name) {
            return None;
        }
        let head = format!("{} {} {}", pipeline as u8, names[0], names[1]);
        let key = format!("{head}\n{source}");
        let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(program) = known.get(&key).and_then(Weak::upgrade) {
            return Some(program);
        }
        known.retain(|_, program| program.strong_count() > 0);
        let program = Arc::new(Self { id: super::next_resource(), pipeline, head, source, text: OnceLock::new() });
        known.insert(key, Arc::downgrade(&program));
        Some(program)
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn text(&self, whole: impl FnOnce(&str) -> String) -> &str {
        self.text.get_or_init(|| format!("{}\n{}", self.head, whole(&self.source)))
    }
}

#[derive(Clone, Debug)]
pub struct Paint {
    pub program: Arc<Program>,
    pub numbers: [f32; 44],
    pub inputs: [Option<Bound>; 2],
}

#[derive(Clone, Debug)]
pub struct Bound {
    pub image: Resource,
    pub sampler: Sampler,
}

#[derive(Clone, Debug)]
pub struct Sprites {
    pub program: Arc<Program>,
    pub numbers: [f32; 40],
    pub count: usize,
    pub is_front: bool,
}
