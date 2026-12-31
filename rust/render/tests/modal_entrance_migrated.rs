#![forbid(unsafe_code)]
use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::{Trust, Value},
    session::{Event, Input, Session},
};

type Record = Vec<(String, Value)>;

const FRAME: [f64; 4] = [10., 20., 300., 180.];
const SOURCE: [f64; 4] = [4., 6., 60., 90.];
const STYLE: [&str; 9] = [
    "startAlpha",
    "fade",
    "dismiss",
    "lift",
    "liftTime",
    "expand",
    "resize",
    "startScale",
    "spring",
];

fn field(record: &Record, name: &str) -> Value {
    record
        .iter()
        .find(|(key, _)| key == name)
        .map_or(Value::Null, |(_, value)| *value)
}

struct Plan(Session<'static>);

impl Plan {
    fn new() -> Self {
        let options = Options {
            trust: loom_compiler::Trust::App,
            prelude: None,
            libraries: &Libraries::standard(),
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        let source = include_str!("../../compiler/plans/ModalLayout.loom");
        let bytes = loom_compiler::compile(source, &options)
            .unwrap()
            .document
            .encoded()
            .unwrap();
        Self(
            Session::open(
                decode(bytes.leak(), DecodeProfile::Bundled).unwrap(),
                Trust::App,
            )
            .unwrap(),
        )
    }

    fn record(&self, value: Value) -> Record {
        let Value::Record(record) = value else {
            panic!("not a record")
        };
        let (keys, fields) = self.0.values().record(record).unwrap();
        keys.iter()
            .map(|&key| self.0.values().string(key).unwrap().to_string())
            .zip(fields.iter().copied())
            .collect()
    }

    fn ask(&mut self, question: &str, arguments: &[Input<'_>]) -> Record {
        self.0.step(&[Event::Handler(question, arguments)]).unwrap();
        let document = self.0.document();
        let plan = document
            .slots
            .iter()
            .position(|slot| document.constants.string(slot.name) == Some("plan"))
            .unwrap();
        self.record(self.0.state()[plan])
    }

    fn numbers(&self, value: Value) -> Vec<f64> {
        let Value::List(list) = value else {
            return self.0.values().double(value).into_iter().collect();
        };
        self.0
            .values()
            .list(list)
            .unwrap()
            .iter()
            .map(|&number| self.0.values().double(number).unwrap())
            .collect()
    }

    fn steps(&self, plan: &Record, name: &str) -> Vec<Vec<f64>> {
        let Value::List(steps) = field(plan, name) else {
            panic!("no {name}")
        };
        let steps = self
            .0
            .values()
            .list(steps)
            .unwrap()
            .iter()
            .map(|&step| self.record(step));
        steps
            .map(|step| {
                let place =
                    ["duration", "source", "target"].map(|name| self.numbers(field(&step, name)));
                let ends = ["from", "to"].map(|name| self.numbers(field(&step, name)));
                if place[1].is_empty() {
                    [&place[..1], &ends].concat().concat()
                } else {
                    [&place[0][..], &place[1][..2], &place[2][..2]].concat()
                }
            })
            .collect()
    }
}

fn enters(kind: &str, full: bool, expected: &[&[f64]], backdrop: &[&[f64]]) {
    let mut plan = Plan::new();
    let metrics = plan.ask("metrics", &[]);
    let style = STYLE.map(|name| (name, Input::Double(plan.numbers(field(&metrics, name))[0])));
    let style = Input::Record(&style);
    let (source, target) = (SOURCE.map(Input::Double), FRAME.map(Input::Double));
    let source = if kind == "rect" {
        Input::List(&source)
    } else {
        Input::Null
    };
    let answer = plan.ask(
        "enterSheet",
        &[
            Input::Text(kind),
            Input::Bool(full),
            Input::Bool(true),
            Input::Bool(true),
            source,
            Input::List(&target),
            style,
        ],
    );
    let near = |shown: Vec<Vec<f64>>, expected: &[&[f64]]| {
        assert_eq!(shown.len(), expected.len(), "{kind} {full}");
        for (shown, expected) in shown
            .iter()
            .flatten()
            .zip(expected.iter().copied().flatten())
        {
            assert!(
                (shown - expected).abs() < 1e-12,
                "{kind} {full}: {shown} {expected}"
            );
        }
    };
    near(plan.steps(&answer, "body"), expected);
    near(plan.steps(&answer, "backdrop"), backdrop);
}

#[test]
fn a_sheet_lifts_grows_or_leaves_its_source() {
    let fade: &[f64] = &[0.25, 0.1, 1.];
    enters("bottom", false, &[fade, &[0.2, 10., 120., 10., 20.]], &[]);
    enters("scale", false, &[fade, &[0.35, 0.5, 1.]], &[]);
    enters(
        "rect",
        false,
        &[
            &[0.15, 0.1, 1.],
            &[0.3, 4., 6., 10., 20.],
            &[0.3, 0.2, 1.],
            &[0.3, 0.5, 1.],
        ],
        &[],
    );
    enters("none", false, &[fade], &[]);
    enters("alpha", false, &[], &[]);
    enters("background", false, &[], &[&[0.2, 0., 1.]]);
}

#[test]
fn a_full_screen_page_only_fades() {
    for kind in ["bottom", "scale", "rect", "none"] {
        enters(kind, true, &[&[0.25, 0.1, 1.]], &[]);
    }
    enters("alpha", true, &[], &[]);
    enters("background", true, &[], &[&[0.2, 0., 1.]]);
}

#[test]
fn a_modal_hears_keys_and_a_passive_one_only_escape() {
    let mut plan = Plan::new();
    let mut heard = |redirects, passive: bool| {
        let focus = if passive {
            Input::Null
        } else {
            Input::Bool(true)
        };
        let answer = plan.ask(
            "modalBindings",
            &[
                Input::Bool(true),
                Input::Bool(false),
                Input::Bool(redirects),
                Input::Bool(false),
                focus,
                Input::Bool(false),
            ],
        );
        ["preview", "escape", "enter", "pointer", "blocks"]
            .map(|name| field(&answer, name) == Value::Bool(true))
    };
    assert_eq!(heard(false, true), [true, true, false, false, false]);
    assert_eq!(heard(false, false), [false, true, true, false, true]);
    assert_eq!(heard(true, false), [false, true, true, true, true]);
}

#[test]
fn only_a_rising_animated_sheet_grows_from_a_picture() {
    let mut plan = Plan::new();
    for bits in 0..32 {
        let bit = |index: i32| bits & (1 << index) != 0;
        let kind = if bit(0) { "bottom" } else { "scale" };
        let mut ask = |source| {
            plan.ask(
                "modalPresentation",
                &[
                    Input::Text(kind),
                    Input::Bool(bit(1)),
                    Input::Bool(bit(4)),
                    Input::Bool(bit(2)),
                    Input::Bool(bit(3)),
                    Input::Bool(false),
                    Input::Null,
                    Input::Bool(source),
                    Input::Bool(false),
                    Input::Bool(false),
                    Input::Bool(false),
                ],
            )
        };
        let (grows, morphs) = (field(&ask(false), "snapshot"), field(&ask(true), "source"));
        assert_eq!(grows == Value::Bool(true), bits == 0b00011);
        assert_eq!(morphs == Value::Bool(true), bits & 0b11110 == 0b00010);
    }
}
