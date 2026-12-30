#![forbid(unsafe_code)]

mod blend;
mod bones;
mod bounds;
mod character;
mod clip;
mod markers;
mod model;
mod morph;
mod player;
mod scene;

pub use blend::slerp;
pub use bounds::Bounds;
pub use clip::{Clip, interval};
pub use loom_model_payload::Error;
pub use markers::{MOST_PENDING, Markers};
pub use model::{Model, FARTHEST_POSITION, named_clips};
pub use morph::{Morph, MorphVertex, Vertex};
pub use player::{ClipTimes, Durations, Layer, Mode, Player, Sample, Scratch, Span};
pub use scene::Poses;
