#![forbid(unsafe_code)]

#[path = "../recording/mod.rs"]
mod recording;

use loom_runtime::{
    access::AccessHost,
    controls::{
        Point,
        actions::Tap,
        batch::{Change, Input as Touch, TimedInput},
        wheel::Phase,
    },
    host::Effect,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::{SlotId, Trust},
    page::{Page, Surface},
    session::{Event as Call, Input},
};
use loom_tools::Value;
use recording::{Event, State, compile, number, quoted, replay, unexpected};

struct Host;

impl AccessHost for Host {}
impl TextHost for Host {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer {
            size: Size::default(),
            reusable: true,
        }
    }

    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

struct Player {
    page: Page<'static>,
    surface: Surface,
    pointer: Option<Point>,
    happened: Vec<String>,
}

impl Player {
    fn open(event: &Event) -> Self {
        let [width, height] = ["width", "height"].map(|side| event.number(side).unwrap());
        Self::new(event.list("loom"), Size { width, height }, event.at)
    }

    fn new(source: &[Value], viewport: Size, now: f64) -> Self {
        let surface = Surface {
            viewport,
            now,
            ..Surface::default()
        };
        let bytes = compile(source);
        let mut page =
            Page::open_owned(&bytes, Trust::App, &[], &[], surface, &mut Host).unwrap();
        page.set_keeps_tooltip(true);
        Self {
            page,
            surface,
            pointer: None,
            happened: Vec::new(),
        }
    }

    fn collect(&mut self) {
        let session = self.page.snapshot().unwrap().session;
        for effect in session.effects() {
            if let Effect::Emit { name, .. } = effect {
                let name = session.values().string(*name).unwrap();
                self.happened.push(name.to_owned());
            }
        }
    }

    fn step(&mut self, calls: &[Call<'_>]) {
        self.page
            .step(calls, &[], self.surface, &mut Host)
            .unwrap();
        self.collect();
    }

    fn touch(&mut self, events: &[Touch<'_>]) -> bool {
        let time = self.surface.now;
        let inputs: Vec<_> = events
            .iter()
            .map(|&event| TimedInput { time, event })
            .collect();
        let tap = |_, _, _| Tap::default();
        let (_, changes) = self
            .page
            .step_inputs(&[], &inputs, self.surface, &mut Host, tap)
            .unwrap();
        let moved = changes
            .iter()
            .any(|change| matches!(change, Change::Scroll { .. }));
        self.collect();
        moved
    }

    fn hover(&mut self, content_changed: bool) {
        let point = self.pointer.unwrap_or(Point { x: -1., y: -1. });
        self.touch(&[Touch::Hover {
            point,
            leave_local: None,
            content_changed,
        }]);
    }

    fn rest(&mut self, point: Point, now: f64) -> (Option<String>, f64) {
        self.surface.now = now;
        self.pointer = Some(point);
        self.hover(false);
        self.wake(now)
    }

    fn wake(&mut self, now: f64) -> (Option<String>, f64) {
        self.surface.now = now;
        self.step(&[]);
        let (is_moving, due) = self.page.motion_schedule();
        assert!(!is_moving);
        let tip = self.page.tooltip();
        (tip.map(|tip| tip.text.to_owned()), due)
    }

    fn play(&mut self, event: &Event) {
        let place = || Point {
            x: event.number("x").unwrap(),
            y: event.number("y").unwrap(),
        };
        let secondary = event.number("button") == Some(1.);
        let threshold = 3.;
        match event.kind.as_str() {
            "wait" => (),
            "move" => {
                self.pointer = Some(place());
                self.hover(false);
            }
            "drag" => {
                let point = place();
                self.pointer = Some(point);
                self.touch(&[
                    Touch::DragMove {
                        point,
                        threshold,
                        modifiers: 0,
                    },
                    Touch::MovePress { point, threshold },
                ]);
                self.hover(false);
            }
            "down" => {
                let point = place();
                self.pointer = Some(point);
                self.hover(false);
                if secondary {
                    let segments = None;
                    self.touch(&[Touch::ContextMenu { point, segments }]);
                } else {
                    let clicks = 1;
                    self.touch(&[
                        Touch::DragBegin { point },
                        Touch::ClickPress { point, clicks },
                    ]);
                }
            }
            "up" if secondary => (),
            "up" => {
                let point = place();
                self.touch(&[
                    Touch::DragEnd {
                        point,
                        threshold,
                        modifiers: 0,
                    },
                    Touch::Release {
                        point,
                        window_local: None,
                        cancelled: false,
                    },
                ]);
            }
            "wheel" => {
                let moved = self.touch(&[Touch::Wheel {
                    point: place(),
                    dx: 0.,
                    dy: event.number("dy").unwrap(),
                    phase: Phase::None,
                    momentum: Phase::None,
                    precise: true,
                    modifiers: 0,
                    inverted: false,
                }]);
                if moved {
                    self.hover(true);
                }
            }
            "leave" => {
                self.pointer = None;
                self.hover(false);
            }
            "key" => {
                self.touch(&[Touch::Key(event.text("key").unwrap())]);
            }
            "call" => self.step(&[Call::Handler(event.text("name").unwrap(), &[])]),
            "set" => {
                let slot = self.slot(event.text("state").unwrap());
                let value = match event.value("to").unwrap() {
                    Value::Bool(value) => Input::Bool(*value),
                    Value::Int(value) => Input::Int(*value),
                    value => Input::Text(value.as_str().unwrap()),
                };
                self.step(&[Call::Set(slot, value)]);
            }
            kind => panic!("an unknown kind of event: {kind}"),
        }
    }

    fn slot(&self, name: &str) -> SlotId {
        let session = self.page.snapshot().unwrap().session;
        let mut slots = session.document().slots.iter();
        let found = slots.position(|slot| session.values().string(slot.name).unwrap() == name);
        SlotId(found.unwrap() as u32)
    }

    fn state(&mut self) -> State {
        let tip = self.page.tooltip();
        let values = tip.map(|tip| {
            let at = format!("{} {}", number(tip.at.x), number(tip.at.y));
            [("tip".to_owned(), quoted(tip.text)), ("at".to_owned(), at)]
        });
        State {
            values: values.into_iter().flatten().collect(),
            happened: std::mem::take(&mut self.happened),
        }
    }
}

#[test]
fn a_tooltip_opens_and_closes_as_in_the_recording_of_swift() {
    let mut player = None;
    let result = replay("tooltips", |event| {
        if event.kind == "open" {
            player = Some(Player::open(event));
        }
        let player = player.as_mut().unwrap();
        player.surface.now = event.at;
        player.step(&[]);
        if event.kind != "open" {
            player.play(event);
            player.step(&[]);
        }
        player.state()
    });
    println!("{} sequences, {} states", result.sequences, result.states);
    let unexpected = unexpected("tooltips", &result.differences, "");
    assert!(unexpected.is_empty(), "{}", unexpected.join("\n\n"));
}

#[test]
fn a_page_wakes_up_when_its_tooltip_opens_and_when_it_closes() {
    let source = [Value::from("Rect().frame(width: 100, height: 100).tooltip(\"Tip\")")];
    let (width, height) = (100., 100.);
    let point = Point { x: 20., y: 20. };
    let mut player = Player::new(&source, Size { width, height }, 0.);
    let tip = || Some("Tip".to_owned());
    assert_eq!(player.wake(1.), (None, f64::INFINITY));
    assert_eq!(player.rest(point, 2.), (None, 3.));
    assert_eq!(player.wake(2.5), (None, 3.));
    assert_eq!(player.wake(3.), (tip(), 13.));
    assert_eq!(player.wake(13.), (None, f64::INFINITY));

    player.page.set_keeps_tooltip(false);
    assert_eq!(player.rest(point, 14.), (None, f64::INFINITY));
    assert_eq!(player.wake(16.), (None, f64::INFINITY));
}
