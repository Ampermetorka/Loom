use crate::{Rect, unit_rect};
use loom_game::{Frame, SpriteAnimator, SpriteSheet};
use std::cell::RefCell;

pub fn follow_body_clip(
    animator: &mut SpriteAnimator,
    sheet: &SpriteSheet,
    mode: Option<usize>,
) -> bool {
    let Some(index) = mode.filter(|&i| i < sheet.clips.len()) else {
        return false;
    };
    let current = animator.clip() as usize;
    if index == current || (!animator.finished() && sheet.clips.get(current).is_some_and(|c| !c.repeats)) {
        return false;
    }
    animator.play(index as i64, false);
    true
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpritePicture {
    pub sheet: usize,
    pub part: Frame,
    pub flipped: bool,
    pub unit: Option<Rect>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpriteNote {
    pub id: usize,
    pub clip: i64,
    pub event: Option<String>,
}
#[derive(Clone, Copy, Debug)]
pub enum SpriteCommand<'a> {
    Configure {
        id: usize,
        clip: Option<&'a str>,
        flip: Option<bool>,
        playing: bool,
        speed: f32,
    },
    Body {
        id: usize,
        mode: Option<&'a str>,
        walking: bool,
        facing: f32,
    },
    Play {
        id: usize,
        clip: &'a str,
        restart: bool,
    },
    Pose {
        id: usize,
        position: [f32; 2],
        rotation: [f32; 2],
        scale: f32,
        center: [f64; 2],
    },
    Remove(usize),
}
#[derive(Default)]
pub struct SpriteFrame {
    pub pictures: Vec<(usize, Option<SpritePicture>)>,
    pub events: Vec<SpriteNote>,
    pub poses: Vec<(usize, [f64; 4])>,
}
struct Slot {
    sheet: usize,
    animator: SpriteAnimator,
    explicit: Option<String>,
    flip: Option<bool>,
    body_flip: bool,
    body_mode: Option<usize>,
    stationary: bool,
    playing: bool,
    shown: Option<(i32, bool)>,
    pose_index: usize,
}
#[derive(Default)]
pub struct Sprites {
    sheets: Vec<(SpriteSheet, [i64; 2])>,
    locomotion: Vec<[Option<usize>; 2]>,
    slots: Vec<Option<Slot>>,
    ids: Vec<usize>,
    next_id: usize,
    vacant: usize,
    active: Vec<u64>,
    dirty: Vec<usize>,
    queued: Vec<bool>,
    output: SpriteFrame,
}
impl Sprites {
    pub fn sheet(&mut self, sheet: SpriteSheet, size: [i64; 2]) -> usize {
        let id = self.sheets.len();
        self.locomotion
            .push([sheet.clip_index("idle"), sheet.clip_index("walk")]);
        self.sheets.push((sheet, size));
        id
    }
    pub fn atlas(&mut self, sheet: usize, size: [i64; 2]) {
        let Some(entry) = self.sheets.get_mut(sheet) else {
            return;
        };
        entry.1 = size;
        for id in 0..self.slots.len() {
            if let Some(slot) = &mut self.slots[id]
                && slot.sheet == sheet
            {
                slot.shown = None;
                self.mark(id)
            }
        }
    }
    pub fn insert(&mut self, sheet: usize) -> Option<usize> {
        self.sheets.get(sheet)?;
        let public = self.next_id;
        self.next_id = self.next_id.checked_add(1)?;
        self.ids.push(public);
        let id = self.slots.len();
        self.slots.push(Some(Slot {
            sheet,
            animator: SpriteAnimator::new(0),
            explicit: None,
            flip: None,
            body_flip: false,
            body_mode: None,
            stationary: false,
            playing: true,
            shown: None,
            pose_index: usize::MAX,
        }));
        if id.is_multiple_of(64) {
            self.active.push(0)
        }
        self.queued.push(false);
        self.mark(id);
        self.activity(id);
        Some(public)
    }
    fn index(ids: &[usize], id: usize) -> Option<usize> {
        if ids.get(id) == Some(&id) {
            Some(id)
        } else {
            ids.binary_search(&id).ok()
        }
    }
    fn compact(&mut self) {
        if self.vacant < 64 || self.vacant < self.slots.len().div_ceil(2) {
            return;
        }
        let mut i = 0;
        self.ids.retain(|_| {
            let keep = self.slots[i].is_some();
            i += 1;
            keep
        });
        self.slots.retain(Option::is_some);
        self.queued.truncate(self.slots.len());
        self.queued.fill(false);
        self.active.truncate(self.slots.len().div_ceil(64));
        self.active.fill(0);
        for i in 0..self.slots.len() {
            self.activity(i)
        }
        self.vacant = 0;
    }
    fn mark(&mut self, id: usize) {
        if !self.queued[id] {
            self.queued[id] = true;
            self.dirty.push(id)
        }
    }
    fn activity(&mut self, id: usize) {
        if self.slots[id].as_ref().is_some_and(|s| {
            s.playing
                && s.animator.speed > 0.
                && !s.animator.finished()
                && self.sheets[s.sheet]
                    .0
                    .clips
                    .get(s.animator.clip() as usize)
                    .is_some_and(|c| c.is_animated())
        }) {
            self.active[id / 64] |= 1u64 << (id % 64);
        } else {
            self.active[id / 64] &= !(1u64 << (id % 64));
        }
    }
    pub fn wants_clock(&self) -> bool {
        self.active.iter().any(|&word| word != 0)
    }
    pub fn picture(&self, id: usize) -> Option<SpritePicture> {
        let slot = self.slots.get(Self::index(&self.ids, id)?)?.as_ref()?;
        let (frame, flipped) = slot.shown?;
        let (sheet, size) = &self.sheets[slot.sheet];
        let part = sheet.source_rect(frame);
        Some(SpritePicture {
            sheet: slot.sheet,
            part,
            flipped,
            unit: unit_rect(part, size[0], size[1]),
        })
    }
    pub fn frame(
        &mut self,
        commands: &[SpriteCommand],
        dt: f64,
        events: bool,
        ends: bool,
    ) -> &SpriteFrame {
        self.frame_iter(commands.iter().copied(), dt, events, ends)
    }
    pub(crate) fn frame_iter<'a>(
        &mut self,
        commands: impl Iterator<Item = SpriteCommand<'a>>,
        dt: f64,
        events: bool,
        ends: bool,
    ) -> &SpriteFrame {
        self.output.events.clear();
        self.output.poses.clear();
        self.output.pictures.clear();
        let notes = RefCell::new(&mut self.output.events);
        let note = |id, clip, name: Option<&str>| {
            if (if name.is_some() { events } else { ends }) && notes.borrow().len() < 16 {
                notes.borrow_mut().push(SpriteNote {
                    id,
                    clip,
                    event: name.map(str::to_owned),
                });
            }
        };
        let mut removed = false;
        for command in commands {
            use SpriteCommand::*;
            let public = match command {
                Pose { id, .. }
                | Configure { id, .. }
                | Body { id, .. }
                | Play { id, .. }
                | Remove(id) => id,
            };
            let Some(id) = Self::index(&self.ids, public) else {
                continue;
            };
            let Some(Some(slot)) = self.slots.get_mut(id) else {
                continue;
            };
            let sheet = &self.sheets[slot.sheet].0;
            match command {
                Pose {
                    position,
                    rotation,
                    scale,
                    center,
                    ..
                } => {
                    let pose = [
                        position[0] as f64 * scale as f64 - center[0],
                        position[1] as f64 * scale as f64 - center[1],
                        rotation[0] as f64,
                        rotation[1] as f64,
                    ];
                    if let Some((owner, last)) = self.output.poses.get_mut(slot.pose_index)
                        && *owner == public
                    {
                        *last = pose;
                    } else {
                        slot.pose_index = self.output.poses.len();
                        self.output.poses.push((public, pose));
                    }
                    continue;
                }
                Remove(_) => {
                    removed = true;
                    self.vacant += 1;
                    self.slots[id] = None;
                    self.active[id / 64] &= !(1u64 << (id % 64));
                }
                Configure {
                    clip,
                    flip,
                    playing,
                    speed,
                    ..
                } => {
                    if !match (slot.explicit.as_deref(), clip) {
                        (Some(a), Some(b)) => loom_strings::equal(a, b),
                        (None, None) => true,
                        _ => false,
                    } {
                        slot.explicit = clip.map(str::to_owned);
                        if let Some(k) = clip.and_then(|n| sheet.clip_index(n)) {
                            slot.animator.play(k as i64, slot.animator.finished());
                            slot.animator.start(sheet, |c, n| note(public, c, Some(n)));
                        }
                    }
                    slot.playing = playing;
                    slot.flip = flip;
                    slot.animator.speed = crate::bounded(speed, 1., 0., 16.);
                }
                Body {
                    mode,
                    walking,
                    facing,
                    ..
                } => {
                    slot.body_flip = facing < 0.;
                    slot.stationary = mode.is_none() && !walking;
                    slot.body_mode = if let Some(mode) = mode {
                        sheet.clip_index(mode)
                    } else if walking {
                        self.locomotion[slot.sheet][1]
                    } else {
                        None
                    };
                }
                Play { clip, restart, .. } => {
                    if let Some(k) = sheet.clip_index(clip) {
                        slot.animator.play(k as i64, restart);
                        slot.animator.start(sheet, |c, n| note(public, c, Some(n)));
                    }
                }
            }
            if !self.queued[id] {
                self.queued[id] = true;
                self.dirty.push(id)
            }
        }
        if removed {
            self.output.poses.retain(|(id, _)| {
                Self::index(&self.ids, *id).is_some_and(|i| self.slots[i].is_some())
            });
        }
        for &id in &self.dirty {
            self.active[id / 64] |= 1u64 << (id % 64);
        }
        for (index, &word) in self.active.iter().enumerate() {
            let mut pending = word;
            while pending != 0 {
                let id = index * 64 + pending.trailing_zeros() as usize;
                let public = self.ids[id];
                pending &= pending - 1;
                let Some(slot) = &mut self.slots[id] else {
                    continue;
                };
                let sheet = &self.sheets[slot.sheet].0;
                let before = slot.animator.frame(sheet);
                let [idle, walk] = self.locomotion[slot.sheet];
                let mode = if slot.stationary && walk == Some(slot.animator.clip() as usize) {
                    idle
                } else {
                    slot.body_mode
                };
                if slot.explicit.is_none() && follow_body_clip(&mut slot.animator, sheet, mode) {
                    slot.animator.start(sheet, |c, n| note(public, c, Some(n)));
                }
                if slot.playing {
                    slot.animator.advance(
                        dt,
                        sheet,
                        |c, n| note(public, c, Some(n)),
                        |c| note(public, c, None),
                    );
                }
                if (before != slot.animator.frame(sheet) || slot.animator.finished())
                    && !self.queued[id]
                {
                    self.queued[id] = true;
                    self.dirty.push(id)
                }
            }
        }
        self.dirty.sort_unstable();
        for at in 0..self.dirty.len() {
            let id = self.dirty[at];
            self.activity(id);
            self.queued[id] = false;
            let Some(slot) = &mut self.slots[id] else {
                self.output.pictures.push((self.ids[id], None));
                continue;
            };
            let (sheet, size) = &self.sheets[slot.sheet];
            let frame = slot.animator.frame(sheet);
            let flipped = slot.flip.unwrap_or(slot.body_flip);
            if slot.shown != Some((frame, flipped)) {
                slot.shown = Some((frame, flipped));
                let part = sheet.source_rect(frame);
                self.output.pictures.push((
                    self.ids[id],
                    Some(SpritePicture {
                        sheet: slot.sheet,
                        part,
                        flipped,
                        unit: unit_rect(part, size[0], size[1]),
                    }),
                ));
            }
        }
        self.dirty.clear();
        if removed {
            self.compact()
        }
        &self.output
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SpriteBudget {
    pub sprites: usize,
    pub pixels: usize,
    pub frames: usize,
}
impl Default for SpriteBudget {
    fn default() -> Self {
        Self {
            sprites: 64,
            pixels: 256 * 256,
            frames: 64,
        }
    }
}
impl SpriteBudget {
    pub fn admits(
        self,
        sheet: &SpriteSheet,
        art: Option<&loom_game::PixelArt>,
        shown: usize,
        atlas_pixels: usize,
        known: bool,
    ) -> bool {
        let Some(area) = art.and_then(|a| a.width.checked_mul(a.height)) else {
            return false;
        };
        area <= self.pixels
            && shown < self.sprites
            && sheet
                .clips
                .iter()
                .try_fold(0usize, |n, c| n.checked_add(c.frames.len()))
                .is_some_and(|n| n <= self.frames)
            && (known
                || atlas_pixels
                    .checked_add(area)
                    .is_some_and(|n| n <= self.pixels.saturating_mul(4)))
    }
}
pub fn atlas_key(image: &str, art: Option<&loom_game::PixelArt>) -> String {
    match art {
        None => format!("image:{image}"),
        Some(art) => format!("pixels:{image}:{}:{}", art.indices.len(), art.palette.len()),
    }
}
