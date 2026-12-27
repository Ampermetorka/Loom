use super::{
    FillBlur,
    motion::{Blended, Pace, Track},
    shader::{Shader, ShaderArguments, ShaderPass},
};
use std::sync::Arc;

fn mixed<const N: usize>(from: [f32; N], to: [f32; N], by: f64) -> [f32; N] {
    std::array::from_fn(|at| from[at] + (to[at] - from[at]) * by as f32)
}

impl Blended for ShaderArguments {
    fn blended(self, to: Self, by: f64) -> Self {
        std::array::from_fn(|at| mixed(self[at], to[at], by))
    }
}

impl FillBlur {
    fn is_like(&self, other: &Self) -> bool {
        self.scale == other.scale && self.flags == other.flags
    }

    fn toward(self, to: Self, by: f64) -> Self {
        Self { radius: mixed(self.radius, to.radius, by), within: mixed(self.within, to.within, by), ..to }
    }
}

impl ShaderPass {
    fn is_like(&self, other: &Self) -> bool {
        let blurs = match (&self.blur, &other.blur) {
            (Some(own), Some(other)) => own.is_like(other),
            (own, other) => own.is_none() && other.is_none(),
        };
        blurs && self.name == other.name && self.scale == other.scale
    }

    fn toward(self, to: Self, by: f64) -> Self {
        let blur = self.blur.zip(to.blur).map(|(from, to)| from.toward(to, by));
        Self { arguments: self.arguments.blended(to.arguments, by), blur, ..to }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Passes {
    steps: Vec<ShaderPass>,
    blurs: Vec<FillBlur>,
}

impl Passes {
    fn of(shader: &Shader) -> Self {
        Self { steps: shader.passes.clone(), blurs: shader.blurs.clone() }
    }

    fn are_like(&self, shader: &Shader) -> bool {
        self.steps.len() == shader.passes.len()
            && self.blurs.len() == shader.blurs.len()
            && self.steps.iter().zip(&shader.passes).all(|(own, other)| own.is_like(other))
            && self.blurs.iter().zip(&shader.blurs).all(|(own, other)| own.is_like(other))
    }
}

impl Blended for Passes {
    fn blended(self, to: Self, by: f64) -> Self {
        Self {
            steps: self.steps.into_iter().zip(to.steps).map(|(from, to)| from.toward(to, by)).collect(),
            blurs: self.blurs.into_iter().zip(to.blurs).map(|(from, to)| from.toward(to, by)).collect(),
        }
    }
}

pub(super) struct ShaderGlide {
    name: Arc<str>,
    arguments: Track<ShaderArguments>,
    passes: Track<Passes>,
    shown: (ShaderArguments, Passes),
    pub is_unseen: bool,
    pub is_stopped: bool,
}

impl ShaderGlide {
    pub fn new(shader: &Shader) -> Self {
        let passes = Passes::of(shader);
        Self {
            name: Arc::clone(&shader.name),
            arguments: Track::new(shader.arguments),
            passes: Track::new(passes.clone()),
            shown: (shader.arguments, passes),
            is_unseen: false,
            is_stopped: false,
        }
    }

    pub fn aim(&mut self, shader: &Shader, pace: Option<Pace>, stands: bool, now: f64, tail: f64) {
        if stands || self.is_unseen || self.name != shader.name {
            *self = Self::new(shader);
            return;
        }
        let turns = pace.filter(|_| self.passes.target().are_like(shader));
        self.shown = (
            self.arguments.aim_after(shader.arguments, pace.filter(|_| shader.animates_arguments), false, now, tail),
            self.passes.aim_after(Passes::of(shader), turns, false, now, tail),
        );
    }

    pub fn look(&mut self, now: f64) {
        self.shown = (self.arguments.value(now), self.passes.value(now));
    }

    pub fn runs(&self) -> bool {
        self.arguments.runs() || self.passes.runs()
    }

    pub fn move_on(&mut self, by: f64) {
        self.arguments.move_on(by);
        self.passes.move_on(by);
    }

    pub fn dress(&self, shader: &mut Shader) {
        let (arguments, Passes { steps, blurs }) = &self.shown;
        shader.arguments = *arguments;
        shader.passes.clone_from(steps);
        shader.blurs.clone_from(blurs);
        shader.glides = self.runs() && !self.is_stopped;
    }
}
