use crate::clip::Clip;
use crate::reader::Place;
use crate::resampler::Pace;
use crate::stage::Stage;
use crate::{Kind, Listener, Volumes};
use std::sync::Arc;

#[derive(Debug)]
pub(crate) enum Command {
    AddGraph(u32),
    Attach(u32),
    Detach(u32),
    AddPlayer {
        graph: u32,
        player: u32,
        kind: Kind,
    },
    Volumes(u32, Volumes),
    Distance {
        graph: u32,
        maximum: f32,
        rolloff: f32,
    },
    Listener(u32, Listener),
    Load {
        player: u32,
        clip: Arc<Clip>,
        place: Place,
        pace: Pace,
        rises: bool,
    },
    Play(u32),
    Resume(u32, Arc<Clip>),
    Pause(u32),
    Stop(u32),
    Volume(u32, f32),
    Pan(u32, f32),
    Position(u32, [f32; 3]),
    Binaural(u32, bool),
    Lane(u32, Option<usize>),
    Rate(u32, Pace),
    Interrupt,
}

pub(crate) type Returned = (u32, Arc<Clip>);

#[derive(Debug, Default)]
pub(crate) struct Mailbox {
    pub(crate) turn: u64,
    pub(crate) has_endings: bool,
    pub(crate) commands: Vec<Command>,
    pub(crate) next: Option<Box<Stage>>,
    pub(crate) old: Option<Box<Stage>>,
    pub(crate) returned: Vec<Returned>,
}
