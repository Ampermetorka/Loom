#![allow(dead_code)]

use super::*;
use loom_runtime::{
    controls::{
        Point,
        actions::Tap,
        batch::{Input as Touch, TimedInput},
    },
    display::{
        Effect, Scene, Step,
        physics_plans::{Budget, BudgetInput},
    },
    host::{Kind, NamedBinding, Reply},
    identity::InstanceId,
    model::{Frame, Value},
    page::Scroll,
    session::Event::Handler,
    values::Values,
};

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Is {
    Null,
    Bool(bool),
    Int(i64),
    Double(f64),
    Text(String),
    List(Vec<Is>),
    Record(Vec<(String, Is)>),
}

impl Is {
    fn read(values: Values<'_>, value: Value) -> Self {
        match value {
            Value::Null => Self::Null,
            Value::Bool(b) => Self::Bool(b),
            Value::Int(i) => Self::Int(i),
            Value::Double(d) => Self::Double(d),
            Value::String(id) => Self::text(values.string(id).unwrap()),
            Value::List(list) => {
                Self::List(values.list(list).unwrap().iter().map(|&item| Self::read(values, item)).collect())
            }
            Value::Record(id) => {
                let (names, fields) = values.record(id).unwrap();
                let field = |(&name, &field)| (values.string(name).unwrap().to_owned(), Self::read(values, field));
                Self::Record(names.iter().zip(fields).map(field).collect())
            }
            Value::Spans(_) => panic!(),
        }
    }

    pub(super) fn text(text: &str) -> Self {
        Self::Text(text.to_owned())
    }

    pub(super) fn texts(items: &[&str]) -> Self {
        Self::List(items.iter().map(|text| Self::text(text)).collect())
    }

    fn items(&self) -> Vec<Input<'_>> {
        let Self::List(items) = self else { return Vec::new() };
        items.iter().map(|item| item.input(&[])).collect()
    }

    fn input<'a>(&'a self, items: &'a [Input<'a>]) -> Input<'a> {
        match self {
            Self::Null => Input::Null,
            Self::Bool(b) => Input::Bool(*b),
            Self::Int(i) => Input::Int(*i),
            Self::Double(d) => Input::Double(*d),
            Self::Text(text) => Input::Text(text),
            Self::List(_) => Input::List(items),
            Self::Record(_) => panic!(),
        }
    }

    pub(super) fn number(&self) -> f64 {
        match *self {
            Self::Int(i) => i as f64,
            Self::Double(d) => d,
            _ => panic!("{self:?} is not a number"),
        }
    }

    pub(super) fn list(&self) -> &[Is] {
        let Self::List(items) = self else { panic!("{self:?} is not a list") };
        items
    }

    pub(super) fn get(&self, name: &str) -> Option<&Is> {
        let Self::Record(fields) = self else { return None };
        fields.iter().find(|(key, _)| key == name).map(|(_, field)| field)
    }

    pub(super) fn field(&self, name: &str) -> &Is {
        self.get(name).unwrap_or_else(|| panic!("{self:?} has no {name}"))
    }
}

#[track_caller]
pub(super) fn close(found: f64, wanted: f64, accuracy: f64) {
    assert!((found - wanted).abs() <= accuracy, "{found} is not {wanted} within {accuracy}");
}

pub(super) struct Words;
impl AccessHost for Words {}
impl TextHost for Words {
    fn text(&mut self, item: TextItem<'_>, _: f64) -> TextAnswer {
        let width = 10. * item.text.chars().count() as f64;
        TextAnswer { size: Size { width, height: 16. }, reusable: true }
    }
    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

pub(super) struct Stage<H: TextHost + AccessHost = Words> {
    pub(super) page: Page<'static>,
    pub(super) surface: Surface,
    limits: Option<Budget>,
    pub(super) input: BudgetInput,
    host: H,
}

pub(super) fn binding<'a>(name: &'a str, kind: Kind, replies: &'static [Reply<'static>]) -> NamedBinding<'a, 'static> {
    NamedBinding { name, kind, access: Trust::Untrusted, min_arguments: 0, max_arguments: 3, replies }
}

pub(super) fn stage(source: &str, trust: Trust, width: f64, height: f64) -> Stage {
    Stage::open(source, trust, [width, height], None, Words)
}

impl<H: TextHost + AccessHost> Stage<H> {
    pub(super) fn open(source: &str, trust: Trust, size: [f64; 2], limits: Option<Budget>, host: H) -> Self {
        let sources = ["p2d.position", "p2d.angle", "p2d.positions"].map(|name| binding(name, Kind::Source, &[]));
        Self::start(&compile(source), trust, size, limits, host, &sources)
    }

    pub(super) fn start(
        page: &[u8],
        trust: Trust,
        size: [f64; 2],
        limits: Option<Budget>,
        mut host: H,
        bindings: &[NamedBinding<'_, 'static>],
    ) -> Self {
        let surface = Surface {
            app_active: true,
            renders_frames: true,
            now: 1.,
            ..super::surface(size[0], size[1])
        };
        let mut page = Page::open_owned(page, trust, &[], bindings, surface, &mut host).unwrap();
        page.activate_sources(surface, &mut host).unwrap();
        let mut stage = Self { page, surface, limits, input: super::input(0), host };
        stage.admit();
        stage.update();
        stage
    }

    fn admit(&mut self) {
        if self.limits.is_some() {
            self.page.set_physics_budget(self.limits, self.input);
        }
    }

    pub(super) fn step(&mut self, events: &[Event<'_>]) {
        self.page.step(events, &[], self.surface, &mut self.host).unwrap();
    }

    pub(super) fn update(&mut self) {
        self.surface.resources += 1;
        self.step(&[]);
    }

    pub(super) fn tick(&mut self, seconds: f64) {
        self.admit();
        let next = self.surface.now + seconds;
        if next.is_finite() && seconds > 0. {
            self.surface.now = next;
            self.step(&[]);
        }
    }

    pub(super) fn run(&mut self, frames: usize, hz: f64) {
        for _ in 0..frames {
            self.tick(1. / hz);
        }
    }

    pub(super) fn handle(&mut self, name: &str, arguments: &[Input<'_>]) {
        self.step(&[Handler(name, arguments)]);
        self.update();
    }

    pub(super) fn click(&mut self, name: &str) {
        self.input.actions += 1;
        self.admit();
        self.handle(name, &[]);
    }

    pub(super) fn set(&mut self, name: &str, value: Input<'_>) {
        let slot = self.slot(name);
        self.step(&[Event::Set(loom_runtime::model::SlotId(slot as u32), value)]);
    }

    fn slot(&self, name: &str) -> usize {
        let document = self.page.session().document();
        document.slots.iter().position(|slot| document.constants.string(slot.name) == Some(name)).unwrap()
    }

    pub(super) fn state(&self, name: &str) -> Is {
        let session = self.page.session();
        Is::read(session.values(), session.state()[self.slot(name)])
    }

    pub(super) fn act(&mut self, name: &str, arguments: &[Input<'_>]) {
        self.page.session().scene_call(name, arguments, true, |_, _| ()).unwrap();
        self.update();
    }

    pub(super) fn ask(&self, name: &str, arguments: &[Input<'_>]) -> Is {
        self.page.session().scene_call(name, arguments, false, Is::read).unwrap()
    }

    pub(super) fn body(&self, id: &str, field: &str) -> f64 {
        self.ask("p2d.body", &[Input::Text(id)]).field(field).number()
    }

    pub(super) fn place(&self, id: &str) -> [f64; 2] {
        ["x", "y"].map(|field| self.body(id, field))
    }

    pub(super) fn pointer(&mut self, phase: u32, point: [f64; 2]) -> bool {
        let Some((name, id, [x, y, vx, vy])) = self.page.physics_pointer(phase, point) else { return false };
        let [x, y, vx, vy] = [x, y, vx, vy].map(Input::Double);
        match name {
            "" => self.update(),
            "tap" => self.handle(name, &[x, y]),
            "drag" => self.handle(name, &[Input::Text(&id), x, y]),
            "drop" => self.handle(name, &[Input::Text(&id), x, y, vx, vy]),
            _ => panic!("{name}"),
        }
        true
    }

    pub(super) fn tap(&mut self, x: f64, y: f64) {
        let point = Point { x, y };
        for event in [Touch::Press { point }, Touch::Release { point, window_local: None, cancelled: false }] {
            let input = [TimedInput { time: self.surface.now, event }];
            self.page.step_inputs(&[], &input, self.surface, &mut self.host, |_, _, _| Tap::default()).unwrap();
        }
    }

    pub(super) fn scroll(&mut self, id: &str, distance: f64) {
        let instance = self.page.named_instance(id).unwrap();
        self.page.step(&[], &[Scroll { instance, distance }], self.surface, &mut self.host).unwrap();
    }

    pub(super) fn frame(&mut self, id: &str) -> Frame {
        let instance = self.page.named_instance(id).unwrap();
        self.page.unposed_frame(instance).unwrap()
    }

    pub(super) fn drawn(&self, id: &str) -> [f64; 2] {
        let instance = self.page.named_instance(id).unwrap();
        self.scene(|scene| {
            let mut moves: Vec<(u32, [f64; 6])> = Vec::new();
            for (at, command) in scene.commands.iter().enumerate() {
                moves.retain(|&(end, _)| at < end as usize);
                match command.step {
                    Step::Group { effect: Effect::Transform(t), end } => moves.push((end, [t.a, t.b, t.c, t.d, t.tx, t.ty])),
                    Step::Fill { shell, .. } if command.instance == instance => {
                        let middle = [shell.frame.x + shell.frame.width / 2., shell.frame.y + shell.frame.height / 2.];
                        return moves.iter().rev().fold(middle, |[x, y], (_, [a, b, c, d, tx, ty])| {
                            [a * x + c * y + tx, b * x + d * y + ty]
                        });
                    }
                    _ => {}
                }
            }
            panic!("{id} is not drawn")
        })
    }

    pub(super) fn bodies(&self) -> usize {
        self.scene(|scene| scene.physics_stats().unwrap().1)
    }

    pub(super) fn steps(&self) -> i64 {
        self.scene(|scene| scene.physics_stats().unwrap().2)
    }

    pub(super) fn running(&self) -> bool {
        self.usage().running
    }

    pub(super) fn scene<T>(&self, read: impl FnOnce(&Scene) -> T) -> T {
        read(self.page.snapshot().unwrap().display.drawing().unwrap())
    }

    pub(super) fn usage(&self) -> loom_runtime::display::physics_plans::Usage {
        self.scene(|scene| scene.physics_usage().unwrap())
    }

    pub(super) fn budget_run(&self) -> loom_runtime::display::physics_plans::RunStats {
        let game = self.usage().continuous;
        self.scene(|scene| scene.physics_run(game).unwrap())
    }

    pub(super) fn identity(&self, id: &str) -> Option<InstanceId> {
        let instance = self.page.named_instance(id)?;
        Some(self.page.session().instances()[instance as usize].identity)
    }

    pub(super) fn pose(&self, id: &str) -> Option<[f64; 4]> {
        let identity = self.identity(id)?;
        self.scene(|scene| scene.body_pose(identity))
    }

    pub(super) fn confetti(&self, id: &str) -> Option<(usize, Vec<u32>)> {
        let identity = self.identity(id)?;
        self.scene(|scene| scene.confetti(identity))
    }

    pub(super) fn attempt(&mut self, name: &str, arguments: &[Is], action: bool) {
        let lists: Vec<Vec<Input<'_>>> = arguments.iter().map(Is::items).collect();
        let inputs: Vec<_> = arguments.iter().zip(&lists).map(|(argument, items)| argument.input(items)).collect();
        let _ = self.page.session().scene_call(name, &inputs, action, |_, _| ());
        if action {
            self.update();
        }
    }
}
