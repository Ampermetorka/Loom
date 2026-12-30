use crate::{Model, Player};
use loom_scene_3d::{NodeFrame, Play, RigSpec, Stride};
use loom_terrain_particles::rig::{
    Binding, ChainBinding, GroundHit, GroundQuery, LocalPose, LocomotionFrame, Playback, PoseFrame,
    Rig, Targets,
};
use loom_terrain_particles::rig_math::Mat4;

const PELVIS: [&str; 5] = ["hips", "pelvis", "Hips", "Pelvis", "mixamorig:Hips"];
const SPINE: [&str; 7] = [
    "spine_1",
    "spine",
    "spine1",
    "Spine",
    "chest",
    "torso",
    "mixamorig:Spine",
];

pub(crate) struct Character {
    spec: RigSpec,
    rig: Rig,
    sources: u32,
    clips: [Option<usize>; 3],
    is_posed: bool,
}

fn bind<T>(model: &Model<'_>, spec: &RigSpec, apply: impl FnOnce(Binding<'_>) -> T) -> (T, u32) {
    let named = |name: &str| model.joint(name);
    let indices = |names: &[String]| {
        names
            .iter()
            .map(|name| named(name).unwrap_or(usize::MAX))
            .collect::<Vec<_>>()
    };
    let first = |names: &[&str]| names.iter().find_map(|name| named(name));
    let feet = spec
        .feet
        .as_ref()
        .map(|feet| indices(&feet.joints))
        .unwrap_or_default();
    let look = spec
        .look
        .as_ref()
        .map(|look| indices(&look.joints))
        .unwrap_or_default();
    let eyes = spec
        .look
        .as_ref()
        .map(|look| indices(&look.eyes))
        .unwrap_or_default();
    let paths: Vec<_> = spec
        .springs
        .iter()
        .map(|bones| indices(&bones.joints))
        .collect();
    let chains: Vec<_> = paths
        .iter()
        .zip(&spec.springs)
        .map(|(joints, bones)| ChainBinding {
            joints,
            spring: bones.spring,
        })
        .collect();
    let lean = |walk: &Stride| {
        walk.lean_joint
            .as_deref()
            .and_then(named)
            .or_else(|| first(&SPINE))
    };
    let targets = Targets {
        pelvis: first(&PELVIS),
        lean_joint: spec.walk.as_ref().and_then(lean),
        locomotion: spec.walk.is_some(),
        feet: &feet,
        look_joints: &look,
        eyes: &eyes,
        chains: &chains,
    };
    model
        .skeleton()
        .resolve(targets, |binding, sources| (apply(binding), sources))
}

fn clips(model: &Model<'_>, spec: &RigSpec) -> [Option<usize>; 3] {
    let walk = spec.walk.as_ref();
    let names = [
        walk.map(|walk| &walk.walk),
        walk.and_then(|walk| walk.run.as_ref()),
        walk.and_then(|walk| walk.idle.as_ref()),
    ];
    names.map(|name| model.clip(name?))
}

impl Character {
    pub fn new(model: &Model<'_>, spec: &RigSpec) -> Option<Self> {
        let (rig, sources) = bind(model, spec, |binding| {
            Rig::new(model.skeleton().parents(), model.bind(), binding)
        });
        Some(Self {
            rig: rig.ok()?,
            sources,
            clips: clips(model, spec),
            spec: spec.clone(),
            is_posed: false,
        })
    }

    pub fn change(&mut self, model: &Model<'_>, spec: &RigSpec) {
        if !spec.has_same_joints(&self.spec) {
            let parents = model.skeleton().parents();
            let (bound, sources) = bind(model, spec, |binding| {
                self.rig.rebind(parents, model.bind(), binding)
            });
            if bound.is_err() {
                return;
            }
            (self.sources, self.clips) = (sources, clips(model, spec));
            self.is_posed = false;
        } else if spec.springs != self.spec.springs {
            let bound = spec
                .springs
                .iter()
                .enumerate()
                .filter(|(i, _)| self.sources & 1 << i != 0);
            let springs: Vec<_> = bound.map(|(_, bones)| bones.spring).collect();
            if self.rig.update_springs(&springs).is_err() {
                return;
            }
        }
        self.spec = spec.clone();
    }

    pub fn walk(
        &mut self,
        model: &Model<'_>,
        player: &mut Player,
        play: Option<&Play>,
        node: &NodeFrame,
    ) -> bool {
        let clip = play.map_or("", |play| &play.clip);
        let [walk_clip, run_clip, idle_clip] = self.clips;
        let duration = |clip: Option<usize>| Some(model.clips()[clip?].duration());
        let walk = self.spec.walk.as_ref();
        let is_own = |walk: &Stride| {
            [Some(&walk.walk), walk.run.as_ref(), walk.idle.as_ref()]
                .into_iter()
                .flatten()
                .any(|name| name == clip)
        };
        let frame = LocomotionFrame {
            position: node.position,
            instance: node.instance,
            dt: node.dt,
            managed: clip.is_empty() || walk.is_some_and(is_own),
            playback_speed: play.and_then(Play::pace),
            walk_duration: duration(walk_clip),
            run_duration: duration(run_clip),
            idle_available: idle_clip.is_some(),
        };
        self.rig
            .step_locomotion_with_frame_interval(walk.map(|walk| walk.gait), frame)
            .is_ok_and(|playback| self.play(model, player, playback))
    }

    pub fn release(mut self, model: &Model<'_>, player: &mut Player, play: Option<&Play>) {
        if let Ok(playback) = self.rig.release_locomotion(play.and_then(Play::pace)) {
            self.play(model, player, playback);
        }
    }

    fn play(&self, model: &Model<'_>, player: &mut Player, playback: Playback) -> bool {
        let [walk, run, idle] = self.clips;
        let blend = self.spec.walk.as_ref().map_or(0., |walk| walk.blend);
        let (clip, run_weight, speed) = match playback {
            Playback::Keep => return false,
            Playback::Release { speed } => (None, None, speed),
            Playback::Idle { use_clip, speed } => (idle.filter(|_| use_clip), None, speed),
            Playback::Move { run_weight, speed } => (walk, Some(run_weight), speed),
        };
        let is_stopped = run_weight.is_some() && !player.is_playing();
        let started = clip.filter(|&clip| player.clip() != Some(clip) || is_stopped);
        if let Some(clip) = started {
            player.play(model, clip, true, blend, None, None);
        }
        player.set_locomotion(
            model,
            run.filter(|_| run_weight.is_some()),
            run_weight.unwrap_or_default(),
        );
        player.set_speed(speed);
        started.is_some()
    }

    pub fn pose(
        &mut self,
        animated: &[LocalPose],
        node: &NodeFrame,
        ground: &mut dyn FnMut(GroundQuery) -> Option<GroundHit>,
    ) -> &Rig {
        let frame = PoseFrame {
            instance: node.instance,
            dt: node.dt,
            time: node.time,
            scene_wind: node.wind,
            look_target: node.look_target,
            foot_ik: self.spec.feet.as_ref().map(|feet| feet.ik),
            look: self.spec.look.as_ref().map(|look| look.aim),
        };
        if self.rig.prepare(animated, frame).is_ok() {
            _ = self.rig.finish_allowing_skipped_foot_ik(Some(ground));
        }
        self.is_posed = true;
        &self.rig
    }

    pub fn rig(&self) -> &Rig {
        &self.rig
    }

    pub fn joints(&self) -> Option<&[Mat4]> {
        self.is_posed.then(|| self.rig.global_pose())
    }
}
