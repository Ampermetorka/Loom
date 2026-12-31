use safer_ffi::prelude::*;

#[derive_ReprC]
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoomPlayerEventKind {
    Play,
    Pause,
    TogglePlayPause,
    NextTrack,
    PreviousTrack,
    Seek,
    Lost,
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoomPlayerEvent {
    pub(super) kind: LoomPlayerEventKind,
    pub(super) connection: u32,
    pub(super) seconds: f64,
}

#[derive_ReprC]
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoomPlayerKind {
    Audio,
    Video,
}

#[derive_ReprC]
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoomPlayerState {
    Playing,
    Paused,
    Stopped,
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomPlayerArtwork<'a> {
    pub(super) fresh: bool,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) pixels: c_slice::Ref<'a, u8>,
}

#[derive_ReprC]
#[repr(C)]
pub struct LoomPlayerItem<'a> {
    pub(super) title: c_slice::Ref<'a, u8>,
    pub(super) artist: c_slice::Ref<'a, u8>,
    pub(super) has_artist: bool,
    pub(super) kind: LoomPlayerKind,
    pub(super) state: LoomPlayerState,
    pub(super) duration: f64,
    pub(super) elapsed: f64,
    pub(super) rate: f64,
    pub(super) track_identity: c_slice::Ref<'a, u8>,
    pub(super) has_track_identity: bool,
    pub(super) artwork: LoomPlayerArtwork<'a>,
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LoomPlayerAvailable {
    pub(super) next: bool,
    pub(super) previous: bool,
    pub(super) seek: bool,
}

pub(super) type Artwork = (u32, u32, Vec<u8>);

impl LoomPlayerItem<'_> {
    pub(super) fn read(&self) -> (NowPlaying, Option<Option<Artwork>>) {
        let title = String::from_utf8_lossy(self.title.as_slice()).into_owned();
        let artist = self.has_artist.then(|| String::from_utf8_lossy(self.artist.as_slice()).into_owned());
        let track_identity = self.has_track_identity.then(|| self.track_identity.as_slice().to_vec());
        let artwork = self.artwork.fresh.then(|| {
            (self.artwork.width > 0 && self.artwork.height > 0 && !self.artwork.pixels.is_empty())
                .then(|| (self.artwork.width, self.artwork.height, self.artwork.pixels.as_slice().to_vec()))
        });
        (NowPlaying::new(title, artist, self.kind, self.state, self.duration, self.elapsed, self.rate, track_identity, 0), artwork)
    }
}

pub(super) fn strip_nul(text: &str) -> String {
    text.chars().filter(|&c| c != '\0').collect()
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct NowPlaying {
    pub(super) title: String,
    pub(super) artist: Option<String>,
    pub(super) kind: LoomPlayerKind,
    pub(super) state: LoomPlayerState,
    pub(super) duration: f64,
    pub(super) elapsed: f64,
    pub(super) rate: f64,
    pub(super) track_identity: Option<Vec<u8>>,
    pub(super) artwork_version: u64,
}

impl NowPlaying {
    pub(super) fn new(
        title: String,
        artist: Option<String>,
        kind: LoomPlayerKind,
        state: LoomPlayerState,
        duration: f64,
        elapsed: f64,
        rate: f64,
        track_identity: Option<Vec<u8>>,
        artwork_version: u64,
    ) -> Self {
        let duration = if duration.is_finite() { duration.max(0.0) } else { 0.0 };
        let elapsed = if elapsed.is_finite() { elapsed.max(0.0).min(duration) } else { 0.0 };
        let rate = if rate.is_finite() { rate.max(0.0) } else { 0.0 };
        Self { title, artist, kind, state, duration, elapsed, rate, track_identity, artwork_version }
    }

    pub(super) fn current_position(&self, published_at: f64, now: f64) -> f64 {
        if self.state == LoomPlayerState::Playing {
            let next = self.elapsed + (now - published_at).max(0.0) * self.rate;
            if next.is_finite() { next.max(0.0).min(self.duration) } else { 0.0 }
        } else {
            self.elapsed
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) fn is_new_track(&self, previous: Option<&Self>) -> bool {
        let Some(previous) = previous else { return true };
        if previous.track_identity.is_some() || self.track_identity.is_some() {
            previous.track_identity != self.track_identity
        } else {
            previous.title != self.title || previous.artist != self.artist || previous.kind != self.kind
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Position {
    pub(super) value: f64,
    pub(super) at: f64,
    pub(super) advance: f64,
    pub(super) limit: Option<f64>,
}

impl Position {
    fn expected(self, time: f64) -> f64 {
        let next = self.value + (time - self.at).max(0.0) * self.advance;
        self.limit.map_or(next, |limit| next.min(limit))
    }

    pub(super) fn jumped(self, next: f64, time: f64, is_playing: bool) -> bool {
        (next - self.expected(time)).abs() > if is_playing { 0.5 } else { 0.01 }
    }
}
