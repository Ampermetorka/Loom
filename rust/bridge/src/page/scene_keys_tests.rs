use super::{pointer_tests::Pointer, scene_keys::named};
use loom_render::scene_pictures::ScenePictures;
use loom_runtime::session::{Event, Input};

struct Game(Pointer, ScenePictures);

impl Game {
    fn open(hero: &str, handler: &str) -> Self {
        let mut view = Pointer::open(&format!(
            r#"
import p2d
import g3d
state flat = ""
state deep = ""
on check() {{ flat = join(p2d.keys(), " "); deep = join(g3d.keys(), " ") }}
{handler}
VStack {{
    Physics(gravity: [0, 900]) {{
        Rect().frame(width: 10, height: 10).body(.platformer, keys: {hero}).id("hero")
    }}.frame(width: 100, height: 100)
    Scene3D(shadows: false) {{ Mesh(.box) }}.frame(width: 64, height: 64)
}}
"#
        ));
        view.send(&[]);
        let mut scenes = ScenePictures::default();
        scenes.prepare_frame(&view.page.snapshot().unwrap(), 1., true).unwrap();
        Self(view, scenes)
    }

    fn ask(&mut self, args: &[Input<'_>]) -> Vec<u8> {
        named(self.0.page.snapshot().unwrap(), args).unwrap()
    }

    fn held(&mut self) -> [String; 2] {
        let surface = self.0.surface;
        self.0.page.step(&[Event::Handler("check", &[])], &[], surface, &mut super::pointer_tests::Host).unwrap();
        self.1.prepare_frame(&self.0.page.snapshot().unwrap(), 1., true).unwrap();
        let state = self.0.state();
        [state[0].clone(), state[1].clone()]
    }
}

#[test]
fn a_key_that_the_2d_game_leaves_reaches_the_3d_scene() {
    use Input::{Bool, Int, Text};
    let mut game = Game::open("false", "");
    assert!(game.ask(&[Text("right"), Int(0)]).is_empty());
    assert_eq!(game.held(), ["right", "right"]);
    game.ask(&[Text("right")]);
    assert_eq!(game.held(), ["", ""]);

    let mut game = Game::open("true", "");
    assert_eq!(game.ask(&[Text("right"), Int(0)]), [1, 0]);
    assert_eq!(game.held(), ["right", ""]);

    let mut game = Game::open("false", "on key(name) { }");
    for name in ["up", "right"] {
        assert_eq!(game.ask(&[Text(name), Int(0)]), [0, 1]);
    }
    assert_eq!(game.held(), ["right up", ""]);
    game.ask(&[Text("right"), Bool(false)]);
    assert_eq!(game.held(), ["right up", "right"]);
    assert_eq!(game.ask(&[Text("right")]), [0]);
    assert_eq!(game.held(), ["up", ""]);
}
