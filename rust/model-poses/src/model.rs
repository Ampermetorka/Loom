use crate::{Layer, Player, Scratch};
use loom_scene_3d::{AnimationSource, AssetError, ClipLayer, MeshVertex, ModelBuilder, ModelCommand, ModelPlayer, ModelResource, NodeFrame, Play, Rest, RigSpec};
use std::sync::Arc;
use crate::bones::{Bones, BoundPart, Reaches};
use crate::bounds::{Bounds, Ext, high, magnitude};
use crate::character::Character;
use crate::clip::{Clip, MorphTrack};
use crate::markers::ClipEvents;
use crate::morph::{Layout, Morph, Reach};
use crate::{Mode, Sample};
use loom_model_payload::{self as payload, Error, clip_key};
use loom_scene_3d::{ModelAsset, Submesh, Trust};
use loom_terrain_particles::rig::{GroundHit, GroundQuery, LocalPose};
use loom_terrain_particles::rig_math::{Mat4, Vec3, dot, sub, translation};
use loom_terrain_particles::skeleton::Skeleton;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

pub const FARTHEST_POSITION: f32 = 1e9;

type NamedClip<'p, 'a> = (
    &'a str,
    Option<&'p payload::Clip<'a>>,
    Option<&'p payload::MorphClip<'a>>,
);

pub fn named_clips<'p, 'a>(model: &'p payload::Model<'a>) -> Vec<NamedClip<'p, 'a>> {
    let morphs: HashMap<_, _> = model
        .morph_clips()
        .iter()
        .map(|clip| (clip_key(clip.name), clip))
        .collect();
    let with_joints: HashSet<_> = model
        .clips()
        .iter()
        .map(|clip| clip_key(clip.name))
        .collect();
    let named = model.clips().iter().map(|clip| {
        let morph = morphs.get(&clip_key(clip.name)).copied();
        (clip.name, Some(clip), morph)
    });
    let others = model
        .morph_clips()
        .iter()
        .filter(|clip| !with_joints.contains(&clip_key(clip.name)))
        .map(|clip| (clip.name, None, Some(clip)));
    named.chain(others).collect()
}

pub struct Model<'a> {
    asset: ModelAsset<'a>,
    morphs: Vec<Option<Morph>>,
    clips: Vec<Clip>,
    clip_names: HashMap<String, usize>,
    bones: Bones,
    pub(crate) layout: Layout,
    bind_bounds: Bounds,
    bounds: Bounds,
}

impl<'a> Model<'a> {
    pub fn new(model: &payload::Model<'a>, trust: Trust) -> Result<Self, Error> {
        let too_far = |v: f32| v.abs() > FARTHEST_POSITION;
        if model
            .meshes()
            .iter()
            .any(|mesh| mesh.positions.floats().any(too_far))
        {
            return Err(Error::LimitExceeded);
        }
        let joints = model.joints();
        let transforms: Vec<[f32; 26]> = joints
            .iter()
            .map(|joint| joint.transform.rows()[0].map(f32::from_le_bytes))
            .collect();
        let bind = transforms
            .iter()
            .map(|t| LocalPose {
                translation: std::array::from_fn(|i| t[i]),
                rotation: std::array::from_fn(|i| t[3 + i]),
                scale: std::array::from_fn(|i| t[7 + i]),
            })
            .collect();
        let inverse_bind = transforms
            .iter()
            .map(|t| {
                std::array::from_fn(|column| std::array::from_fn(|row| t[10 + column * 4 + row]))
            })
            .collect();
        let reaches = Reach::all(model);
        let asset = ModelAsset::prepare_with_bounds(model, trust, |mesh, i, p| {
            reaches[mesh]
                .as_ref()
                .map_or(Bounds { lo: p, hi: p }, |reach| reach.around(i, p))
        })?;
        let mut parts = Vec::new();
        for (i, submesh) in asset.meshes.iter().enumerate() {
            if submesh.joints.is_empty() {
                parts.push(BoundPart::new(i, None, submesh.bounds));
                continue;
            }
            let ranks = submesh.rank_bounds();
            for joint in 0..joints.len() {
                let rank = asset.skeleton().subtree(joint).start;
                if let Some(&Some(bounds)) = ranks.get(rank) {
                    parts.push(BoundPart::new(i, Some(joint), bounds));
                }
            }
        }
        let bind_bounds = asset.bounds.unwrap_or(Bounds::EMPTY);
        let mut result = Self {
            asset,
            morphs: model.meshes().iter().map(Morph::new).collect(),
            clips: Vec::with_capacity(model.clips().len()),
            clip_names: HashMap::new(),
            bones: Bones::new(bind, inverse_bind, parts).ok_or(Error::Malformed)?,
            layout: Layout::new(model.meshes(), joints.len()),
            bind_bounds,
            bounds: bind_bounds,
        };
        result.add_clips(model);
        if !joints.is_empty() && !result.clips.is_empty() {
            result.bounds = result.animated_bounds(&reaches);
        }
        Ok(result)
    }

    fn add_clips(&mut self, model: &payload::Model<'_>) {
        for (name, joints, morphs) in named_clips(model) {
            let key = clip_key(name).into_owned();
            self.clip_names.insert(key, self.clips.len());
            self.clips.push(Clip::new(joints, morphs));
        }
    }

    pub fn asset(&self) -> &ModelAsset<'a> {
        &self.asset
    }

    pub fn morph(&self, mesh: usize) -> Option<&Morph> {
        self.morphs.get(mesh)?.as_ref()
    }

    pub fn clips(&self) -> &[Clip] {
        &self.clips
    }

    pub fn clip(&self, name: &str) -> Option<usize> {
        self.clip_names.get(&*clip_key(name)).copied()
    }

    pub fn joint(&self, name: &str) -> Option<usize> {
        self.asset.joint(name)
    }

    fn layer(&self, layer: &ClipLayer) -> Option<Layer> {
        Some(Layer {
            clip: self.clip(&layer.clip)?,
            weight: layer.weight,
            joint: layer.joint.as_ref().map(|name| self.joint(name).unwrap_or(usize::MAX)),
            sync: layer.sync,
            looped: layer.looped,
            additive: layer.additive,
        })
    }

    pub fn bind(&self) -> &[LocalPose] {
        self.bones.bind()
    }

    pub fn skeleton(&self) -> &Skeleton {
        self.asset.skeleton()
    }

    pub fn bind_bounds(&self) -> Bounds {
        self.bind_bounds
    }

    pub fn bounds(&self) -> Bounds {
        self.bounds
    }

    pub(crate) fn subtree(&self, joint: usize) -> Range<usize> {
        if joint < self.bind().len() {
            self.skeleton().subtree(joint)
        } else {
            0..0
        }
    }

    pub(crate) fn rank(&self, joint: usize) -> usize {
        self.skeleton().subtree(joint).start
    }

    pub(crate) fn holds(&self, root: Option<usize>, joint: Option<usize>) -> bool {
        root.is_none_or(|root| {
            joint.is_some_and(|joint| self.subtree(root).contains(&self.rank(joint)))
        })
    }

    pub fn weight_starts(&self) -> &[usize] {
        &self.layout.starts
    }

    fn morph_tracks(&self, clip: Option<usize>) -> &[MorphTrack] {
        clip.and_then(|clip| self.clips.get(clip))
            .map_or(&[], |clip| &clip.morphs)
    }

    pub fn clip_weights(&self, clip: Option<usize>, time: f32, weights: &mut [f32]) -> Option<()> {
        let tracks = self.morph_tracks(clip);
        (weights.len() == self.layout.rest.len()).then(|| self.layout.pose(tracks, time, weights))
    }

    pub fn layer_weights(
        &self,
        sample: &Sample,
        snapshot: &[f32],
        weights: &mut [f32],
        scratch: &mut Vec<f32>,
    ) -> Option<()> {
        if weights.len() != self.layout.rest.len() {
            return None;
        }
        if sample.mode == Mode::From {
            let origin = if sample.clip.is_some() {
                scratch.resize(weights.len(), 0.);
                self.clip_weights(sample.clip, sample.time, scratch)?;
                &scratch[..]
            } else if snapshot.len() == weights.len() {
                snapshot
            } else {
                return None;
            };
            Layout::fade(weights, origin, sample.weight);
        } else if sample.weight > 0. {
            self.layout.mix(
                self.morph_tracks(Some(sample.clip?)),
                sample.time,
                sample.weight,
                sample.mode,
                |joint| self.holds(sample.joint, joint),
                weights,
            );
        }
        Some(())
    }

    pub fn split(self) -> (ModelAsset<'a>, Model<'static>) {
        let Self { asset, morphs, clips, clip_names, bones, layout, bind_bounds, bounds } = self;
        let rig = Model {
            asset: asset.outline(),
            morphs,
            clips,
            clip_names,
            bones,
            layout,
            bind_bounds,
            bounds,
        };
        (asset, rig)
    }

    pub fn compose(&self, local: &[LocalPose], global: &mut [Mat4]) {
        self.skeleton().compose(0..self.bind().len(), local, global);
    }

    pub fn skin(&self, global: &[Mat4], skin: &mut [Mat4]) {
        self.bones.skin(global, skin);
    }

    pub fn posed_bounds(&self, skin: &[Mat4], hidden: impl Fn(usize) -> bool) -> Option<Bounds> {
        self.bones.posed_bounds(skin, hidden)
    }

    fn animated_bounds(&self, reaches: &[Option<Reach>]) -> Bounds {
        let count = self.bind().len();
        let mut global = vec![[[0.0; 4]; 4]; count];
        self.compose(self.bind(), &mut global);
        let mut skin = SkinBounds::new(&global);
        for (submesh, reach) in self
            .asset
            .meshes
            .iter()
            .zip(reaches)
            .filter(|(submesh, _)| !submesh.joints.is_empty())
        {
            skin.include(submesh, reach.as_ref());
        }
        self.bones.animated_bounds(
            self.skeleton(),
            self.clips.iter().map(|clip| (clip, clip.duration())),
            self.bind_bounds,
            skin.finish(),
        )
    }
}

struct SkinBounds {
    places: Vec<Vec3>,
    radii: Vec<f32>,
    least: f32,
    most: f32,
    card_reach: f32,
}

impl SkinBounds {
    fn new(global: &[Mat4]) -> Self {
        Self {
            places: global.iter().map(|m| translation(*m)).collect(),
            radii: vec![-1.; global.len()],
            least: 1.,
            most: 1.,
            card_reach: 0.,
        }
    }

    fn include(&mut self, submesh: &Submesh<'_>, reach: Option<&Reach>) {
        let (places, radii) = (&self.places, &mut self.radii);
        let (mut least, mut most, mut card_reach) = (self.least, self.most, self.card_reach);
        for (i, &position) in submesh.positions.iter().enumerate() {
            let [x, y, z, w] = submesh.weights[i];
            let sum = x + y + z + w;
            (least, most) = (least.min(sum), most.max(sum));
            if let Some(&card) = submesh.cards.get(i) {
                let [x, y] = [card, card >> 16].map(|v| f32::from(v as u16 as i16) / 1024.0);
                card_reach = card_reach.max((x * x + y * y).sqrt());
            }
            for (joint, weight) in submesh.joints[i * 4..][..4].iter().zip(submesh.weights[i]) {
                if weight > 0.0 {
                    let joint = usize::from(u16::from_le_bytes(*joint));
                    let far = match reach {
                        None => sub(position, places[joint]),
                        Some(reach) => {
                            let b = reach.around(i, position);
                            let size = |v| sub(v, places[joint]).map(magnitude);
                            high(size(b.lo), size(b.hi))
                        }
                    };
                    radii[joint] = radii[joint].max(dot(far, far));
                }
            }
        }

        (self.least, self.most, self.card_reach) = (least, most, card_reach);
    }

    fn finish(&mut self) -> Reaches<'_> {
        let radii = &mut self.radii;
        for radius in radii.iter_mut().filter(|radius| **radius > 0.0) {
            *radius = radius.sqrt();
        }

        Reaches {
            joints: radii,
            card: self.card_reach,
            least_weight: self.least,
            most_weight: self.most,
        }
    }
}

impl ModelBuilder for Model<'static> {
    fn build(payload: &payload::Model<'_>, trust: Trust) -> Result<Arc<ModelResource>, AssetError> {
        if payload.joints().is_empty() && payload.morph_clips().is_empty() || payload.joints().len() > 256 {
            return Rest::build(payload, trust);
        }
        let (asset, rig) = Model::new(payload, trust).map_err(AssetError::Payload)?.split();
        let mut resource = ModelResource::prepare(asset, trust).map_err(AssetError::Raster)?;
        let unique = Arc::get_mut(&mut resource).ok_or(AssetError::Missing)?;
        unique.clip_bounds = Some(rig.bounds());
        unique.animation = Some(Arc::new(rig));
        Ok(resource)
    }
}

struct Playback {
    model: Arc<Model<'static>>,
    player: Player,
    scratch: Scratch,
    skin: Option<Arc<[Mat4]>>,
    spec: Option<Play>,
    events: ClipEvents,
    character: Option<Character>,
    hidden: Vec<usize>,
}

impl AnimationSource for Model<'static> {
    fn player(self: Arc<Self>) -> Box<dyn ModelPlayer> {
        Box::new(Playback {
            player: Player::new(&self),
            model: self,
            scratch: Scratch::default(),
            skin: None,
            spec: None,
            events: ClipEvents::default(),
            character: None,
            hidden: vec![],
        })
    }
}

impl ModelPlayer for Playback {
    fn configure(&mut self, spec: &Play) {
        let (model, player, events) = (&*self.model, &mut self.player, &mut self.events);
        events.add(model, player, &spec.events);
        let last = self.spec.replace(spec.clone());
        let last = last.as_ref();
        if spec.rate != last.and_then(|last| last.rate) && let Some(rate) = spec.rate {
            player.set_speed(rate);
        }
        let settings = |play: &Play| (play.looped, play.blend, play.speed, play.start);
        let is_same = last.is_some_and(|last| last.clip == spec.clip && settings(last) == settings(spec));
        if !is_same || last.is_some_and(|last| last.stopped) != spec.stopped {
            if spec.stopped {
                player.stop();
            } else if let Some(clip) = model.clip(&spec.clip) {
                let is_current = player.clip() == Some(clip);
                if is_current && player.is_playing() && player.is_looped() == spec.looped && spec.start.is_none() {
                    if let Some(speed) = spec.speed { player.set_speed(speed); }
                } else {
                    let resumes = is_same && is_current && !player.is_finished(model);
                    let start = if resumes { Some(player.time()) } else { spec.start };
                    player.play(model, clip, spec.looped, spec.blend, spec.speed, start);
                    if !resumes { events.start(model, player); }
                }
            }
        }
        if spec.time != last.and_then(|last| last.time) && let Some(time) = spec.time {
            player.set_time(model, time);
        }
        let layers: Vec<_> = spec.layers.iter().filter_map(|layer| model.layer(layer)).collect();
        player.set_layers(model, &layers);
    }

    fn command(&mut self, command: ModelCommand<'_>) -> bool {
        let model = &*self.model;
        match command {
            ModelCommand::Play { clip, looped, blend, speed } => {
                let Some(clip) = model.clip(clip) else { return false };
                self.player.play(model, clip, looped, blend, speed, None);
                self.events.start(model, &self.player);
            }
            ModelCommand::Stop => self.player.stop(),
            ModelCommand::Speed(speed) => self.player.set_speed(speed),
            ModelCommand::Time(time) => self.player.set_time(model, time),
        }
        true
    }

    fn advance(&mut self, dt: f32) -> Option<Bounds> {
        let model = &*self.model;
        let span = self.player.advance(model, dt);
        self.events.pass(model, &self.player, false, span);
        if self.character.is_some() || !self.player.is_dirty() { return None; }
        let skin = self.skin.get_or_insert_with(|| vec![[[0.; 4]; 4]; model.bind().len()].into());
        self.player.evaluate(model, &mut self.scratch, Arc::make_mut(skin));
        model.posed_bounds(skin, |submesh| self.hidden.contains(&submesh))
    }

    fn hold(&mut self, rig: Option<&RigSpec>) {
        let model = &*self.model;
        match (rig, &mut self.character) {
            (Some(rig), Some(character)) => character.change(model, rig),
            (Some(rig), character) => *character = Character::new(model, rig),
            (None, character) => if let Some(character) = character.take() {
                character.release(model, &mut self.player, self.spec.as_ref());
            }
        }
        self.player.mark_dirty();
    }

    fn hide(&mut self, submeshes: &[usize]) {
        self.hidden = submeshes.to_vec();
        self.player.mark_dirty();
    }

    fn settle(&mut self, node: &NodeFrame, ground: &mut dyn FnMut(GroundQuery) -> Option<GroundHit>) -> Option<Bounds> {
        let character = self.character.as_mut()?;
        if node.is_still && !self.player.is_dirty() { return None; }
        let model = &*self.model;
        if character.walk(model, &mut self.player, self.spec.as_ref(), node) { self.events.start(model, &self.player); }
        let rig = character.pose(self.player.pose(model, &mut self.scratch), node, ground);
        let skin = self.skin.get_or_insert_with(|| vec![[[0.; 4]; 4]; model.bind().len()].into());
        model.skin(rig.global_pose(), Arc::make_mut(skin));
        model.posed_bounds(skin, |submesh| self.hidden.contains(&submesh))
    }

    fn moving(&self) -> bool { self.player.is_active(&*self.model) }

    fn settling(&self) -> bool { self.character.as_ref().is_some_and(|character| character.rig().active()) }

    fn landings(&self) -> Vec<(usize, [f32; 3])> {
        self.character.iter().flat_map(|character| character.rig().landings()).collect()
    }

    fn take_events(&mut self) -> Vec<(String, String)> { std::mem::take(&mut self.events.pending) }

    fn skin(&self) -> Option<&Arc<[Mat4]>> { self.skin.as_ref() }

    fn weights(&self, submesh: usize) -> &[f32] { self.player.weights(&self.model, submesh) }

    fn reshape(&self, submesh: usize, base: &[MeshVertex], out: &mut [MeshVertex]) -> bool {
        self.model.morph(submesh).is_some_and(|morph| morph.apply_into(self.weights(submesh), base, out))
    }

    fn joint(&mut self, joint: usize) -> Option<Mat4> {
        let global = match self.character.as_ref().and_then(Character::joints) {
            Some(global) => global,
            None if self.player.is_dirty() => self.player.joints(&self.model, &mut self.scratch),
            None => self.scratch.global(),
        };
        global.get(joint).copied()
    }
}

#[cfg(test)]
mod tests;
