use super::{
    now_playing::{Artwork, LoomPlayerAvailable, LoomPlayerEvent, LoomPlayerEventKind as Kind, LoomPlayerItem, LoomPlayerKind, LoomPlayerState, NowPlaying},
    sounds::stream,
    toast_rules::Image,
    transport_rules::{Changes, Panel, Session, Track},
};
use image::ImageFormat;
use safer_ffi::prelude::*;
use std::{
    io::Cursor,
    sync::{
        OnceLock,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    Foundation::{TimeSpan, TypedEventHandler},
    Media::{
        MediaPlaybackStatus, MediaPlaybackType, Playback::MediaPlayer, PlaybackPositionChangeRequestedEventArgs, SystemMediaTransportControls,
        SystemMediaTransportControlsButton, SystemMediaTransportControlsButtonPressedEventArgs, SystemMediaTransportControlsTimelineProperties,
    },
    Storage::Streams::RandomAccessStreamReference,
    core::{HSTRING, Ref, Result},
};
use winsafe::{GetMessage, MSG};

const CONNECTION: u32 = 1;
const COVER_SIDE: u32 = 512;
const SOONEST: f64 = 0.1;

enum Work {
    Publish(NowPlaying, Option<Option<Artwork>>, Instant),
    Allow(LoomPlayerAvailable),
    Withdraw,
    Opened(SystemMediaTransportControls),
    Pressed(SystemMediaTransportControlsButton),
    Sought(i64),
}

static WORK: OnceLock<Sender<Work>> = OnceLock::new();

fn open(work: &Sender<Work>) -> Result<(MediaPlayer, SystemMediaTransportControls)> {
    let player = MediaPlayer::new()?;
    player.CommandManager()?.SetIsEnabled(false)?;
    let controls = player.SystemMediaTransportControls()?;
    controls.SetIsPlayEnabled(true)?;
    controls.SetIsPauseEnabled(true)?;
    controls.SetIsStopEnabled(true)?;
    let presses = work.clone();
    controls.ButtonPressed(&TypedEventHandler::new(move |_, pressed: Ref<SystemMediaTransportControlsButtonPressedEventArgs>| {
        let _ = presses.send(Work::Pressed(pressed.ok()?.Button()?));
        Ok(())
    }))?;
    let seeks = work.clone();
    controls.PlaybackPositionChangeRequested(&TypedEventHandler::new(move |_, requested: Ref<PlaybackPositionChangeRequestedEventArgs>| {
        let _ = seeks.send(Work::Sought(requested.ok()?.RequestedPlaybackPosition()?.Duration));
        Ok(())
    }))?;
    Ok((player, controls))
}

fn start(work: Sender<Work>) {
    let _ = thread::Builder::new().name("loom-transport".into()).spawn(move || {
        if let Ok((_player, controls)) = open(&work)
            && work.send(Work::Opened(controls)).is_ok()
        {
            while GetMessage(&mut MSG::default(), None, 0, 0) == Ok(true) {}
        }
    });
}

fn run(work: &Receiver<Work>, open: impl FnOnce(), tell: impl Fn(Kind, f64)) {
    let (mut session, mut controls, mut open, began) = (Session::new(), None, Some(open), Instant::now());
    loop {
        let first = match session.deadline() {
            Some(deadline) => work.recv_timeout(Duration::from_secs_f64((deadline - began.elapsed().as_secs_f64()).max(SOONEST))),
            None => work.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        if matches!(first, Err(RecvTimeoutError::Disconnected)) {
            return;
        }
        for next in first.into_iter().chain(work.try_iter()) {
            match next {
                Work::Publish(item, artwork, at) => {
                    session.publish(item, artwork, at.saturating_duration_since(began).as_secs_f64());
                    if let Some(open) = open.take() {
                        open();
                    }
                }
                Work::Allow(available) => session.set_available(available),
                Work::Withdraw => session.withdraw(),
                Work::Opened(opened) => controls = Some(Controls(opened)),
                Work::Pressed(button) => {
                    if let Some(kind) = session.press(button) {
                        tell(kind, 0.0);
                    }
                }
                Work::Sought(position) => {
                    if let Some(seconds) = session.seek(position) {
                        tell(Kind::Seek, seconds);
                    }
                }
            }
        }
        if let Some(controls) = &mut controls {
            session.sync(began.elapsed().as_secs_f64(), controls);
        }
    }
}

fn time(ticks: i64) -> TimeSpan {
    TimeSpan { Duration: ticks }
}

fn show(controls: &SystemMediaTransportControls, track: &Track, changes: Changes, cover: &[u8]) -> Result<()> {
    controls.SetIsEnabled(true)?;
    if changes.playback {
        controls.SetPlaybackStatus(match track.state {
            LoomPlayerState::Playing => MediaPlaybackStatus::Playing,
            LoomPlayerState::Paused => MediaPlaybackStatus::Paused,
            LoomPlayerState::Stopped => MediaPlaybackStatus::Stopped,
        })?;
        controls.SetPlaybackRate(track.rate)?;
    }
    if changes.display {
        let display = controls.DisplayUpdater()?;
        let (title, artist) = (HSTRING::from(track.title.as_str()), HSTRING::from(track.artist.as_str()));
        display.ClearAll()?;
        if track.kind == LoomPlayerKind::Video {
            display.SetType(MediaPlaybackType::Video)?;
            display.VideoProperties()?.SetTitle(&title)?;
            display.VideoProperties()?.SetSubtitle(&artist)?;
        } else {
            display.SetType(MediaPlaybackType::Music)?;
            display.MusicProperties()?.SetTitle(&title)?;
            display.MusicProperties()?.SetArtist(&artist)?;
        }
        if !cover.is_empty()
            && let Ok(cover) = stream(cover).and_then(|stream| RandomAccessStreamReference::CreateFromStream(&stream))
        {
            display.SetThumbnail(&cover)?;
        }
        display.Update()?;
    }
    if changes.buttons {
        controls.SetIsNextEnabled(track.next)?;
        controls.SetIsPreviousEnabled(track.previous)?;
    }
    if changes.timeline {
        let timeline = SystemMediaTransportControlsTimelineProperties::new()?;
        let (start, end) = track.seek_range();
        timeline.SetEndTime(time(track.end))?;
        timeline.SetMinSeekTime(time(start))?;
        timeline.SetMaxSeekTime(time(end))?;
        timeline.SetPosition(time(track.position))?;
        controls.UpdateTimelineProperties(&timeline)?;
    }
    Ok(())
}

fn png((width, height, premultiplied): &Artwork) -> Option<Vec<u8>> {
    let mut bytes = Cursor::new(Vec::new());
    let small = Image { width: *width, height: *height, premultiplied }.small(COVER_SIDE)?;
    small.write_to(&mut bytes, ImageFormat::Png).ok()?;
    Some(bytes.into_inner())
}

fn clear(controls: &SystemMediaTransportControls) -> Result<()> {
    controls.SetIsEnabled(false)?;
    controls.SetPlaybackStatus(MediaPlaybackStatus::Closed)?;
    let display = controls.DisplayUpdater()?;
    display.ClearAll()?;
    display.Update()
}

struct Controls(SystemMediaTransportControls);

impl Panel for Controls {
    fn show(&mut self, track: &Track, changes: Changes, artwork: Option<&Artwork>) -> bool {
        let shown = show(&self.0, track, changes, &artwork.and_then(png).unwrap_or_default()).is_ok();
        if !shown {
            self.clear();
        }
        shown
    }

    fn clear(&mut self) {
        let _ = clear(&self.0);
    }
}

fn send(connection: u32, work: Work) -> bool {
    WORK.get().filter(|_| connection == CONNECTION).is_some_and(|sender| sender.send(work).is_ok())
}

#[ffi_export]
pub fn loom_player_connect(event: extern "C" fn(LoomPlayerEvent)) -> u32 {
    WORK.get_or_init(|| {
        let (send, work) = channel();
        let opened = send.clone();
        let tell = move |kind, seconds| event(LoomPlayerEvent { kind, connection: CONNECTION, seconds });
        let _ = thread::Builder::new().name("loom-player-session".into()).spawn(move || run(&work, move || start(opened), tell));
        send
    });
    CONNECTION
}

#[ffi_export]
pub fn loom_player_publish<'a>(connection: u32, item: Option<&'a LoomPlayerItem<'a>>, available: Option<&'a LoomPlayerAvailable>) -> bool {
    let allowed = available.is_some_and(|available| send(connection, Work::Allow(*available)));
    let published = item.map(LoomPlayerItem::read).is_some_and(|(item, artwork)| send(connection, Work::Publish(item, artwork, Instant::now())));
    allowed || published
}

#[ffi_export]
pub fn loom_player_withdraw(connection: u32) {
    send(connection, Work::Withdraw);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::{now_playing::LoomPlayerArtwork, transport_rules};
    use std::{env, process::Command};
    use windows::{
        Graphics::Imaging::BitmapDecoder,
        Media::Control::{
            GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
            GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
        },
    };
    use winsafe::{EnumWindows, GetCurrentProcessId};

    const WAIT: Duration = Duration::from_secs(5);

    fn track(state: LoomPlayerState, kind: LoomPlayerKind) -> Track {
        struct Last(Option<Track>);
        impl Panel for Last {
            fn show(&mut self, track: &Track, _: Changes, _: Option<&Artwork>) -> bool {
                self.0 = Some(track.clone());
                true
            }

            fn clear(&mut self) {}
        }
        let (mut session, mut last) = (transport_rules::Session::new(), Last(None));
        session.set_available(LoomPlayerAvailable { next: true, previous: false, seek: true });
        let item = NowPlaying::new("Loom Проверка 🎵".into(), Some("Артист".into()), kind, state, 9.0, 1.0, 1.5, None, 0);
        session.publish(item, None, 0.0);
        session.sync(0.0, &mut last);
        last.0.unwrap()
    }

    fn opened(events: &Receiver<Work>) -> Option<SystemMediaTransportControls> {
        match events.recv_timeout(WAIT) {
            Ok(Work::Opened(controls)) => Some(controls),
            _ => None,
        }
    }

    fn pressed(events: &Receiver<Work>) -> SystemMediaTransportControlsButton {
        let Ok(Work::Pressed(button)) = events.recv_timeout(WAIT) else { panic!("no button") };
        button
    }

    #[test]
    fn the_controls_open_once_with_the_first_track() {
        let (send, work) = channel();
        let (say, heard) = channel();
        let opened = say.clone();
        let worker = thread::spawn(move || run(&work, move || opened.send((Kind::Lost, -1.0)).unwrap(), move |kind, seconds| say.send((kind, seconds)).unwrap()));
        send.send(Work::Allow(LoomPlayerAvailable { next: true, previous: true, seek: true })).unwrap();
        send.send(Work::Withdraw).unwrap();
        assert!(heard.recv_timeout(Duration::from_millis(200)).is_err());
        for _ in 0..2 {
            let item = NowPlaying::new("Song".into(), None, LoomPlayerKind::Audio, LoomPlayerState::Playing, 60.0, 0.0, 1.0, None, 0);
            send.send(Work::Publish(item, None, Instant::now())).unwrap();
        }
        send.send(Work::Pressed(SystemMediaTransportControlsButton::Next)).unwrap();
        send.send(Work::Sought(10)).unwrap();
        drop(send);
        worker.join().unwrap();
        assert_eq!(heard.try_iter().collect::<Vec<_>>(), [(Kind::Lost, -1.0)]);
    }

    #[test]
    fn a_large_cover_is_reduced_and_keeps_its_proportions() {
        let cover = png(&(1024, 256, [10, 20, 30, 255].repeat(1024 * 256))).unwrap();
        let cover = image::load_from_memory(&cover).unwrap().into_rgba8();
        assert_eq!(cover.dimensions(), (512, 128));
        assert!(cover.pixels().all(|pixel| pixel.0 == [10, 20, 30, 255]));
        assert_eq!(png(&(8, 8, Vec::new())), None);
    }

    #[test]
    fn an_item_is_read_as_it_was_sent() {
        let pixels = [1, 2, 3, 255];
        let mut item = LoomPlayerItem {
            title: "Песня".as_bytes().into(),
            artist: b"Artist".as_slice().into(),
            has_artist: true,
            kind: LoomPlayerKind::Video,
            state: LoomPlayerState::Paused,
            duration: 60.0,
            elapsed: 70.0,
            rate: 1.5,
            track_identity: b"".as_slice().into(),
            has_track_identity: false,
            artwork: LoomPlayerArtwork { fresh: true, width: 1, height: 1, pixels: pixels.as_slice().into() },
        };
        let whole = NowPlaying::new("Песня".into(), Some("Artist".into()), LoomPlayerKind::Video, LoomPlayerState::Paused, 60.0, 60.0, 1.5, None, 0);
        assert_eq!(item.read(), (whole.clone(), Some(Some((1, 1, pixels.to_vec())))));
        item.artwork.width = 0;
        assert_eq!(item.read().1, Some(None));
        item.artwork.fresh = false;
        item.has_artist = false;
        assert_eq!(item.read(), (NowPlaying { artist: None, ..whole }, None));
    }

    fn session(manager: &Manager, title: &str) -> Option<Session> {
        let shown = |session: &Session| session.TryGetMediaPropertiesAsync()?.join()?.Title();
        manager.GetSessions().unwrap().into_iter().find(|session| shown(session).is_ok_and(|shown| shown == title))
    }

    fn cover(session: &Session) -> Result<[u8; 3]> {
        let stream = session.TryGetMediaPropertiesAsync()?.join()?.Thumbnail()?.OpenReadAsync()?.join()?;
        let pixels = BitmapDecoder::CreateAsync(&stream)?.join()?.GetPixelDataAsync()?.join()?.DetachPixelData()?;
        Ok([pixels[2], pixels[1], pixels[0]])
    }

    #[track_caller]
    fn wait<T>(mut found: impl FnMut() -> Option<T>) -> T {
        for _ in 0..100 {
            if let Some(found) = found() {
                return found;
            }
            thread::sleep(WAIT / 100);
        }
        panic!("nothing changed")
    }

    #[test]
    fn the_windows_of_the_controls_answer() {
        const ALONE: &str = "LOOM_OPENS_CONTROLS";
        if env::var_os(ALONE).is_none() {
            let (_, test) = concat!(module_path!(), "::the_windows_of_the_controls_answer").split_once("::").unwrap();
            let status = Command::new(env::current_exe().unwrap()).args(["--exact", test]).env(ALONE, "1").status().unwrap();
            return assert!(status.success());
        }
        let (send, events) = channel();
        start(send);
        if opened(&events).is_none() {
            return;
        }
        let (send, answers) = channel();
        let mut asked = 0;
        let _ = EnumWindows(|window| {
            if window.GetWindowThreadProcessId().1 == GetCurrentProcessId() {
                let send = send.clone();
                thread::spawn(move || send.send(window.GetWindowText().is_ok()));
                asked += 1;
            }
            true
        });
        for _ in 0..asked {
            assert!(answers.recv_timeout(WAIT).is_ok());
        }
    }

    #[test]
    #[ignore = "shows a track in the media panel of the session"]
    fn the_panel_shows_the_track_and_sends_its_buttons() {
        let (send, events) = channel();
        start(send);
        let mut panel = Controls(opened(&events).unwrap());
        let title = "Loom Проверка 🎵";
        let playing = track(LoomPlayerState::Playing, LoomPlayerKind::Audio);
        let video = track(LoomPlayerState::Playing, LoomPlayerKind::Video);
        let display = Changes { display: true, ..Changes::default() };
        assert!(panel.show(&playing, Changes::ALL, None));

        let manager = Manager::RequestAsync().unwrap().join().unwrap();
        let shown = wait(|| session(&manager, title));
        wait(|| (shown.GetTimelineProperties().unwrap().EndTime().unwrap().Duration == 90_000_000).then_some(()));
        let (info, timeline) = (shown.GetPlaybackInfo().unwrap(), shown.GetTimelineProperties().unwrap());
        let buttons = info.Controls().unwrap();
        assert_eq!(info.PlaybackType().unwrap().Value().unwrap(), MediaPlaybackType::Music);
        assert_eq!(shown.TryGetMediaPropertiesAsync().unwrap().join().unwrap().Artist().unwrap(), "Артист");
        assert_eq!((info.PlaybackStatus().unwrap(), info.PlaybackRate().unwrap().Value().unwrap()), (Status::Playing, 1.5));
        assert_eq!((buttons.IsNextEnabled().unwrap(), buttons.IsPreviousEnabled().unwrap()), (true, false));
        let times = [timeline.Position(), timeline.MinSeekTime(), timeline.MaxSeekTime()].map(|time| time.unwrap().Duration);
        assert_eq!(times, [10_000_000, 0, 90_000_000]);

        assert!(cover(&shown).is_err());
        for (color, track) in [([255, 0, 0], &playing), ([0, 0, 255], &playing), ([0, 255, 0], &video)] {
            let [red, green, blue] = color;
            assert!(panel.show(track, display, Some(&(8, 8, [red, green, blue, 255].repeat(64)))));
            wait(|| (cover(&shown) == Ok(color)).then_some(()));
        }
        assert!(show(&panel.0, &playing, display, &[1, 2, 3]).is_ok());
        wait(|| (shown.GetPlaybackInfo().unwrap().PlaybackType().unwrap().Value().unwrap() == MediaPlaybackType::Music).then_some(()));
        assert!(panel.show(&playing, display, None));
        wait(|| shown.TryGetMediaPropertiesAsync().unwrap().join().unwrap().Thumbnail().is_err().then_some(()));

        shown.TryPauseAsync().unwrap().join().unwrap();
        assert_eq!(pressed(&events), SystemMediaTransportControlsButton::Pause);
        shown.TrySkipNextAsync().unwrap().join().unwrap();
        assert_eq!(pressed(&events), SystemMediaTransportControlsButton::Next);
        shown.TryChangePlaybackPositionAsync(5_000).unwrap().join().unwrap();
        assert!(matches!(events.recv_timeout(WAIT), Ok(Work::Sought(5_000))));

        assert!(panel.show(&track(LoomPlayerState::Paused, LoomPlayerKind::Audio), Changes { playback: true, ..Changes::default() }, None));
        wait(|| (shown.GetPlaybackInfo().unwrap().PlaybackStatus().unwrap() == Status::Paused).then_some(()));
        panel.clear();
        wait(|| session(&manager, title).is_none().then_some(()));
        assert!(panel.show(&video, Changes::ALL, None));
        let shown = wait(|| session(&manager, title));
        wait(|| (shown.GetPlaybackInfo().unwrap().PlaybackType().unwrap().Value().unwrap() == MediaPlaybackType::Video).then_some(()));
        assert_eq!(shown.TryGetMediaPropertiesAsync().unwrap().join().unwrap().Subtitle().unwrap(), "Артист");
        for _ in 0..20 {
            panel.clear();
            assert!(panel.show(&playing, Changes::ALL, None));
        }
        thread::sleep(WAIT / 10);
        let shown = wait(|| session(&manager, title));
        shown.TryPauseAsync().unwrap().join().unwrap();
        assert_eq!(pressed(&events), SystemMediaTransportControlsButton::Pause);
        panel.clear();
        wait(|| session(&manager, title).is_none().then_some(()));
    }
}
