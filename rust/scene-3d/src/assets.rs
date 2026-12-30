use super::*;
pub use loom_terrain_particles::rig::{GroundHit, GroundQuery};
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
};

#[derive(Debug, PartialEq, Eq)]
pub enum AssetError {
    Payload(loom_model_payload::Error),
    Raster(loom_raster_3d::Error),
    Missing,
}
pub trait ModelBuilder {
    fn build(payload: &loom_model_payload::Model<'_>, trust: Trust) -> Result<Arc<ModelResource>, AssetError>;
}

impl ModelBuilder for Rest {
    fn build(payload: &loom_model_payload::Model<'_>, trust: Trust) -> Result<Arc<ModelResource>, AssetError> {
        let asset = ModelAsset::prepare(payload, trust).map_err(AssetError::Payload)?;
        ModelResource::prepare(asset, trust).map_err(AssetError::Raster)
    }
}

pub struct NodeFrame {
    pub position: V,
    pub instance: Matrix,
    pub is_still: bool,
    pub dt: f32,
    pub time: f32,
    pub wind: V,
    pub look_target: Option<V>,
}

#[derive(Clone, PartialEq)]
pub struct Play {
    pub clip: String,
    pub events: Vec<(String, f32, String)>,
    pub looped: bool,
    pub layers: Vec<ClipLayer>,
    pub blend: f32,
    pub speed: Option<f32>,
    pub start: Option<f32>,
    pub rate: Option<f32>,
    pub time: Option<f32>,
    pub stopped: bool,
}

impl Play {
    pub fn pace(&self) -> Option<f32> { self.speed.or(self.rate) }
}

pub enum ModelCommand<'a> {
    Play { clip: &'a str, looped: bool, blend: f32, speed: Option<f32> },
    Stop,
    Speed(f32),
    Time(f32),
}

pub trait AnimationSource: Send + Sync {
    fn player(self: Arc<Self>) -> Box<dyn ModelPlayer>;
}

#[derive(Clone, PartialEq)]
pub struct ClipLayer {
    pub clip: String,
    pub weight: f32,
    pub joint: Option<String>,
    pub sync: bool,
    pub looped: bool,
    pub additive: bool,
}

pub trait ModelPlayer: Send + Sync {
    fn configure(&mut self, spec: &Play);
    fn command(&mut self, command: ModelCommand<'_>) -> bool;
    fn hold(&mut self, rig: Option<&RigSpec>);
    fn hide(&mut self, submeshes: &[usize]);
    fn advance(&mut self, dt: f32) -> Option<Bounds>;
    fn settle(&mut self, node: &NodeFrame, ground: &mut dyn FnMut(GroundQuery) -> Option<GroundHit>) -> Option<Bounds>;
    fn moving(&self) -> bool;
    fn settling(&self) -> bool;
    fn landings(&self) -> Vec<(usize, V)>;
    fn take_events(&mut self) -> Vec<(String, String)>;
    fn skin(&self) -> Option<&Arc<[Matrix]>>;
    fn weights(&self, submesh: usize) -> &[f32];
    fn reshape(&self, submesh: usize, base: &[MeshVertex], out: &mut [MeshVertex]) -> bool;
    fn joint(&mut self, joint: usize) -> Option<Matrix>;
}

pub struct ModelResource {
    pub animation: Option<Arc<dyn AnimationSource>>,
    pub(crate) weighted: Vec<bool>,
    pub(crate) submeshes: Vec<usize>,
    spans: Vec<Bounds>,
    pub bounds: Option<Bounds>,
    pub clip_bounds: Option<Bounds>,
    pub clips: Vec<String>,
    pub joints: Vec<String>,
    pub(crate) parts: Vec<loom_raster_3d::Instance>,
    pub(crate) names: Vec<String>,
    pub(crate) materials: Vec<Option<String>>,
    pub(crate) is_part: bool,
    pub(crate) outline: Arc<ModelAsset<'static>>,
    cost: usize,
    pub(crate) trust: Trust,
}
impl ModelResource {
    pub fn byte_cost(&self) -> usize { self.cost }

    pub(crate) fn left(&self, hides: impl Fn(&str) -> bool) -> (Vec<usize>, Option<Bounds>) {
        let mut hidden = Vec::new();
        let mut bounds: Option<Bounds> = None;
        for (i, name) in self.names.iter().enumerate() {
            if hides(name) {
                hidden.push(self.submeshes[i]);
            } else {
                bounds = Some(bounds.map_or(self.spans[i], |whole| whole.union(self.spans[i])));
            }
        }
        let bounds = if hidden.is_empty() || self.is_part { self.bounds } else { bounds };
        (hidden, bounds)
    }

    pub(crate) fn part(&self, name: &str) -> Arc<Self> {
        let part = self.outline.part(name).filter(|part| !part.pieces.is_empty());
        let mut result = Self {
            animation: self.animation.clone(),
            weighted: vec![],
            submeshes: vec![],
            spans: vec![],
            bounds: part.as_ref().map(|part| part.bounds),
            clip_bounds: part.as_ref().map(|part| part.bounds),
            clips: self.clips.clone(),
            joints: self.joints.clone(),
            parts: vec![],
            names: vec![],
            materials: vec![],
            is_part: true,
            outline: self.outline.clone(),
            cost: self.cost,
            trust: self.trust,
        };
        for (i, range) in part.into_iter().flat_map(|part| part.pieces) {
            let whole = &self.parts[i];
            let Ok(mesh) = whole.mesh.part(range) else { continue };
            result.spans.push(self.spans[i]);
            result.parts.push(loom_raster_3d::Instance { mesh, ..whole.clone() });
            result.names.push(self.names[i].clone());
            result.materials.push(self.materials[i].clone());
            result.weighted.push(self.weighted[i]);
            result.submeshes.push(self.submeshes[i]);
        }
        Arc::new(result)
    }

    pub fn prepare(
        asset: ModelAsset<'_>,
        trust: Trust,
    ) -> Result<Arc<Self>, loom_raster_3d::Error> {
        let bounds = asset.bounds;
        let clips = asset
            .clip_names
            .iter()
            .map(|&s| s.to_owned())
            .collect::<Vec<_>>();
        let joints = asset
            .joint_names
            .iter()
            .map(|&s| s.to_owned())
            .collect::<Vec<_>>();
        let textures = asset
            .textures
            .iter()
            .map(|(_, _, bytes)| bytes.len())
            .sum::<usize>();
        let names = asset.meshes.iter().filter(|m| !m.indices.is_empty()).map(|m| m.name.to_owned()).collect::<Vec<_>>();
        let key = |i: i32| usize::try_from(i).ok().and_then(|i| asset.materials.get(i)).map(|m| m.glyph_key.clone());
        let drawn = asset.meshes.iter().filter(|m| !m.indices.is_empty());
        let materials = drawn.map(|m| key(m.material)).collect::<Vec<_>>();
        let weighted = asset.meshes.iter().filter(|part| !part.indices.is_empty()).map(|part| !part.joints.is_empty()).collect();
        let spans = asset.meshes.iter().filter(|part| !part.indices.is_empty()).map(|part| part.bounds).collect();
        let submeshes = (0..asset.meshes.len()).filter(|&i| !asset.meshes[i].indices.is_empty()).collect();
        let outline = Arc::new(asset.outline());
        let parts = asset.into_instances(trust)?;
        let vertices = parts
            .iter()
            .map(|p| p.mesh.vertices().len() * 64 + p.mesh.indices().len() * 4)
            .sum::<usize>();
        let metadata = clips
            .iter()
            .chain(&joints)
            .chain(&names)
            .chain(materials.iter().flatten())
            .map(|s| s.len() + std::mem::size_of::<String>())
            .sum::<usize>();
        let cost = vertices
            .saturating_add(textures)
            .saturating_add(metadata)
            .saturating_add(joints.len() * 144);
        Ok(Arc::new(Self {
            animation: None,
            weighted,
            submeshes,
            spans,
            bounds,
            clip_bounds: bounds,
            clips,
            joints,
            parts,
            names,
            materials,
            is_part: false,
            outline,
            cost,
            trust,
        }))
    }
}
struct Entry {
    scope: Option<String>,
    name: String,
    trust: Trust,
    asset: Arc<ModelResource>,
    cost: usize,
}
pub type ModelLibrary = Assets<Rest>;

fn key(name: &str) -> String {
    loom_model_payload::clip_key(name).into_owned()
}

pub struct Assets<T> {
    builder: std::marker::PhantomData<T>,
    registered: HashMap<String, Arc<[u8]>>,
    cache: VecDeque<Entry>,
    bytes: usize,
}
impl<T> Default for Assets<T> {
    fn default() -> Self {
        Self { builder: Default::default(), registered: Default::default(), cache: Default::default(), bytes: 0 }
    }
}

impl<T: ModelBuilder> Assets<T> {
    pub const MAX_ASSETS: usize = 64;
    pub const MAX_BYTES: usize = 128 << 20;
    pub fn register(&mut self, name: &str, data: Option<Arc<[u8]>>) {
        let name = key(name);
        if let Some(data) = data {
            self.registered.insert(name.clone(), data);
        } else {
            self.registered.remove(&name);
        }
        self.cache.retain(|e| {
            if e.name == name {
                self.bytes -= e.cost;
                false
            } else {
                true
            }
        });
    }
    pub fn registered(&self, name: &str) -> bool {
        self.registered.contains_key(&key(name))
    }
    pub fn clear_cache(&mut self) {
        self.cache.clear();
        self.bytes = 0;
    }
    pub fn cached(&self) -> (usize, usize) {
        (self.cache.len(), self.bytes)
    }
    pub fn asset(
        &mut self,
        name: &str,
        scope: Option<&str>,
        data: Option<&[u8]>,
        trust: Trust,
    ) -> Result<Arc<ModelResource>, AssetError> {
        let name = key(name);
        if let Some(e) = self
            .cache
            .iter()
            .find(|e| e.trust == trust && e.scope.as_deref() == scope && e.name == name)
        {
            return Ok(e.asset.clone());
        }
        let raw = data
            .or_else(|| {
                if scope.is_none() {
                    self.registered.get(&name).map(AsRef::as_ref)
                } else {
                    None
                }
            })
            .ok_or(AssetError::Missing)?;
        let payload =
            loom_model_payload::decode(raw, trust.payload_limits()).map_err(AssetError::Payload)?;
        let asset = T::build(&payload, trust)?;
        let cost = asset.cost.max(raw.len());
        if cost <= Self::MAX_BYTES {
            while self.cache.len() >= Self::MAX_ASSETS || self.bytes > Self::MAX_BYTES - cost {
                if let Some(old) = self.cache.pop_front() {
                    self.bytes -= old.cost;
                } else {
                    break;
                }
            }
            self.cache.push_back(Entry {
                name,
                scope: scope.map(str::to_owned),
                trust,
                asset: asset.clone(),
                cost,
            });
            self.bytes += cost;
        }
        Ok(asset)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_is_registered_under_its_name_in_either_spelling_of_an_accent() {
        let bytes = || Some(Arc::from([0u8]));
        let mut library = ModelLibrary::default();
        library.register("café.glb", bytes());
        assert!(library.registered("café.glb"));
        assert!(library.registered("cafe\u{301}.glb"));
        assert!(!library.registered("cafe.glb"));
        assert!(!library.registered("Café.glb"));
        assert!(matches!(library.asset("cafe\u{301}.glb", None, None, Trust::App), Err(AssetError::Payload(_))));
        assert_eq!(library.asset("cafe.glb", None, None, Trust::App).err(), Some(AssetError::Missing));
        library.register("cafe\u{301}.glb", bytes());
        assert_eq!(library.registered.len(), 1);
        library.register("cafe\u{301}.glb", None);
        assert!(!library.registered("café.glb"));
        library.register("\u{1112}\u{1161}\u{11ab}", bytes());
        assert!(library.registered("한"));
    }
}
