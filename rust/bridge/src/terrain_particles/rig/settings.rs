use super::{LoomRigSpring, LoomRigVector, MAX_CHAINS};
use crate::{FAILED_ANSWER, LoomBridgeAnswer};
use loom_render::scene_pictures::RigSpec;
use loom_runtime::model::Value;

#[repr(C)]
#[derive(Default)]
pub struct Options {
    point: LoomRigVector,
    foot_weight: f32,
    step: f32,
    tilt: f32,
    dust: u32,
    look_weight: f32,
    limits: [f32; 2],
    smoothing: f32,
    speeds: [f32; 2],
    lean: f32,
    turn: f32,
    blend: f32,
    foot: bool,
    align: bool,
    events: bool,
    has_dust: bool,
    look: bool,
    has_point: bool,
    locomotion: bool,
    face: bool,
    chains: usize,
    springs: [LoomRigSpring; MAX_CHAINS],
}

#[repr(C)]
pub struct Controls {
    names: LoomBridgeAnswer,
    options: Options,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            names: FAILED_ANSWER,
            options: Options::default(),
        }
    }
}

#[derive(Default)]
struct Names(Vec<u8>);

impl Names {
    fn text(&mut self, name: &str) {
        self.0.extend_from_slice(&(name.len() as u32).to_le_bytes());
        self.0.extend_from_slice(name.as_bytes());
    }

    fn list(&mut self, names: &[String]) {
        self.0
            .extend_from_slice(&(names.len() as u32).to_le_bytes());
        for name in names {
            self.text(name);
        }
    }

    fn optional(&mut self, name: &Option<String>) {
        if let Some(name) = name {
            self.0.push(5);
            self.text(name);
        } else {
            self.0.push(0);
        }
    }
}

pub fn read(bytes: &[u8]) -> Option<Controls> {
    let spec = loom_runtime::session::packet::value(bytes, |values, value| {
        let Value::List(fields) = value else {
            return None;
        };
        RigSpec::read(values, values.list(fields).ok()?.try_into().ok()?)
    })??;
    let mut options = Options::default();
    let mut names = Names::default();
    if let Some(feet) = spec.feet {
        names.list(&feet.joints);
        options.foot = true;
        options.foot_weight = feet.ik.weight;
        options.step = feet.ik.max_step;
        options.tilt = feet.ik.tilt;
        options.align = feet.ik.align;
        options.events = feet.events;
        options.has_dust = feet.dust.is_some();
        options.dust = feet.dust.unwrap_or_default();
    }
    if let Some(look) = spec.look {
        names.optional(&look.node);
        names.list(&look.joints);
        names.list(&look.eyes);
        options.look = true;
        options.has_point = look.point.is_some();
        options.point = look.point.unwrap_or_default().into();
        options.look_weight = look.aim.weight;
        options.limits = look.aim.limits;
        options.smoothing = look.aim.smoothing;
    }
    options.chains = spec.springs.len();
    for (out, bones) in options.springs.iter_mut().zip(spec.springs) {
        names.list(&bones.joints);
        *out = LoomRigSpring {
            stiffness: bones.spring.stiffness,
            damping: bones.spring.damping,
            gravity: bones.spring.gravity.into(),
            wind: bones.spring.wind.into(),
            scene_wind: bones.spring.scene_wind.into(),
        };
    }
    if let Some(walk) = spec.walk {
        names.text(&walk.walk);
        names.optional(&walk.run);
        names.optional(&walk.idle);
        names.optional(&walk.lean_joint);
        options.locomotion = true;
        options.speeds = [walk.gait.walk_speed, walk.gait.run_speed];
        options.lean = walk.gait.lean;
        options.face = walk.gait.face;
        options.turn = walk.gait.turn;
        options.blend = walk.blend;
    }
    Some(Controls {
        names: crate::bytes(|| Some(names.0)),
        options,
    })
}
