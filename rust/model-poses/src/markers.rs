use crate::Model;
use crate::player::{ClipTimes, Player, Span};

pub const MOST_PENDING: usize = 16;

#[derive(Debug, Default)]
pub struct Markers(Vec<(f32, u32)>);

impl Markers {
    pub fn set(&mut self, times: impl IntoIterator<Item = f32>, base: usize, extra: usize) {
        self.0.clear();
        self.0.extend(times.into_iter().zip(0..));
        let added = self
            .0
            .get_mut(base..)
            .and_then(|added| added.split_at_mut_checked(extra));
        for group in added.into_iter().flat_map(<[_; 2]>::from) {
            group.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        }
    }

    pub fn pass(
        &self,
        starts: bool,
        span: Option<Span>,
        clips: &impl ClipTimes,
        pending: usize,
        hit: impl FnMut(u32),
    ) {
        let crossed = span.and_then(|span| Some((span, clips.duration(span.clip)?)));
        let is_hit = |t: f32| {
            starts && t.abs() <= 1e-5
                || crossed.is_some_and(|(span, duration)| span.crosses(t, duration))
        };
        let hits = self
            .0
            .iter()
            .filter(|(t, _)| is_hit(*t))
            .map(|&(_, index)| index);
        hits.take(MOST_PENDING.saturating_sub(pending))
            .for_each(hit);
    }
}

#[derive(Debug, Default)]
pub(crate) struct ClipEvents {
    markers: Markers,
    names: Vec<String>,
    added: Vec<(String, f32, String)>,
    pub pending: Vec<(String, String)>,
}

impl ClipEvents {
    pub fn add(&mut self, model: &Model<'_>, player: &Player, events: &[(String, f32, String)]) {
        if self.added != events {
            self.added = events.to_vec();
            self.bind(model, player);
        }
    }

    pub fn start(&mut self, model: &Model<'_>, player: &Player) {
        self.bind(model, player);
        self.pass(model, player, player.time() == 0., None);
    }

    pub fn pass(&mut self, model: &Model<'_>, player: &Player, starts: bool, span: Option<Span>) {
        let Some(clip) = player.clip().and_then(|clip| model.clips().get(clip)) else {
            return;
        };
        let Self {
            markers,
            names,
            pending,
            ..
        } = self;
        markers.pass(starts, span, model, pending.len(), |event| {
            pending.push((names[event as usize].clone(), clip.name.clone()));
        });
    }

    fn bind(&mut self, model: &Model<'_>, player: &Player) {
        let Some((index, clip)) = player
            .clip()
            .and_then(|clip| Some((clip, model.clips().get(clip)?)))
        else {
            return;
        };
        let (common, named): (Vec<_>, Vec<_>) =
            self.added.iter().partition(|event| event.0.is_empty());
        let local: Vec<_> = named
            .into_iter()
            .filter(|event| model.clip(&event.0) == Some(index))
            .collect();
        let added = local
            .iter()
            .chain(&common)
            .map(|event| (event.1, event.2.clone()));
        let events: Vec<_> = clip.events.iter().cloned().chain(added).collect();
        self.markers.set(
            events.iter().map(|event| event.0),
            clip.events.len(),
            local.len(),
        );
        self.names = events.into_iter().map(|event| event.1).collect();
    }
}
