#![forbid(unsafe_code)]
use loom_bridge::{find, loom_bridge_free, loom_page_observe, loom_page_open, with_page_snapshot};
use loom_compiler::{Options, libraries::Libraries};
use loom_render::scene_pictures::ScenePictures;
use loom_runtime::controls::{held_keys::REPEAT, input_keys::navigation};

fn string(bytes: &mut Vec<u8>, name: &str) {
    bytes.extend((name.len() as u32).to_le_bytes());
    bytes.extend(name.as_bytes());
}

fn integer(bytes: &mut Vec<u8>, value: i64) {
    bytes.push(3);
    bytes.extend(value.to_le_bytes());
}

fn release(name: &str, handlers: &[&str]) -> Vec<u8> {
    let mut bytes = vec![1];
    for &handler in handlers {
        string(&mut bytes, handler);
        let count = if handler == "key" { 2u32 } else { 1 };
        bytes.extend(count.to_le_bytes());
        bytes.push(5);
        string(&mut bytes, name);
        if count == 2 {
            bytes.push(1);
        }
    }
    bytes
}

struct Game {
    id: u64,
    _scenes: ScenePictures,
}
impl Drop for Game {
    fn drop(&mut self) {
        loom_bridge_free(self.id);
    }
}

impl Game {
    fn open(handlers: &str, physics: bool) -> Self {
        let body = if physics {
            r#"Physics(gravity: [0,900]) { Rect().frame(width: 10, height: 10).body(.platformer).id("hero") }.frame(width: 100, height: 100)"#
        } else {
            "Scene3D(shadows: false) { Mesh(.box) }.frame(width: 100, height: 100)"
        };
        Self::from_source(&format!("{handlers}\n{body}"))
    }
    fn from_source(source: &str) -> Self {
        let options = Options {
            trust: loom_compiler::Trust::App,
            prelude: None,
            libraries: &Libraries::standard(),
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        let bytes = loom_compiler::compile(source, &options)
            .unwrap()
            .document
            .encoded()
            .unwrap();
        let mut config = b"LPI1".to_vec();
        for count in [4u32, 8] {
            config.push(6);
            config.extend(count.to_le_bytes());
        }
        for n in [200, 200, 0, 1, 2, 0, 1, 1] {
            integer(&mut config, n);
        }
        for _ in 0..3 {
            config.extend([6, 0, 0, 0, 0]);
        }
        let page = loom_page_open(
            bytes.as_ptr(),
            bytes.len(),
            2,
            config.as_ptr(),
            config.len(),
        );
        assert_eq!(page.state, 0);
        let mut scenes = ScenePictures::default();
        with_page_snapshot(page.id, |snapshot| {
            scenes.prepare_frame(&snapshot, 1., true).unwrap()
        })
        .unwrap();
        Self {
            id: page.id,
            _scenes: scenes,
        }
    }
    fn ask(&self, key: &str, modifier: Option<u32>, pass: bool) -> Vec<u8> {
        let mut request = b"LPI1".to_vec();
        request.extend([6, if pass || modifier.is_some() { 3 } else { 2 }, 0, 0, 0]);
        for name in ["gameKey", key] {
            request.push(5);
            string(&mut request, name);
        }
        if let Some(flags) = modifier {
            integer(&mut request, flags.into());
        }
        if pass {
            request.push(1);
        }
        let answer = loom_page_observe(self.id, request.as_ptr(), request.len());
        assert_eq!(answer.state, 0);
        let result = find::<Vec<u8>>(answer.id).unwrap().to_vec();
        assert!(loom_bridge_free(answer.id));
        result
    }
    fn press(&self, name: &str) -> Vec<u8> {
        self.ask(name, Some(0), false)
    }
    fn repeat(&self, name: &str) -> Vec<u8> {
        self.ask(name, Some(REPEAT), false)
    }
    fn release(&self, name: &str) -> Vec<u8> {
        self.ask(name, None, false)
    }
    fn pass(&self, name: &str) {
        assert!(self.ask(name, None, true).is_empty());
    }
    fn held(&self) -> Vec<String> {
        with_page_snapshot(self.id, |page| {
            page.session.scene_keys().unwrap()[1]
                .names()
                .into_iter()
                .collect()
        })
        .unwrap()
    }
}
const BOTH: &str = "on key(code, down) {}\non keyUp(code) {}";

#[test]
fn the_scene_offers_a_press_once_and_releases_its_original_name() {
    let game = Game::open("on key(code, down) {}", false);
    assert_eq!(game.press("1"), [0, 1]);
    assert_eq!(game.press("a"), [0, 1]);
    for _ in 0..3 {
        assert_eq!(game.repeat("a"), [1, 0]);
    }
    assert_eq!(game.repeat("s"), [0, 0]);
    assert_eq!(game.held(), ["1", "a"]);
    assert_eq!(game.release("1"), release("1", &["key"]));
    assert_eq!(game.release("1"), [0]);
    assert_eq!(game.repeat("a"), [1, 0]);
    assert_eq!(game.release("a"), release("a", &["key"]));
    assert!(game.held().is_empty());
}

#[test]
fn passing_after_a_reentrant_release_does_not_restore_the_press() {
    let game = Game::open(BOTH, false);
    assert_eq!(game.press("a"), [0, 1]);
    assert_eq!(game.release("a"), release("a", &["key"]));
    game.pass("a");
    assert!(game.held().is_empty());
    assert_eq!(game.repeat("a"), [0, 0]);
    assert_eq!(game.release("a"), [0]);
}

#[test]
fn a_passed_escape_stays_held_until_release_without_an_event() {
    let game = Game::open(BOTH, false);
    assert_eq!(game.press("escape"), [0, 1]);
    game.pass("escape");
    assert_eq!(game.held(), ["escape"]);
    assert_eq!(game.repeat("escape"), [0, 0]);
    assert_eq!(game.release("escape"), [0]);
    assert!(game.held().is_empty());
    let driven = Game::open("", true);
    assert_eq!(driven.press("right"), [1, 0]);
    assert_eq!(driven.repeat("right"), [1, 0]);
    assert_eq!(driven.release("right"), [1]);
}

#[test]
fn release_obeys_the_handlers_arity_and_the_kind_of_game() {
    for (handlers, physics, events) in [
        ("on key(code) {}", false, vec![]),
        ("on key(code, down) {}", false, vec!["key"]),
        ("on keyUp(code) {}", true, vec!["keyUp"]),
        (BOTH, true, vec!["keyUp", "key"]),
        (BOTH, false, vec!["key"]),
    ] {
        let game = Game::open(handlers, physics);
        game.press("q");
        assert_eq!(
            game.release("q"),
            release("q", &events),
            "{handlers} {physics}"
        );
    }
    for handlers in ["", "on keyUp(code) {}"] {
        let game = Game::open(handlers, false);
        assert!(game.press("q").is_empty());
        assert_eq!(game.release("q"), [0]);
    }
}

#[test]
fn the_same_navigation_names_reach_both_kinds_of_game() {
    for (name, key) in [("tab", 48), ("a", 0), ("w", 13), ("s", 1)] {
        assert_eq!(loom_runtime::controls::input_keys::code(name), Some(key));
    }
    let scene = Game::open("on key(code, down) {}", false);
    let physics = Game::open("on key(code, down) {}", true);
    for (code, expected) in [
        (123, "left"),
        (124, "right"),
        (125, "down"),
        (126, "up"),
        (49, "space"),
        (36, "return"),
        (76, "return"),
        (53, "escape"),
        (51, "delete"),
    ] {
        let name = navigation(code).unwrap();
        assert_eq!(name, expected);
        for game in [&scene, &physics] {
            assert_eq!(game.press(name)[1], 1);
            assert_eq!(game.release(name), release(expected, &["key"]));
        }
    }
}

#[test]
fn mossling_accepts_the_scripted_moves_once_per_press() {
    let source = include_str!("../../../Tests/Fixtures/demos/games/mossling.loom");
    let (board, _scoreboard) = source.split_once("    VStack(").unwrap();
    let game = Game::from_source(&format!("{board}}}"));
    for key in [126, 126, 123, 126, 124, 126, 125, 126, 49] {
        let name = navigation(key).unwrap();
        assert_eq!(game.press(name), [0, 1]);
        assert_eq!(game.held(), [name]);
        assert_eq!(game.repeat(name), [1, 0]);
        assert_eq!(game.release(name), [1]);
        assert!(game.held().is_empty());
    }
}

#[test]
fn finishing_a_press_cannot_retake_a_code_released_by_its_handler() {
    use loom_runtime::controls::held_keys::HeldKeys;
    let mut keys = HeldKeys::default();
    keys.press(18, "1", true).unwrap();
    keys.press(0, "a", true).unwrap();
    assert_eq!(keys.names().into_iter().collect::<Vec<_>>(), ["1", "a"]);
    assert_eq!(keys.release(0).as_deref(), Some("a"));
    keys.set_taken(0, true);
    assert!(!keys.taken(0));
    assert_eq!(keys.code("a"), None);
    assert!(keys.taken(18));
    assert_eq!(keys.release(18).as_deref(), Some("1"));
    assert!(keys.release_all().is_empty());
}
