use crate::clip::Clip;
use crate::command::{Command, Mailbox, Returned};
use crate::reader::{Place, ratio};
use crate::renderer::Renderer;
use crate::resampler::Pace;
use crate::stage::{Room, Stage};
use crate::stream::ReadHead;
use crate::{Kind, Listener, Volumes};
use std::mem::{replace, swap, take};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Graph {
    index: u32,
    generation: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Player {
    index: u32,
    generation: u32,
}

#[derive(Clone, Copy, Debug, Default)]
struct Note {
    turn: u64,
    place: usize,
}

#[derive(Debug, Default)]
struct GraphState {
    generation: u32,
    players: Vec<Player>,
    attached: usize,
    distance: Note,
    listener: Note,
}

#[derive(Debug)]
struct PlayerState {
    generation: u32,
    kind: Kind,
    clip: Option<Arc<Clip>>,
    may_rest: bool,
    sounds: usize,
    speed: f32,
    volume: Note,
    pan: Note,
    position: Note,
    binaural: Note,
    lane: Note,
    rate: Note,
}

#[derive(Debug)]
pub struct Control {
    mailbox: Arc<Mutex<Mailbox>>,
    returned: Vec<Returned>,
    graphs: Vec<GraphState>,
    players: Vec<PlayerState>,
    free_graphs: Vec<u32>,
    free_players: Vec<u32>,
    attached: usize,
    sounds: usize,
    room: Room,
}

impl From<Graph> for u64 {
    fn from(graph: Graph) -> Self {
        number(graph.index, graph.generation)
    }
}

impl From<u64> for Graph {
    fn from(number: u64) -> Self {
        let (index, generation) = parts(number);
        Self { index, generation }
    }
}

impl From<Player> for u64 {
    fn from(player: Player) -> Self {
        number(player.index, player.generation)
    }
}

impl From<u64> for Player {
    fn from(number: u64) -> Self {
        let (index, generation) = parts(number);
        Self { index, generation }
    }
}

fn number(index: u32, generation: u32) -> u64 {
    (u64::from(generation) << 32) + u64::from(index) + 1
}

fn parts(number: u64) -> (u32, u32) {
    let place = number.wrapping_sub(1);
    (place as u32, (place >> 32) as u32)
}

fn open(mailbox: &Mutex<Mailbox>) -> MutexGuard<'_, Mailbox> {
    mailbox.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Mailbox {
    fn renew(&mut self, note: &mut Note, command: Command) {
        if note.turn == self.turn
            && let Some(place) = self.commands.get_mut(note.place)
        {
            *place = command;
            return;
        }
        *note = Note {
            turn: self.turn,
            place: self.commands.len(),
        };
        self.commands.push(command);
    }
}

impl PlayerState {
    fn new(kind: Kind, generation: u32) -> Self {
        Self {
            generation,
            kind,
            clip: None,
            may_rest: false,
            sounds: 0,
            speed: 1.0,
            volume: Note::default(),
            pan: Note::default(),
            position: Note::default(),
            binaural: Note::default(),
            lane: Note::default(),
            rate: Note::default(),
        }
    }

    fn pace(&self, clip: &Clip) -> Pace {
        let speed = if self.kind == Kind::Spatial {
            self.speed
        } else {
            1.0
        };
        Pace::new(ratio(clip), speed)
    }
}

impl Control {
    pub fn new() -> (Self, Renderer) {
        let room = Room {
            graphs: 4,
            attached: 4,
            players: 32,
            sounds: 32,
        };
        let mailbox = Mailbox {
            turn: 1,
            returned: Vec::with_capacity(room.sounds),
            ..Mailbox::default()
        };
        let control = Self {
            mailbox: Arc::new(Mutex::new(mailbox)),
            returned: Vec::with_capacity(room.sounds),
            graphs: Vec::new(),
            players: Vec::new(),
            free_graphs: Vec::new(),
            free_players: Vec::new(),
            attached: 0,
            sounds: 0,
            room,
        };
        drop(open(&control.mailbox));
        let renderer = Renderer::new(control.mailbox.clone(), Box::new(Stage::with_room(room)));
        (control, renderer)
    }

    pub fn collect(&mut self) {
        let mut mailbox = open(&self.mailbox);
        swap(&mut mailbox.returned, &mut self.returned);
        let old = mailbox.old.take();
        drop(mailbox);
        drop(old);
        self.sounds -= self.returned.len();
        for (player, _) in self.returned.drain(..) {
            self.players[player as usize].sounds -= 1;
        }
    }

    pub fn has_endings(&self) -> bool {
        let mailbox = open(&self.mailbox);
        mailbox.has_endings || !mailbox.commands.is_empty()
    }

    pub fn sounds(&self, player: Player) -> usize {
        let state = self.players.get(player.index as usize);
        let state = state.filter(|state| state.generation == player.generation);
        state.map_or(0, |state| state.sounds)
    }

    fn make_room(&mut self) {
        let wanted = Room {
            graphs: self.graphs.len(),
            attached: self.attached,
            players: self.players.len(),
            sounds: self.sounds,
        };
        if self.room.holds(wanted) {
            return;
        }
        self.room = self.room.grown(wanted);
        let stage = Box::new(Stage::with_room(self.room));
        let mut returned = Vec::with_capacity(self.room.sounds);
        self.returned = Vec::with_capacity(self.room.sounds);
        let mut mailbox = open(&self.mailbox);
        returned.append(&mut mailbox.returned);
        let returned = replace(&mut mailbox.returned, returned);
        let old = (mailbox.next.replace(stage), mailbox.old.take());
        drop(mailbox);
        drop((returned, old));
    }

    fn send(&mut self, command: Command) {
        self.make_room();
        open(&self.mailbox).commands.push(command);
    }

    fn graph(&mut self, graph: Graph) -> Option<&mut GraphState> {
        let state = self.graphs.get_mut(graph.index as usize)?;
        (state.generation == graph.generation).then_some(state)
    }

    fn player(&mut self, player: Player) -> Option<&mut PlayerState> {
        let state = self.players.get_mut(player.index as usize)?;
        (state.generation == player.generation).then_some(state)
    }

    fn renew(&mut self, player: Player, note: fn(&mut PlayerState) -> &mut Note, command: Command) {
        let state = self.players.get_mut(player.index as usize);
        if let Some(state) = state.filter(|state| state.generation == player.generation) {
            open(&self.mailbox).renew(note(state), command);
        }
    }

    pub fn add_graph(&mut self) -> Graph {
        let index = self.free_graphs.pop().unwrap_or_else(|| {
            self.graphs.push(GraphState::default());
            self.graphs.len() as u32 - 1
        });
        self.send(Command::AddGraph(index));
        Graph {
            index,
            generation: self.graphs[index as usize].generation,
        }
    }

    pub fn remove_graph(&mut self, graph: Graph) {
        self.detach(graph);
        if let Some(state) = self.graph(graph) {
            *state = GraphState {
                generation: graph.generation.wrapping_add(1),
                ..GraphState::default()
            };
            self.free_graphs.push(graph.index);
        }
    }

    pub fn attach(&mut self, graph: Graph) {
        if let Some(state) = self.graph(graph) {
            state.attached += 1;
            self.attached += 1;
            self.send(Command::Attach(graph.index));
        }
    }

    pub fn detach(&mut self, graph: Graph) {
        let Some(state) = self.graph(graph) else {
            return;
        };
        let (attached, players) = (take(&mut state.attached), take(&mut state.players));
        self.attached -= attached;
        for player in players {
            let state = &mut self.players[player.index as usize];
            state.generation = state.generation.wrapping_add(1);
            state.clip = None;
            self.free_players.push(player.index);
        }
        self.send(Command::Detach(graph.index));
        self.collect();
    }

    pub fn set_volumes(&mut self, graph: Graph, volumes: Volumes) {
        if self.graph(graph).is_some() {
            self.send(Command::Volumes(graph.index, volumes));
        }
    }

    pub fn set_distance(&mut self, graph: Graph, maximum: f32, rolloff: f32) {
        let mailbox = self.mailbox.clone();
        if let Some(state) = self.graph(graph) {
            let command = Command::Distance {
                graph: graph.index,
                maximum,
                rolloff,
            };
            open(&mailbox).renew(&mut state.distance, command);
        }
    }

    pub fn set_listener(&mut self, graph: Graph, listener: Listener) {
        let mailbox = self.mailbox.clone();
        if let Some(state) = self.graph(graph) {
            let command = Command::Listener(graph.index, listener);
            open(&mailbox).renew(&mut state.listener, command);
        }
    }

    pub fn add_player(&mut self, graph: Graph, kind: Kind) -> Option<Player> {
        self.graph(graph)?;
        let index = match self.free_players.pop() {
            Some(index) => {
                let state = &mut self.players[index as usize];
                *state = PlayerState {
                    sounds: state.sounds,
                    ..PlayerState::new(kind, state.generation)
                };
                index
            }
            None => {
                self.players.push(PlayerState::new(kind, 0));
                self.players.len() as u32 - 1
            }
        };
        let player = Player {
            index,
            generation: self.players[index as usize].generation,
        };
        self.graph(graph)?.players.push(player);
        self.send(Command::AddPlayer {
            graph: graph.index,
            player: index,
            kind,
        });
        Some(player)
    }

    pub fn load(&mut self, player: Player, clip: &Arc<Clip>, loops: bool, offset: f64) {
        self.collect();
        let Some(state) = self.player(player) else {
            return;
        };
        (state.may_rest, state.rate) = (false, Note::default());
        let old = state.clip.replace(clip.clone());
        let pace = state.pace(clip);
        state.sounds += 1;
        self.sounds += 1;
        self.send(Command::Load {
            player: player.index,
            clip: clip.clone(),
            place: Place {
                head: ReadHead::new(clip.frames(), clip.rate(), loops, offset),
                fraction: 0,
            },
            pace,
            rises: offset > 0.0,
        });
        drop(old);
    }

    pub fn play(&mut self, player: Player) {
        let Some(state) = self.player(player) else {
            return;
        };
        let rests = take(&mut state.may_rest);
        let Some(clip) = state.clip.clone().filter(|_| rests) else {
            return self.send(Command::Play(player.index));
        };
        state.rate = Note::default();
        state.sounds += 1;
        self.sounds += 1;
        self.send(Command::Resume(player.index, clip));
    }

    pub fn pause(&mut self, player: Player) {
        if let Some(state) = self.player(player) {
            (state.may_rest, state.rate) = (true, Note::default());
            self.send(Command::Pause(player.index));
        }
    }

    pub fn stop(&mut self, player: Player) {
        if let Some(state) = self.player(player) {
            (state.may_rest, state.rate) = (false, Note::default());
            state.clip = None;
            self.send(Command::Stop(player.index));
            self.collect();
        }
    }

    pub fn set_volume(&mut self, player: Player, level: f32) {
        let command = Command::Volume(player.index, level);
        self.renew(player, |state| &mut state.volume, command);
    }

    pub fn set_pan(&mut self, player: Player, pan: f32) {
        let command = Command::Pan(player.index, pan);
        self.renew(player, |state| &mut state.pan, command);
    }

    pub fn set_position(&mut self, player: Player, position: [f32; 3]) {
        let command = Command::Position(player.index, position);
        self.renew(player, |state| &mut state.position, command);
    }

    pub fn set_binaural(&mut self, player: Player, is_binaural: bool) {
        let command = Command::Binaural(player.index, is_binaural);
        if self
            .player(player)
            .is_some_and(|state| state.kind == Kind::Spatial)
        {
            self.renew(player, |state| &mut state.binaural, command);
        }
    }

    pub(crate) fn set_lane(&mut self, player: Player, lane: Option<usize>) {
        let command = Command::Lane(player.index, lane);
        self.renew(player, |state| &mut state.lane, command);
    }

    pub fn set_rate(&mut self, player: Player, rate: f32) {
        let Some(state) = self.player(player) else {
            return;
        };
        state.speed = rate;
        if state.kind == Kind::Spatial
            && let Some(clip) = &state.clip
        {
            let command = Command::Rate(player.index, state.pace(clip));
            self.renew(player, |state| &mut state.rate, command);
        }
    }

    pub fn interrupt(&mut self) {
        self.send(Command::Interrupt);
    }
}
