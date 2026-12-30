use super::*;
use std::cell::RefCell;

const MEBIBYTE: usize = 1 << 20;

thread_local! {
    static OWN: RefCell<Option<Arc<Speaker>>> = const { RefCell::new(None) };
}

pub(crate) fn own() -> Option<Arc<Speaker>> {
    OWN.with_borrow(Clone::clone)
}

pub(crate) fn offline() -> Arc<Speaker> {
    let speaker = Speaker::new(None, None);
    OWN.set(Some(speaker.clone()));
    speaker
}

pub(crate) fn online() -> Arc<Speaker> {
    let card: MakeCard = |renderer| pulled::Pull::new(renderer.clone()).card();
    let speaker = Speaker::new(Some(Instant::now()), Some(card));
    OWN.set(Some(speaker.clone()));
    speaker
}

pub(crate) fn rest(speaker: &Speaker) {
    let mut state = speaker.lock();
    let now = state.engine.now();
    for later in [0., 5.] {
        state.engine.turn(now + later);
    }
    assert_eq!(state.engine.sources(&mut []), 0);
}

pub(crate) fn listen(speaker: &Speaker, seconds: f64) -> Vec<f32> {
    let frames = (seconds * loom_audio_mixer::SAMPLE_RATE) as usize;
    let mut samples = Vec::new();
    while samples.len() < frames * 2 {
        let mut state = speaker.lock();
        speaker.turn(&mut state.engine);
        samples.extend(state.engine.render(480.min(frames - samples.len() / 2)));
    }
    samples
}

pub(crate) fn render(speaker: &Speaker, seconds: f64) -> [f32; 2] {
    let samples = listen(speaker, seconds);
    let frames = samples.len() / 2;
    let level = |side: usize| {
        let samples = samples.iter().skip(side).step_by(2);
        (samples.map(|sample| sample * sample).sum::<f32>() / frames as f32).sqrt()
    };
    [level(0), level(1)]
}

pub(crate) fn settle(speaker: &Speaker) {
    let since = Instant::now();
    while !speaker.lock().builds.is_empty() {
        assert!(since.elapsed() < Duration::from_secs(60));
        thread::yield_now();
    }
}

fn silence(bytes: usize) -> Arc<Clip> {
    Arc::new(Clip::new(vec![0.; bytes / 4], 1, 48_000).unwrap())
}

fn key(scope: &str, name: &str) -> Key {
    (scope.to_owned(), name.to_owned())
}

fn waiter(room: u64) -> Waiter {
    Waiter { room, given: 0 }
}

fn kept(bank: &Bank, scope: &str, names: &[&str]) -> Vec<String> {
    let is_kept = |name: &&&str| {
        bank.entries
            .get(&key(scope, name))
            .is_some_and(|entry| entry.kept.is_some())
    };
    names
        .iter()
        .filter(is_kept)
        .map(|name| name.to_string())
        .collect()
}

#[test]
fn a_scope_keeps_its_sounds_while_a_page_holds_it() {
    let mut bank = Bank::default();
    let clip = silence(MEBIBYTE);
    bank.store(&key("gone", "a"), &clip);
    assert!(bank.clip(&key("gone", "a")).is_none());
    bank.hold("kept");
    bank.hold("kept");
    bank.store(&key("kept", "a"), &clip);
    bank.release("kept");
    assert!(bank.clip(&key("kept", "a")).is_some());
    bank.release("kept");
    assert!(bank.clip(&key("kept", "a")).is_none());
    assert_eq!(bank.bytes, 0);
}

#[test]
fn a_scope_leaves_without_touching_the_others() {
    let mut bank = Bank::default();
    let clip = silence(MEBIBYTE);
    bank.hold("room");
    for (scope, name) in [("room", "a"), ("room", "b"), (PROGRAM, "a"), (BUILTIN, "a")] {
        bank.store(&key(scope, name), &clip);
    }
    assert_eq!((bank.entries.len(), bank.bytes), (4, 4 * MEBIBYTE));
    bank.release("lobby");
    assert_eq!(bank.entries.len(), 4);
    bank.release("room");
    assert_eq!((bank.entries.len(), bank.bytes), (2, 2 * MEBIBYTE));
    bank.store(&key("room", "c"), &clip);
    assert_eq!(bank.entries.len(), 2);
}

#[test]
fn the_oldest_sounds_leave_first() {
    let mut bank = Bank::default();
    let mut store = |name: &str, mebibytes: usize| {
        bank.store(&key(PROGRAM, name), &silence(mebibytes * MEBIBYTE));
        let names = ["a", "b", "c", "d", "e", "huge"];
        (kept(&bank, PROGRAM, &names).concat(), bank.bytes / MEBIBYTE)
    };
    store("a", 8);
    store("b", 8);
    assert_eq!(store("c", 8), ("abc".into(), 24));
    assert_eq!(store("d", 8), ("bcd".into(), 24));
    assert_eq!(store("e", 9), ("de".into(), 17));
    assert_eq!(store("huge", 25), ("de".into(), 17));
}

#[test]
fn a_sound_that_plays_is_shared_after_it_left_the_bank() {
    let mut bank = Bank::default();
    let playing = silence(25 * MEBIBYTE);
    bank.store(&key(PROGRAM, "song"), &playing);
    assert!(Arc::ptr_eq(
        &bank.clip(&key(PROGRAM, "song")).unwrap(),
        &playing
    ));
    let seconds = |bank: &Bank| bank.entries[&key(PROGRAM, "song")].seconds;
    assert_eq!(seconds(&bank), playing.frames() as f64 / 48_000.);
    drop(playing);
    assert!(bank.clip(&key(PROGRAM, "song")).is_none());
    assert!(seconds(&bank) > 0.);
}

#[test]
fn a_sound_stored_twice_is_counted_once() {
    let mut bank = Bank::default();
    bank.store(&key(PROGRAM, "twice"), &silence(2 * MEBIBYTE));
    let newest = silence(MEBIBYTE);
    bank.store(&key(PROGRAM, "twice"), &newest);
    assert!(Arc::ptr_eq(
        &bank.clip(&key(PROGRAM, "twice")).unwrap(),
        &newest
    ));
    assert_eq!((bank.entries.len(), bank.bytes), (1, MEBIBYTE));
}

fn payload(frames: usize) -> Vec<u8> {
    let samples = vec![0.5; frames];
    loom_audio_payload::Payload {
        rate: 48_000,
        channels: 1,
        frames: frames as _,
        samples,
    }
    .encode()
    .unwrap()
}

fn expect(speaker: &Speaker, room: u64, key: &str, name: &str) {
    let sound = loom_audio_mixer::Sound {
        name: name.into(),
        key: key.into(),
        loops: true,
        ..Default::default()
    };
    speaker.with(room, |session| session.expect(sound));
}

#[test]
fn pages_that_want_one_sound_share_one_build() {
    let speaker = Speaker::new(None, None);
    let rooms = [speaker.open(), speaker.open()];
    let tickets = rooms.map(|room| {
        expect(&speaker, room, "k", "song");
        speaker
            .request(room, Some("shop"), "song", Limits::PLUGIN)
            .unwrap()
    });
    let bytes = payload(144_000);
    assert!(bytes.len() > AT_ONCE_BYTES);
    let state = speaker.lock();
    assert!(state.builds.is_empty());
    drop(state);
    assert!(tickets.iter().all(|&ticket| deliver(ticket, &bytes)));
    assert!(!deliver(tickets[0], &bytes));
    settle(&speaker);
    let is_playing = |room| speaker.with(room, |session| session.is_playing("k"));
    assert!(rooms.into_iter().all(is_playing));
    assert_eq!(speaker.lock().bank.entries.len(), 1);
    let late = speaker.open();
    expect(&speaker, late, "k", "song");
    assert_eq!(
        speaker.request(late, Some("shop"), "song", Limits::PLUGIN),
        None
    );
    assert!(is_playing(late));
    for room in [rooms[0], rooms[1], late] {
        speaker.close(room);
    }
    let state = speaker.lock();
    assert!(state.bank.entries.is_empty() && state.bank.holds.is_empty() && state.rooms.is_empty());
}

#[test]
fn a_damaged_file_is_not_asked_for_again() {
    let speaker = Speaker::new(None, None);
    let room = speaker.open();
    for (name, bytes) in [("broken", vec![1, 2, 3]), ("gone", vec![])] {
        expect(&speaker, room, name, name);
        let ticket = speaker.request(room, None, name, Limits::STANDARD).unwrap();
        assert_eq!(speaker.request(room, None, name, Limits::STANDARD), None);
        assert!(deliver(ticket, &bytes));
        assert!(speaker.is_missing(room, name));
        assert!(!speaker.with(room, |session| session.is_playing(name)));
    }
    assert!(speaker.lock().bank.entries.is_empty());
    assert!(!speaker.is_missing(speaker.open(), "broken"));
}

#[test]
fn a_file_that_is_missing_after_its_source_changed_is_late() {
    let speaker = Speaker::new(None, None);
    let rooms = [false, true].map(|is_changed| (speaker.open(), is_changed));
    for is_at_once in [false, true] {
        for (room, _) in rooms {
            let raw = Raw::File(vec![1, 2, 3], Limits::STANDARD);
            speaker.build(
                key(PROGRAM, "broken"),
                raw,
                speaker.waiter(room),
                is_at_once,
            );
        }
        for (room, is_changed) in rooms {
            speaker.watch(room, is_changed, true, true);
        }
        settle(&speaker);
        for (room, is_changed) in rooms {
            assert_eq!(speaker.is_missing(room, "broken"), !is_changed);
            assert_eq!(speaker.take_late(room).contains("broken"), is_changed);
            assert!(speaker.take_late(room).is_empty());
        }
    }
}

fn ask(speaker: &Arc<Speaker>, room: u64, scope: &str) -> Option<u64> {
    speaker.request(room, Some(scope), "tone", Limits::PLUGIN)
}

#[test]
fn a_source_that_changes_while_its_file_is_decoded_is_asked_again() {
    for frames in [4_800, 144_000] {
        for scope in ["shop", "market"] {
            let speaker = Speaker::new(None, None);
            let room = speaker.open();
            expect(&speaker, room, "k", "tone");
            let id = ask(&speaker, room, "shop").unwrap();
            let ticket = crate::find::<Ticket>(id).unwrap();
            assert!(speaker.accept(room, "tone", id));
            assert_eq!(ask(&speaker, room, "shop"), None);
            speaker.watch(room, true, true, true);
            speaker.receive(id, &ticket, &payload(frames));
            settle(&speaker);
            assert!(speaker.take_late(room).contains("tone"));
            assert_eq!(speaker.seconds(Some("shop"), "tone"), None);
            assert!(!speaker.with(room, |session| session.is_playing("k")));
            assert!(deliver(
                ask(&speaker, room, scope).unwrap(),
                &payload(9_600)
            ));
            assert!(speaker.with(room, |session| session.is_playing("k")));
            assert_eq!(speaker.seconds(Some(scope), "tone"), Some(0.2));
            assert!(!deliver(id, &payload(frames)));
        }
    }
}

#[test]
fn a_new_source_does_not_get_the_unfinished_file_of_the_old_one() {
    for scope in ["shop", "market"] {
        for is_old_first in [true, false] {
            let speaker = Speaker::new(None, None);
            let (worker, orders) = mpsc::channel();
            speaker.lock().worker = Some(worker);
            let [room, other] = [speaker.open(), speaker.open()];
            for room in [room, other] {
                expect(&speaker, room, "k", "tone");
            }
            let tickets = [room, other].map(|room| ask(&speaker, room, "shop").unwrap());
            assert!(tickets.map(|id| deliver(id, &payload(144_000))) == [true; 2]);
            speaker.watch(room, true, true, true);
            assert!(speaker.take_late(room).contains("tone"));
            let new = ask(&speaker, room, scope).unwrap();
            assert!(deliver(new, &payload(192_000)));
            let mut orders: Vec<Order> = orders.try_iter().collect();
            assert_eq!(orders.len(), 2);
            if !is_old_first {
                orders.reverse();
            }
            for (order, is_old) in orders.into_iter().zip([is_old_first, !is_old_first]) {
                let clip = order.raw.clip(&order.name);
                speaker.change(|state| state.complete(order.build, clip));
                let playing =
                    [room, other].map(|room| speaker.with(room, |session| session.is_playing("k")));
                let is_second = is_old != is_old_first;
                assert_eq!(playing, [is_second || !is_old, is_second || is_old]);
            }
            assert_eq!(speaker.seconds(Some(scope), "tone"), Some(4.));
            assert!(speaker.lock().builds.is_empty());
        }
    }
}

#[test]
fn a_file_longer_than_its_page_may_play_is_refused() {
    let speaker = Speaker::new(None, None);
    for (limits, seconds) in [(Limits::UNTRUSTED, 8), (Limits::PLUGIN, 60)] {
        for (extra, is_read) in [(0, true), (1, false)] {
            assert_eq!(
                read(&payload(seconds * 48_000 + extra), limits).is_some(),
                is_read
            );
        }
    }
    let room = speaker.open();
    expect(&speaker, room, "k", "long");
    let ticket = speaker
        .request(room, Some("shop"), "long", Limits::PLUGIN)
        .unwrap();
    assert!(deliver(ticket, &payload(61 * 48_000)));
    settle(&speaker);
    assert!(speaker.is_missing(room, "long"));
}

#[test]
fn a_page_that_closes_gives_up_its_questions() {
    let speaker = Speaker::new(None, None);
    let room = speaker.open();
    let ticket = speaker
        .request(room, Some("shop"), "song", Limits::PLUGIN)
        .unwrap();
    let big = speaker
        .request(room, Some("shop"), "big", Limits::PLUGIN)
        .unwrap();
    assert!(deliver(big, &payload(144_000)));
    speaker.close(room);
    settle(&speaker);
    assert!(!deliver(ticket, &payload(1)));
    let state = speaker.lock();
    assert!(state.bank.entries.is_empty() && state.rooms.is_empty());
}

#[test]
fn a_sound_that_is_ready_after_its_page_closed_is_not_kept() {
    for is_at_once in [false, true] {
        for (scope, name) in [(BUILTIN, "builtin:music1"), (PROGRAM, "song")] {
            let raw = || match scope {
                BUILTIN => Raw::Builtin,
                _ => Raw::File(payload(144_000), Limits::STANDARD),
            };
            let speaker = Speaker::new(None, None);
            let [closed, open] = [speaker.open(), speaker.open()];
            speaker.close(closed);
            speaker.build(key(scope, name), raw(), waiter(closed), is_at_once);
            settle(&speaker);
            assert!(speaker.lock().bank.entries.is_empty());
            speaker.build(key(scope, name), raw(), waiter(open), is_at_once);
            settle(&speaker);
            assert_eq!(speaker.lock().bank.entries.len(), 1);
            speaker.close(open);
            speaker.build(key(scope, name), raw(), waiter(open), is_at_once);
            settle(&speaker);
            let state = speaker.lock();
            assert!(state.rooms.is_empty() && state.bank.entries.is_empty());
            assert_eq!(state.bank.bytes, 0);
        }
    }
}

#[test]
fn a_farm_of_sounds_keeps_only_what_it_plays_and_a_small_bank() {
    let mut files = vec![("day".to_owned(), 2_880_000, 2, 48_000)];
    files.push(("dusk".to_owned(), 2_880_000, 2, 48_000));
    files.extend((0..11).map(|at| (format!("wind{at}"), 350_400, 1, 48_000)));
    files.extend((0..2).map(|at| (format!("thunder{at}"), 115_200, 1, 24_000)));
    files.extend((0..17).map(|at| (format!("step{at}"), 35_280, 1, 44_100)));
    let weigh = |names: &[&str]| {
        let named = files.iter().filter(|file| names.contains(&&*file.0));
        named.map(|file| file.1 * file.2 * 4).sum::<usize>()
    };
    let speaker = Speaker::new(None, None);
    let room = speaker.open();
    let clips = RefCell::new(Vec::<Weak<Clip>>::new());
    let load = |name: &str| {
        let ticket = speaker.request(room, Some("farm"), name, Limits::PLUGIN);
        if let Some(ticket) = ticket {
            let (_, frames, channels, rate) = files.iter().find(|file| file.0 == name).unwrap();
            let file = loom_audio_payload::Payload {
                rate: *rate,
                channels: *channels as _,
                frames: *frames as _,
                samples: vec![0.25; frames * channels],
            };
            assert!(deliver(ticket, &file.encode().unwrap()));
            settle(&speaker);
            let state = speaker.lock();
            let clip = state.bank.entries[&key("farm", name)].clip.clone();
            clips.borrow_mut().push(clip);
        }
    };
    let alive = || {
        let clips = clips.borrow();
        let clips = clips.iter().filter_map(Weak::upgrade);
        clips.map(|clip| size(&clip)).sum::<usize>()
    };
    let bank = || speaker.lock().bank.bytes;
    for (name, ..) in &files {
        load(name);
        assert!(bank() <= KEPT_BYTES);
        assert_eq!(alive(), bank());
    }
    let song = |name: &str, fade: f64| loom_audio_mixer::Song {
        name: name.into(),
        fade,
        volume: 1.,
        loops: true,
    };
    let mut playing = vec!["day"];
    speaker.with(room, |session| session.expect_song(song("day", 0.)));
    load("day");
    let winds = (0..6).map(|at| format!("wind{at}")).collect::<Vec<_>>();
    for wind in &winds {
        expect(&speaker, room, wind, wind);
        load(wind);
        playing.push(wind);
    }
    let steps = (0..8).map(|at| format!("step{at}")).collect::<Vec<_>>();
    for name in steps.iter().map(String::as_str).chain(["thunder0"]) {
        let sound = loom_audio_mixer::Sound {
            name: name.into(),
            ..Default::default()
        };
        speaker.with(room, |session| session.expect(sound));
        load(name);
        playing.push(name);
    }
    assert_eq!(speaker.with(room, |session| session.active_voices()), 15);
    assert!(render(&speaker, 0.5)[0] > 0.1);
    speaker.with(room, |session| session.expect_song(song("dusk", 2.)));
    load("dusk");
    playing.push("dusk");
    render(&speaker, 1.);
    assert!(alive() >= weigh(&["day", "dusk"]));
    assert!(alive() <= weigh(&playing) + KEPT_BYTES);
    render(&speaker, 2.);
    assert!(alive() <= weigh(&playing) - weigh(&["day"]) + KEPT_BYTES);
    speaker.close(room);
    render(&speaker, 0.5);
    assert_eq!((alive(), bank()), (0, 0));
}

#[test]
fn long_builtin_music_is_made_in_the_background() {
    let speaker = Speaker::new(None, None);
    let room = speaker.open();
    for name in ["builtin:music1", "builtin:coin"] {
        expect(&speaker, room, name, name);
        speaker.make_builtin(room, name);
    }
    assert!(speaker.with(room, |session| session.is_playing("builtin:coin")));
    settle(&speaker);
    assert!(speaker.with(room, |session| session.is_playing("builtin:music1")));
    assert!(!is_builtin("builtin:nothing") && !is_builtin("coin"));
}

#[test]
fn the_sound_goes_on_while_the_system_pulls_it() {
    let speaker = Speaker::current();
    let room = speaker.open();
    expect(&speaker, room, "k", "builtin:blip");
    let sound = loom_audio_mixer::Sound {
        name: "builtin:blip".into(),
        ..Default::default()
    };
    speaker.with(room, |session| session.expect(sound));
    speaker.make_builtin(room, "builtin:blip");
    assert_eq!(speaker.with(room, |session| session.active_voices()), 2);
    assert!(sources(&mut []) > 0);
    let (since, mut loudest) = (Instant::now(), 0f32);
    while speaker.with(room, |session| session.active_voices()) == 2 {
        assert!(since.elapsed() < Duration::from_secs(20));
        let mut block = [0.; 480];
        assert!(super::render(0, &mut block));
        loudest = block.iter().copied().fold(loudest, f32::max);
        thread::sleep(Duration::from_millis(5));
    }
    assert!(loudest > 0.1);
    assert!(speaker.with(room, |session| session.is_playing("k")));
    assert!(speaker.watch(room, false, true, true));
    assert!(speaker.watch(room, false, false, true));
    speaker.close(room);
    assert!(!speaker.watch(room, false, true, true));
}

#[test]
fn a_source_renders_only_while_it_is_pulled() {
    let mut pull = None;
    Engine::new(|renderer| {
        pull = Some(pulled::Pull::new(renderer.clone()));
        None
    });
    let pull = pull.unwrap();
    let card = pull.clone().card();
    assert!(!card.is_rendering() && !card.is_lane_rendering(1));
    assert!(pull.render(0, &mut [1.; 4]));
    assert!(!pull.render(2, &mut [1.; 4]));
    assert!(card.is_rendering() && card.is_lane_rendering(1));
    assert!(!card.is_lane_rendering(0) && !card.is_lane_rendering(usize::MAX - 1));
    assert!(!pull.render(usize::MAX, &mut [1.; 4]));
    thread::sleep(Duration::from_millis(300));
    assert!(!card.is_rendering() && !card.is_lane_rendering(1));
}
