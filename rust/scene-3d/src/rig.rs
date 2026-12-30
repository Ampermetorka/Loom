use crate::V;
use loom_runtime::{model::Value, values::Values};
use loom_terrain_particles::rig::{
    FootIk, Locomotion, LookAt, MAX_CHAIN_JOINTS, MAX_CHAINS, MAX_EYES, MAX_FEET, MAX_LOOK_JOINTS,
    Spring,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Feet {
    pub joints: Vec<String>,
    pub ik: FootIk,
    pub events: bool,
    pub dust: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub point: Option<V>,
    pub node: Option<String>,
    pub joints: Vec<String>,
    pub eyes: Vec<String>,
    pub aim: LookAt,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bones {
    pub joints: Vec<String>,
    pub spring: Spring,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stride {
    pub walk: String,
    pub run: Option<String>,
    pub idle: Option<String>,
    pub lean_joint: Option<String>,
    pub gait: Locomotion,
    pub blend: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RigSpec {
    pub feet: Option<Feet>,
    pub look: Option<Look>,
    pub springs: Vec<Bones>,
    pub walk: Option<Stride>,
}

impl RigSpec {
    pub const FIELDS: [&'static str; 4] = ["footIK", "lookAt", "springs", "locomotion"];

    pub fn read(values: Values<'_>, fields: [Value; 4]) -> Option<Self> {
        let [feet, look, springs, walk] = fields.map(|value| Field { values, value });
        let spec = Self {
            feet: feet.feet(),
            look: look.look(),
            springs: springs.springs(),
            walk: walk.walk(),
        };
        (spec != Self::default()).then_some(spec)
    }

    pub fn has_same_joints(&self, other: &Self) -> bool {
        fn names(spec: &RigSpec) -> impl PartialEq {
            let springs: Vec<_> = spec.springs.iter().map(|bones| &bones.joints).collect();
            let walk = spec.walk.as_ref();
            (
                spec.feet.as_ref().map(|feet| &feet.joints),
                spec.look.as_ref().map(|look| (&look.joints, &look.eyes)),
                springs,
                walk.map(|walk| (&walk.walk, &walk.run, &walk.idle, &walk.lean_joint)),
            )
        }
        names(self) == names(other)
    }
}

#[derive(Clone, Copy)]
struct Field<'a> {
    values: Values<'a>,
    value: Value,
}

impl<'a> Field<'a> {
    fn field(self, key: &str) -> Option<Self> {
        let Value::Record(id) = self.value else {
            return None;
        };
        let (keys, vals) = self.values.record(id).ok()?;
        let i = keys
            .iter()
            .position(|k| self.values.string(*k) == Ok(key))?;
        Some(Self {
            value: *vals.get(i)?,
            ..self
        })
    }

    fn argument(self, key: &str) -> Option<Self> {
        match self.value {
            Value::Record(_) => self.field(key).or_else(|| self.field("_0")),
            Value::Null => None,
            _ => Some(self),
        }
    }

    fn list(self) -> &'a [Value] {
        if let Value::List(range) = self.value {
            self.values.list(range).unwrap_or_default()
        } else {
            &[]
        }
    }

    fn text(self) -> Option<&'a str> {
        let Value::String(id) = self.value else {
            return None;
        };
        self.values.string(id).ok()
    }

    fn names(self, limit: usize) -> Vec<String> {
        if let Some(s) = self.text() {
            return (!s.is_empty()).then(|| s.to_owned()).into_iter().collect();
        }
        self.list()
            .iter()
            .take(limit)
            .filter_map(|&value| Self { value, ..self }.text())
            .filter(|n| !n.is_empty())
            .map(str::to_owned)
            .collect()
    }

    fn truth(self) -> bool {
        self.values.truth(self.value).unwrap_or(false)
    }
    fn number(self) -> Option<f64> {
        self.values.double(self.value)
    }
    fn clamp(self, default: f32, min: f32, max: f32) -> f32 {
        self.number()
            .filter(|f| f.is_finite())
            .map_or(default, |f| (f as f32).clamp(min, max))
    }
    fn scalar(self, key: &str, default: f32, min: f32, max: f32) -> f32 {
        self.field(key)
            .map_or(default, |n| n.clamp(default, min, max))
    }

    fn vector(self, limit: f32) -> Option<[f32; 3]> {
        let [x, y, z] = self.list() else {
            return None;
        };
        let v = [
            self.values.double(*x)?,
            self.values.double(*y)?,
            self.values.double(*z)?,
        ];
        v.iter()
            .all(|n| n.is_finite())
            .then(|| v.map(|n| (n as f32).clamp(-limit, limit)))
    }

    fn range(
        self,
        defaults: [f32; 2],
        min: f32,
        max: [f32; 2],
        second: impl FnOnce(f32, Option<f32>) -> f32,
    ) -> [f32; 2] {
        let (x, y) = if let &[x, y] = self.list() {
            (
                Self { value: x, ..self },
                Some(Self { value: y, ..self }.clamp(defaults[1], min, max[1])),
            )
        } else if self.number().is_some() {
            (self, None)
        } else {
            return defaults;
        };
        let x = x.clamp(defaults[0], min, max[0]);
        [x, second(x, y)]
    }

    fn owned(self, key: &str) -> Option<String> {
        self.field(key).and_then(Self::text).map(str::to_owned)
    }

    fn feet(self) -> Option<Feet> {
        let joints = self.argument("feet")?.names(MAX_FEET);
        if joints.is_empty() {
            return None;
        }
        let dust = self
            .field("dust")
            .filter(|d| !matches!(d.value, Value::Null | Value::Bool(false)));
        let events = self.field("events").is_none_or(Self::truth);
        Some(Feet {
            joints,
            ik: FootIk {
                weight: self.scalar("weight", 1., 0., 1.),
                max_step: self.scalar("maxStep", 0.45, 0., 5.),
                align: self.field("align").is_none_or(Self::truth),
                track_contact: events || dust.is_some(),
                tilt: self.scalar("tilt", 35., 0., 80.),
            },
            events,
            dust: dust.map(|d| crate::DocumentScene::packed_color(d.values, d.value, 0xff8a_b4c9)),
        })
    }

    fn look(self) -> Option<Look> {
        let target = self.argument("target")?;
        let point = target.vector(1e5);
        let node = target.text().map(str::to_owned);
        if point.is_none() && node.is_none() {
            return None;
        }
        let joints = self
            .field("joints")
            .map(|j| j.names(MAX_LOOK_JOINTS))
            .unwrap_or_default();
        Some(Look {
            point,
            node,
            joints: if joints.is_empty() {
                ["head", "neck"].map(str::to_owned).to_vec()
            } else {
                joints
            },
            eyes: self
                .field("eyes")
                .map(|e| e.names(MAX_EYES))
                .unwrap_or_default(),
            aim: LookAt {
                weight: self.scalar("weight", 1., 0., 1.),
                limits: self.field("limits").map_or([70., 40.], |l| {
                    l.range([70., 40.], 0., [179., 89.], |x, y| y.unwrap_or(x.min(89.)))
                }),
                smoothing: self.scalar("smoothing", 0.15, 0., 5.),
            },
        })
    }

    fn springs(self) -> Vec<Bones> {
        let bones = |&value: &Value| {
            let s = Self { value, ..self };
            let joints = s.argument("joints")?.names(MAX_CHAIN_JOINTS);
            let gravity = s.field("gravity");
            let wind = s.field("wind");
            let blowing = wind.and_then(|w| w.vector(50.));
            (joints.len() >= 2).then(|| Bones {
                joints,
                spring: Spring {
                    stiffness: s.scalar("stiffness", 0.6, 0., 20.),
                    damping: s.scalar("damping", 0.2, 0., 1.),
                    gravity: gravity.and_then(|g| g.vector(50.)).unwrap_or_else(|| {
                        [0., -gravity.map_or(0.6, |g| g.clamp(0.6, -50., 50.)), 0.]
                    }),
                    wind: blowing.unwrap_or_default(),
                    scene_wind: blowing.is_none() && wind.is_some_and(Self::truth),
                },
            })
        };
        self.list()
            .iter()
            .take(MAX_CHAINS)
            .filter_map(bones)
            .collect()
    }

    fn walk(self) -> Option<Stride> {
        let walk = self
            .argument("walk")?
            .text()
            .filter(|s| !s.is_empty())?
            .to_owned();
        let [walk_speed, run_speed] = self.field("speeds").map_or([1.2, 2.8], |l| {
            l.range([1.2, 2.8], 0.05, [100.; 2], |x, y| {
                y.map_or(x * 2.3, |run| run.max(x + 0.05))
            })
        });
        let lean = self.field("lean");
        Some(Stride {
            walk,
            run: self.owned("run"),
            idle: self.owned("idle"),
            lean_joint: lean.and_then(|l| l.owned("joint")),
            gait: Locomotion {
                walk_speed,
                run_speed,
                lean: lean
                    .and_then(|l| l.argument("amount"))
                    .map_or(1., |n| n.clamp(1., 0., 3.)),
                face: self.field("face").is_some_and(Self::truth),
                turn: self.scalar("turn", 10., 0.5, 60.),
            },
            blend: self.scalar("blend", 0.25, 0., 2.),
        })
    }
}
