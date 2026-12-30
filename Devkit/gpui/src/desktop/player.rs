mod cover;

use super::bus;
use cover::Cover;
use LoomPlayerEventKind as Kind;
use safer_ffi::prelude::*;
use std::{
    collections::HashMap,
    env, mem,
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU32, Ordering},
    },
    thread,
};
use zbus::{
    blocking::{Connection, MessageIterator},
    fdo, interface,
    message::{Flags, Message},
    zvariant::{ObjectPath, OwnedObjectPath, Value},
};

const NAME: &str = "org.mpris.MediaPlayer2.telegram";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const SUSPEND: u32 = 4;
const NO_TRACK: &str = "/org/mpris/MediaPlayer2/TrackList/NoTrack";

#[derive_ReprC]
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LoomPlayerEventKind {
    Play,
    Pause,
    PlayPause,
    Stop,
    Next,
    Previous,
    Seek,
    SetPosition,
    Lost,
}

#[derive_ReprC]
#[repr(C)]
pub struct LoomPlayerEvent {
    kind: LoomPlayerEventKind,
    connection: u32,
    value: i64,
    track: Option<char_p::Raw>,
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomPlayerArtist<'a> {
    name: char_p::Ref<'a>,
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomPlayerArtwork<'a> {
    fresh: bool,
    width: u32,
    height: u32,
    pixels: c_slice::Ref<'a, u8>,
}

#[derive_ReprC]
#[repr(C)]
pub struct LoomPlayerContent<'a> {
    status: char_p::Ref<'a>,
    track: char_p::Ref<'a>,
    title: char_p::Ref<'a>,
    artists: c_slice::Ref<'a, LoomPlayerArtist<'a>>,
    artwork: LoomPlayerArtwork<'a>,
    rate: f64,
    length: i64,
    next: bool,
    previous: bool,
    seek: bool,
}

#[derive(Clone, Copy)]
struct Listener {
    connection: u32,
    position: extern "C" fn(u32) -> i64,
    event: extern "C" fn(LoomPlayerEvent),
}

type Fields = HashMap<&'static str, Value<'static>>;

#[derive(Clone, Debug, PartialEq)]
struct Content {
    status: String,
    rate: f64,
    track: OwnedObjectPath,
    length: Option<i64>,
    title: String,
    artists: Vec<String>,
    artwork: String,
    next: bool,
    previous: bool,
    seek: bool,
}

impl Default for Content {
    fn default() -> Self {
        let track = ObjectPath::from_static_str_unchecked(NO_TRACK).into();
        Self {
            status: "Stopped".into(),
            rate: 1.0,
            track,
            length: None,
            title: String::new(),
            artists: Vec::new(),
            artwork: String::new(),
            next: false,
            previous: false,
            seek: false,
        }
    }
}

struct Publication<'a> {
    status: &'a str,
    rate: f64,
    track: &'a str,
    length: Option<i64>,
    title: &'a str,
    artists: Vec<String>,
    artwork: &'a str,
    next: bool,
    previous: bool,
    seek: bool,
}

impl<'a> From<LoomPlayerContent<'a>> for Publication<'a> {
    fn from(content: LoomPlayerContent<'a>) -> Self {
        Self {
            status: content.status.to_str(),
            rate: content.rate,
            track: content.track.to_str(),
            length: (content.length >= 0).then_some(content.length),
            title: content.title.to_str(),
            artists: content.artists.iter().map(|artist| artist.name.to_string()).collect(),
            artwork: "",
            next: content.next,
            previous: content.previous,
            seek: content.seek,
        }
    }
}

struct Player {
    connection: Connection,
    listener: Listener,
    shown: Content,
    cover: Option<Cover>,
    exported: bool,
    hold: Option<String>,
    holds: u32,
}

static PLAYER_STATE: Mutex<Option<Player>> = Mutex::new(None);
static CONNECTIONS: AtomicU32 = AtomicU32::new(0);

fn lock() -> MutexGuard<'static, Option<Player>> {
    PLAYER_STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn player<T>(connection: u32, f: impl FnOnce(&mut Player) -> T) -> Option<T> {
    lock().as_mut().filter(|p| p.listener.connection == connection).map(f)
}

impl Player {
    fn follow_sleep(&mut self) {
        if (self.exported && self.shown.status == "Playing") == self.hold.is_some() {
            return;
        }
        report(match self.hold.take() {
            Some(hold) => bus::tell(&self.connection, PORTAL, &hold, "org.freedesktop.portal.Request", "Close"),
            None => self.hold_sleep(),
        });
    }

    fn hold_sleep(&mut self) -> zbus::Result<()> {
        self.holds += 1;
        let token = format!("player{}", self.holds);
        let options = HashMap::from([("handle_token", Value::from(token.as_str())), ("reason", "Telegram".into())]);
        let message = Message::method_call(PORTAL_PATH, "Inhibit")?
            .destination(PORTAL)?
            .interface("org.freedesktop.portal.Inhibit")?
            .with_flags(Flags::NoReplyExpected)?
            .build(&("", SUSPEND, options))?;
        self.connection.send(&message)?;
        let sender = self.connection.unique_name().map(|name| name[1..].replace('.', "_")).unwrap_or_default();
        self.hold = Some(format!("{PORTAL_PATH}/request/{sender}/{token}"));
        Ok(())
    }
}

impl Listener {
    fn send(self, kind: Kind, value: i64, track: Option<&str>) {
        let track = track.and_then(|track| char_p::Box::try_from(track.to_owned()).ok());
        let track = track.as_ref().map(|track| track.as_ref().into());
        (self.event)(LoomPlayerEvent { kind, connection: self.connection, value, track });
    }

    fn shown<T: Default>(self, f: impl FnOnce(&Content) -> T) -> T {
        player(self.connection, |p| f(&p.shown)).unwrap_or_default()
    }
}

fn replace_str(dst: &mut String, src: &str) -> bool {
    if dst == src {
        return false;
    }
    dst.clear();
    dst.push_str(src);
    true
}

impl Content {
    fn metadata(&self) -> Fields {
        let mut fields = Fields::from([("mpris:trackid", Value::from(self.track.clone()))]);
        if let Some(length) = self.length {
            fields.insert("mpris:length", length.into());
        }
        if !self.title.is_empty() {
            fields.insert("xesam:title", self.title.clone().into());
        }
        if !self.artists.is_empty() {
            fields.insert("xesam:artist", self.artists.clone().into());
        }
        if !self.artwork.is_empty() {
            fields.insert("mpris:artUrl", self.artwork.clone().into());
        }
        fields
    }

    fn apply(&mut self, publication: Publication<'_>) -> Fields {
        let Publication {
            status,
            rate,
            track,
            length,
            title,
            artists,
            artwork,
            next,
            previous,
            seek,
        } = publication;
        let mut fields = Fields::new();
        if replace_str(&mut self.status, status) {
            fields.insert("PlaybackStatus", self.status.clone().into());
        }
        if rate.is_finite() && rate > 0.0 && self.rate != rate {
            self.rate = rate;
            fields.extend([
                ("Rate", rate.into()),
                ("MinimumRate", rate.min(1.0).into()),
                ("MaximumRate", rate.max(1.0).into()),
            ]);
        }
        let track_changed = if self.track.as_str() == track {
            false
        } else {
            let parsed = OwnedObjectPath::try_from(track)
                .unwrap_or_else(|_| ObjectPath::from_static_str_unchecked(NO_TRACK).into());
            let changed = parsed != self.track;
            self.track = parsed;
            changed
        };
        let length_changed = self.length != length;
        if length_changed {
            self.length = length;
        }
        let title_changed = replace_str(&mut self.title, title);
        let artists_changed = self.artists != artists;
        self.artists = artists;
        let artwork_changed = replace_str(&mut self.artwork, artwork);
        if track_changed || length_changed || title_changed || artists_changed || artwork_changed {
            fields.insert("Metadata", self.metadata().into());
        }
        for (name, field, value) in [
            ("CanGoNext", &mut self.next, next),
            ("CanGoPrevious", &mut self.previous, previous),
            ("CanSeek", &mut self.seek, seek),
        ] {
            if *field != value {
                *field = value;
                fields.insert(name, value.into());
            }
        }
        fields
    }

    #[cfg(test)]
    fn changes(&self, old: &Content) -> Fields {
        let mut updated = old.clone();
        updated.apply(Publication {
            status: &self.status,
            rate: self.rate,
            track: self.track.as_str(),
            length: self.length,
            title: &self.title,
            artists: self.artists.clone(),
            artwork: &self.artwork,
            next: self.next,
            previous: self.previous,
            seek: self.seek,
        })
    }
}

struct App;

#[interface(name = "org.mpris.MediaPlayer2")]
impl App {
    #[zbus(property)]
    fn can_quit(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn can_raise(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn identity(&self) -> &str {
        "Telegram"
    }

    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        Vec::new()
    }

    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        Vec::new()
    }

    fn raise(&self) {}

    fn quit(&self) {}
}

struct Controls(Listener);

#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl Controls {
    #[zbus(property)]
    fn playback_status(&self) -> String {
        self.0.shown(|c| c.status.clone())
    }

    #[zbus(property)]
    fn rate(&self) -> f64 {
        player(self.0.connection, |p| p.shown.rate).unwrap_or(1.0)
    }

    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        player(self.0.connection, |p| p.shown.rate.min(1.0)).unwrap_or(1.0)
    }

    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        player(self.0.connection, |p| p.shown.rate.max(1.0)).unwrap_or(1.0)
    }

    #[zbus(property)]
    fn metadata(&self) -> Fields {
        self.0.shown(Content::metadata)
    }

    #[zbus(property)]
    fn volume(&self) -> f64 {
        1.0
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        (self.0.position)(self.0.connection)
    }

    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        self.0.shown(|c| c.next)
    }

    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        self.0.shown(|c| c.previous)
    }

    #[zbus(property)]
    fn can_play(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_pause(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_seek(&self) -> bool {
        self.0.shown(|c| c.seek)
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn can_control(&self) -> bool {
        true
    }

    fn play(&self) {
        self.0.send(Kind::Play, 0, None);
    }

    fn pause(&self) {
        self.0.send(Kind::Pause, 0, None);
    }

    fn play_pause(&self) {
        self.0.send(Kind::PlayPause, 0, None);
    }

    fn stop(&self) {
        self.0.send(Kind::Stop, 0, None);
    }

    fn next(&self) {
        self.0.send(Kind::Next, 0, None);
    }

    fn previous(&self) {
        self.0.send(Kind::Previous, 0, None);
    }

    fn seek(&self, offset: i64) {
        self.0.send(Kind::Seek, offset, None);
    }

    fn set_position(&self, track: ObjectPath<'_>, position: i64) {
        self.0.send(Kind::SetPosition, position, Some(track.as_str()));
    }

    fn open_uri(&self, _uri: &str) -> fdo::Result<()> {
        Err(fdo::Error::NotSupported("OpenUri".into()))
    }
}

fn report(result: zbus::Result<()>) -> bool {
    result.inspect_err(|e| eprintln!("Loom player: {e}")).is_ok()
}

fn connect(connection: Connection, position: extern "C" fn(u32) -> i64, event: extern "C" fn(LoomPlayerEvent)) -> zbus::Result<u32> {
    let messages = MessageIterator::from(&connection);
    let listener = Listener { connection: CONNECTIONS.fetch_add(1, Ordering::Relaxed) + 1, position, event };
    *lock() = Some(Player { connection, listener, shown: Content::default(), cover: None, exported: false, hold: None, holds: 0 });
    let listen = move || {
        messages.take_while(Result::is_ok).for_each(drop);
        lock().take();
        listener.send(Kind::Lost, 0, None);
    };
    if let Err(error) = thread::Builder::new().name("loom-player".into()).spawn(listen) {
        lock().take();
        return Err(error.into());
    }
    Ok(listener.connection)
}

fn export(connection: &Connection, controls: Controls) -> zbus::Result<()> {
    connection.object_server().at(PATH, App)?;
    connection.object_server().at(PATH, controls)?;
    Ok(())
}

fn withdraw(connection: &Connection) -> zbus::Result<()> {
    connection.object_server().remove::<Controls, _>(PATH)?;
    connection.object_server().remove::<App, _>(PATH)?;
    Ok(())
}

fn name() -> String {
    format!("{NAME}.instance{}", std::process::id())
}

#[must_use]
fn publish(connection: u32, content: LoomPlayerContent<'_>) -> Option<Cover> {
    let artwork = content.artwork;
    let cover = artwork.fresh.then(|| Cover::new(&env::temp_dir(), artwork.width, artwork.height, &artwork.pixels));
    let (outdated, changed) = player(connection, |p| {
        let outdated = cover.and_then(|cover| mem::replace(&mut p.cover, cover));
        let artwork = p.cover.as_ref().map_or("", Cover::uri);
        let changes = p.shown.apply(Publication { artwork, ..content.into() });
        p.follow_sleep();
        (outdated, (p.exported && !changes.is_empty()).then(|| (p.connection.clone(), changes)))
    })?;
    if let Some((connection, changes)) = changed {
        report(connection.emit_signal(None::<&str>, PATH, "org.freedesktop.DBus.Properties", "PropertiesChanged", &(PLAYER, changes, Vec::<&str>::new())));
    }
    outdated
}

fn register(connection: u32) -> bool {
    let Some(fresh) = player(connection, |p| (!mem::replace(&mut p.exported, true)).then(|| (p.connection.clone(), Controls(p.listener)))) else {
        return false;
    };
    let Some((bus, controls)) = fresh else { return true };
    let registered = report(export(&bus, controls).and_then(|()| bus.request_name(name())));
    if registered {
        player(connection, Player::follow_sleep);
    } else {
        player(connection, |p| p.exported = false);
        report(withdraw(&bus));
        loom_player_withdraw(connection);
    }
    registered
}

#[ffi_export]
pub fn loom_player_connect(position: extern "C" fn(u32) -> i64, event: extern "C" fn(LoomPlayerEvent)) -> u32 {
    let current = lock().as_ref().map(|p| p.listener.connection);
    current.unwrap_or_else(|| bus::session().and_then(|connection| connect(connection, position, event)).unwrap_or(0))
}

#[ffi_export]
pub fn loom_player_export(connection: u32, content: LoomPlayerContent<'_>) -> bool {
    drop(publish(connection, content));
    register(connection)
}

#[ffi_export]
pub fn loom_player_update(connection: u32, content: LoomPlayerContent<'_>) -> bool {
    let exported = player(connection, |p| p.exported) == Some(true);
    if exported {
        drop(publish(connection, content));
    }
    exported
}

#[ffi_export]
pub fn loom_player_seeked(connection: u32, position: i64) {
    if let Some(Some(connection)) = player(connection, |p| p.exported.then(|| p.connection.clone())) {
        report(connection.emit_signal(None::<&str>, PATH, PLAYER, "Seeked", &(position,)));
    }
}

#[ffi_export]
pub fn loom_player_withdraw(connection: u32) {
    let withdrawn = player(connection, |p| {
        p.shown = Content::default();
        let exported = mem::take(&mut p.exported);
        p.follow_sleep();
        (p.cover.take(), exported.then(|| p.connection.clone()))
    });
    if let Some((_cover, Some(connection))) = withdrawn {
        report(connection.release_name(name()).map(drop));
        report(withdraw(&connection));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static ONE_PLAYER: Mutex<()> = Mutex::new(());
    static EVENTS: Mutex<Vec<(Kind, i64, bool)>> = Mutex::new(Vec::new());

    extern "C" fn record(event: LoomPlayerEvent) {
        EVENTS.lock().unwrap().push((event.kind, event.value, event.track.is_some()));
    }

    extern "C" fn position(connection: u32) -> i64 {
        12_000_000 + i64::from(connection)
    }

    fn content(status: &std::ffi::CStr) -> LoomPlayerContent<'_> {
        with_cover(status, false, 0, &[])
    }

    fn with_cover<'a>(status: &'a std::ffi::CStr, fresh: bool, side: u32, pixels: &'a [u8]) -> LoomPlayerContent<'a> {
        let artists: &[LoomPlayerArtist<'_>] = &[];
        LoomPlayerContent {
            status: status.into(), track: c"/track/1".into(), title: c"Song".into(), artists: artists.into(),
            artwork: LoomPlayerArtwork { fresh, width: side, height: side, pixels: pixels.into() },
            rate: 1.0, length: -1, next: false, previous: false, seek: false,
        }
    }

    fn song() -> Content {
        let track = OwnedObjectPath::try_from("/org/telegram/desktop/track/1").unwrap();
        Content { status: "Playing".into(), track, length: Some(60_000_000), title: "Песня".into(), artists: vec!["Artist".into()], next: true, ..Content::default() }
    }

    fn names(fields: Fields) -> Vec<&'static str> {
        let mut names: Vec<_> = fields.into_keys().collect();
        names.sort();
        names
    }

    #[test]
    fn only_changed_properties_are_announced() {
        assert!(names(song().changes(&song())).is_empty());
        assert_eq!(names(song().changes(&Content::default())), ["CanGoNext", "Metadata", "PlaybackStatus"]);
        assert_eq!(names(Content { rate: 2.0, ..song() }.changes(&song())), ["MaximumRate", "MinimumRate", "Rate"]);
        assert_eq!(names(Content { length: None, seek: true, ..song() }.changes(&song())), ["CanSeek", "Metadata"]);
    }

    #[test]
    fn metadata_leaves_out_what_is_unknown() {
        assert_eq!(names(song().metadata()), ["mpris:length", "mpris:trackid", "xesam:artist", "xesam:title"]);
        assert_eq!(names(Content::default().metadata()), ["mpris:trackid"]);
    }

    #[test]
    fn artwork_announces_only_metadata() {
        let first = Content { artwork: "file:///tmp/first%20cover.png".into(), ..song() };
        let second = Content { artwork: "file:///tmp/second.png".into(), ..song() };
        for (old, new) in [(&song(), &first), (&first, &second)] {
            let mut metadata = song().metadata();
            metadata.insert("mpris:artUrl", new.artwork.clone().into());
            assert_eq!(new.changes(old), Fields::from([("Metadata", metadata.into())]));
            assert!(new.changes(new).is_empty());
        }
        assert_eq!(song().changes(&second), Fields::from([("Metadata", song().metadata().into())]));
    }

    extern "C" fn ignored(_: LoomPlayerEvent) {}

    #[test]
    fn a_new_cover_is_announced_before_the_old_one_goes() {
        let _one = ONE_PLAYER.lock().unwrap();
        let (daemon, address) = bus::testing::daemon();
        let desktop = bus::testing::client(&address);
        let rule = zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal).member("PropertiesChanged").unwrap().build();
        let mut signals = MessageIterator::for_match_rule(rule, &desktop, None).unwrap();
        let mut announced = move || {
            let signal = signals.next().unwrap().unwrap();
            let body = signal.body();
            let (_, mut fields, _): (String, HashMap<String, zbus::zvariant::OwnedValue>, Vec<String>) = body.deserialize().unwrap();
            assert_eq!(fields.keys().collect::<Vec<_>>(), ["Metadata"]);
            let mut metadata = HashMap::<String, zbus::zvariant::OwnedValue>::try_from(fields.remove("Metadata").unwrap()).unwrap();
            metadata.remove("mpris:artUrl").map(|uri| std::path::PathBuf::from(String::try_from(uri).unwrap().strip_prefix("file://").unwrap()))
        };
        let connection = connect(bus::testing::client(&address), position, ignored).unwrap();
        let (red, blue) = ([255, 0, 0, 255], [0, 0, 255, 255]);
        assert!(loom_player_export(connection, content(c"Paused")));

        assert!(loom_player_update(connection, with_cover(c"Paused", true, 1, &red)));
        let first = announced().unwrap();
        assert!(first.is_file());
        assert!(loom_player_update(connection, content(c"Paused")));

        let outdated = publish(connection, with_cover(c"Paused", true, 1, &blue));
        let second = announced().unwrap();
        assert_ne!(first, second);
        assert!(first.is_file() && second.is_file());
        drop(outdated);
        assert!(!first.parent().unwrap().exists() && second.is_file());

        let outdated = publish(connection, with_cover(c"Paused", true, 0, &[]));
        assert_eq!(announced(), None);
        assert!(second.is_file());
        drop(outdated);
        assert!(!second.parent().unwrap().exists());

        assert!(loom_player_update(connection, with_cover(c"Paused", true, 1, &red)));
        let third = announced().unwrap();
        loom_player_withdraw(connection);
        assert!(!third.parent().unwrap().exists());

        assert!(loom_player_export(connection, content(c"Paused")));
        assert!(loom_player_update(connection, with_cover(c"Paused", true, 1, &blue)));
        let last = announced().unwrap();
        assert!(last.is_file());
        drop(daemon);
        let deadline = std::time::Instant::now() + bus::PATIENCE;
        while last.parent().unwrap().exists() && std::time::Instant::now() < deadline {
            thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!last.parent().unwrap().exists());
        assert!(!loom_player_update(connection, with_cover(c"Paused", true, 1, &red)));
    }

    #[test]
    fn the_computer_stays_awake_while_something_plays() {
        let _one = ONE_PLAYER.lock().unwrap();
        let (_daemon, address) = bus::testing::daemon();
        let desktop = bus::testing::client(&address);
        let calls = MessageIterator::from(&desktop);
        desktop.request_name(PORTAL).unwrap();
        let connection = connect(bus::testing::client(&address), position, ignored).unwrap();
        for status in [c"Playing", c"Playing", c"Paused", c"Paused", c"Playing"] {
            assert!(loom_player_export(connection, content(status)));
        }
        loom_player_withdraw(connection);
        let mut calls = calls.map(Result::unwrap).filter(|call| call.message_type() == zbus::message::Type::MethodCall);
        for token in ["player1", "player2"] {
            let (hold, end) = (calls.next().unwrap(), calls.next().unwrap());
            let sender = hold.header().sender().unwrap()[1..].replace('.', "_");
            assert_eq!(hold.header().path().unwrap().as_str(), PORTAL_PATH);
            let body = hold.body();
            let (window, flags, options): (&str, u32, HashMap<&str, Value<'_>>) = body.deserialize().unwrap();
            assert_eq!((window, flags, options["handle_token"].clone()), ("", SUSPEND, token.into()));
            assert_eq!(end.header().member().unwrap(), "Close");
            assert_eq!(end.header().path().unwrap().as_str(), format!("{PORTAL_PATH}/request/{sender}/{token}"));
        }
        lock().take();
        let controls = Controls(Listener { connection, position, event: ignored });
        assert_eq!(
            (
                controls.rate(),
                controls.minimum_rate(),
                controls.maximum_rate()
            ),
            (1.0, 1.0, 1.0)
        );
    }

    #[test]
    fn a_lost_connection_is_refused_and_leaves_the_newer_one_alone() {
        static LOST: Mutex<Vec<(u32, bool)>> = Mutex::new(Vec::new());
        extern "C" fn lost(event: LoomPlayerEvent) {
            assert_eq!(event.kind, Kind::Lost);
            LOST.lock().unwrap().push((event.connection, lock().is_none()));
        }
        let lose = |daemon: bus::testing::Running, count| {
            drop(daemon);
            let deadline = std::time::Instant::now() + bus::PATIENCE;
            while LOST.lock().unwrap().len() < count && std::time::Instant::now() < deadline {
                thread::sleep(std::time::Duration::from_millis(5));
            }
        };

        let _one = ONE_PLAYER.lock().unwrap();
        let (daemon, address) = bus::testing::daemon();
        let old = connect(bus::testing::client(&address), position, lost).unwrap();
        assert!(!loom_player_update(old, content(c"Playing")));
        assert_eq!(player(old, |p| p.shown.clone()), Some(Content::default()));
        assert!(loom_player_export(old, content(c"Playing")));
        lose(daemon, 1);
        assert!(!loom_player_export(old, content(c"Playing")));

        let (daemon, address) = bus::testing::daemon();
        let newer = connect(bus::testing::client(&address), position, lost).unwrap();
        assert_eq!(loom_player_connect(position, lost), newer);
        assert!(loom_player_export(newer, content(c"Paused")));
        for gone in [old, 0] {
            assert!(!loom_player_export(gone, content(c"Playing")) && !loom_player_update(gone, content(c"Playing")));
            loom_player_seeked(gone, 5);
            loom_player_withdraw(gone);
        }
        assert_eq!(player(newer, |p| (p.exported, p.shown.status.clone())), Some((true, "Paused".into())));
        assert!(loom_player_update(newer, content(c"Playing")));
        lose(daemon, 2);
        assert_eq!(*LOST.lock().unwrap(), [(old, true), (newer, true)]);
    }

    #[test]
    fn a_player_that_got_no_name_shows_nothing() {
        let _one = ONE_PLAYER.lock().unwrap();
        let (_daemon, address) = bus::testing::daemon();
        let other = bus::testing::client(&address);
        other.request_name_with_flags(name(), fdo::RequestNameFlags::DoNotQueue.into()).unwrap();
        let connection = connect(bus::testing::client(&address), position, ignored).unwrap();
        assert!(!loom_player_export(connection, content(c"Playing")));
        assert!(!loom_player_update(connection, content(c"Paused")));
        assert_eq!(player(connection, |p| (p.exported, p.hold.is_some(), p.shown.clone())), Some((false, false, Content::default())));
        other.release_name(name()).unwrap();
        assert!(loom_player_export(connection, content(c"Playing")));
        loom_player_withdraw(connection);
        lock().take();
    }

    #[test]
    fn requests_reach_the_app_with_their_values() {
        let controls = Controls(Listener { connection: 7, position, event: record });
        assert_eq!(controls.position(), 12_000_007);
        controls.play_pause();
        controls.seek(-5);
        controls.set_position(ObjectPath::try_from("/a").unwrap(), 7);
        assert!(controls.open_uri("file:///a").is_err());
        assert_eq!(*EVENTS.lock().unwrap(), [(Kind::PlayPause, 0, false), (Kind::Seek, -5, false), (Kind::SetPosition, 7, true)]);
    }

    #[test]
    fn apply_reuses_buffers_and_announces_only_changes() {
        let mut content = Content::default();
        content.status.reserve(32);
        content.title.reserve(32);
        let status_ptr = content.status.as_ptr();
        let title_ptr = content.title.as_ptr();
        let stopped = Publication {
            status: "Stopped",
            rate: 1.0,
            track: NO_TRACK,
            length: None,
            title: "",
            artists: Vec::new(),
            artwork: "",
            next: false,
            previous: false,
            seek: false,
        };
        assert!(content.apply(stopped).is_empty());
        assert_eq!(content.status.as_ptr(), status_ptr);
        assert_eq!(content.title.as_ptr(), title_ptr);
        let playing = |track| Publication {
            status: "Playing",
            rate: 1.0,
            track,
            length: Some(42),
            title: "Track",
            artists: vec!["Artist".into()],
            artwork: "",
            next: true,
            previous: false,
            seek: false,
        };
        let track = "/org/telegram/desktop/track/2";
        let changed = content.apply(playing(track));
        assert_eq!(names(changed), ["CanGoNext", "Metadata", "PlaybackStatus"]);
        assert_eq!(content.status.as_ptr(), status_ptr);
        assert_eq!(content.title.as_ptr(), title_ptr);
        assert!(content.apply(playing(track)).is_empty());
        assert!(content.apply(playing("invalid")).contains_key("Metadata"));
        assert_eq!(content.track.as_str(), NO_TRACK);
    }

    #[test]
    fn invalid_rates_are_ignored_and_keep_previous_rate() {
        let mut content = Content::default();
        assert_eq!(content.rate, 1.0);
        let publish = |content: &mut Content, rate| {
            content.apply(Publication {
                status: "Playing",
                rate,
                track: "/org/telegram/desktop/track/1",
                length: Some(60_000_000),
                title: "Track",
                artists: vec!["Artist".into()],
                artwork: "",
                next: false,
                previous: false,
                seek: false,
            })
        };
        assert!(!publish(&mut content, 1.5).is_empty());
        assert_eq!(content.rate, 1.5);
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0, 0.0, -0.0] {
            assert!(
                publish(&mut content, invalid).is_empty(),
                "rate {invalid:?}"
            );
            assert_eq!(content.rate, 1.5, "rate {invalid:?}");
            assert!(
                publish(&mut content, invalid).is_empty(),
                "repeat rate {invalid:?}"
            );
            assert_eq!(content.rate, 1.5, "repeat rate {invalid:?}");
        }
        assert_eq!(
            names(publish(&mut content, 0.5)),
            ["MaximumRate", "MinimumRate", "Rate"]
        );
        assert_eq!(content.rate, 0.5);
    }
}
