#![forbid(unsafe_code)]
use std::sync::LazyLock;

use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::{SlotId, Trust, Value},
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
    fn compile() -> Vec<u8> {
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
        loom_compiler::compile(source, &options)
            .unwrap()
            .document
            .encoded()
            .unwrap()
    }

    fn new() -> Self {
        static BYTES: LazyLock<Vec<u8>> = LazyLock::new(Plan::compile);
        Self(
            Session::open(
                decode(&BYTES, DecodeProfile::Bundled).unwrap(),
                Trust::App,
            )
            .unwrap(),
        )
    }

    fn install(&mut self, tokens: &[(&str, Input<'_>)]) {
        let slot = SlotId(self.slot("tokens") as u32);
        self.0
            .step(&[Event::Set(slot, Input::Record(tokens))])
            .unwrap();
    }

    fn slot(&self, name: &str) -> usize {
        let document = self.0.document();
        document
            .slots
            .iter()
            .position(|slot| document.constants.string(slot.name) == Some(name))
            .unwrap()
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
        self.record(self.0.state()[self.slot("plan")])
    }

    fn word(&self, plan: &Record, name: &str) -> String {
        self.0.values().text(field(plan, name)).unwrap()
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

fn chosen(answer: &Record) -> Vec<&str> {
    let mut chosen: Vec<&str> = answer
        .iter()
        .filter(|(_, value)| *value == Value::Bool(true))
        .map(|(name, _)| name.as_str())
        .collect();
    chosen.sort_unstable();
    chosen
}

#[test]
fn a_dimmed_background_fades_in_without_the_ordinary_entrance() {
    let mut plan = Plan::new();
    let window = [0., 0., 500., 300.].map(Input::Double);
    let mut shown = |full, blur| {
        let style = [("resize", Input::Double(0.2))];
        let answer = plan.ask(
            "enterSheet",
            &[
                Input::Text("background"),
                Input::Bool(full),
                Input::Bool(false),
                Input::Bool(blur),
                Input::Null,
                Input::List(&window),
                Input::Record(&style),
            ],
        );
        assert!(plan.steps(&answer, "body").is_empty());
        plan.steps(&answer, "backdrop")
    };
    assert_eq!(shown(true, true), [vec![0.2, 0., 1.]]);
    assert!(shown(true, false).is_empty());
    assert!(shown(false, true).is_empty());
}

#[test]
fn a_sheet_leaves_towards_its_source_and_an_empty_one_keeps_its_scale() {
    let mut plan = Plan::new();
    let mut leaves = |from: [f64; 4], to: [f64; 4]| {
        let (from, to) = (from.map(Input::Double), to.map(Input::Double));
        let style = [("dismiss", Input::Double(0.25))];
        let answer = plan.ask(
            "exitSheet",
            &[Input::List(&from), Input::List(&to), Input::Record(&style)],
        );
        plan.steps(&answer, "body")
    };
    assert_eq!(
        leaves(FRAME, [0., 0., 60., 90.]),
        [
            vec![0.25, 10., 20., 0., 0.],
            vec![0.25, 1., 0.2],
            vec![0.25, 1., 0.5]
        ]
    );
    assert_eq!(
        leaves([0.; 4], [1., 1., 90., 90.])[1..],
        [vec![0.25, 1., 1.], vec![0.25, 1., 1.]]
    );
}

#[test]
fn a_passive_preview_keeps_only_escape_and_every_other_sheet_blocks_the_window() {
    let mut plan = Plan::new();
    let mut heard = |handles, all, redirects, overlay, focus: Option<bool>, below| {
        let focus = focus.map_or(Input::Null, Input::Bool);
        let answer = plan.ask(
            "modalBindings",
            &[
                Input::Bool(handles),
                Input::Bool(all),
                Input::Bool(redirects),
                Input::Bool(overlay),
                focus,
                Input::Bool(below),
            ],
        );
        chosen(&answer).join(" ")
    };
    let sheet = "blocks enter escape responder";
    assert_eq!(heard(true, false, false, true, Some(true), false), sheet);
    assert_eq!(heard(true, false, false, false, None, true), sheet);
    assert_eq!(
        heard(true, true, false, false, None, false),
        "any blocks enter escape responder"
    );
    assert_eq!(
        heard(true, false, false, false, None, false),
        "escape preview"
    );
    assert_eq!(
        heard(false, true, true, true, Some(true), false),
        "pointer"
    );
}

#[derive(Clone, Copy)]
struct Press {
    handles: bool,
    redirects: bool,
    closing: bool,
    closable: bool,
    accepts: bool,
    cancels: bool,
    loading: bool,
}

const PRESS: Press = Press {
    handles: true,
    redirects: false,
    closing: false,
    closable: true,
    accepts: false,
    cancels: false,
    loading: false,
};

#[test]
fn input_asks_the_page_first_and_a_busy_or_closing_sheet_ignores_it() {
    let mut plan = Plan::new();
    let mut routed = |event, press: Press| {
        let footer = [("loading", Input::Bool(true))];
        let footer = if press.loading {
            Input::Record(&footer)
        } else {
            Input::Null
        };
        let answer = plan.ask(
            "modalInput",
            &[
                Input::Text(event),
                Input::Bool(press.handles),
                Input::Bool(press.redirects),
                Input::Bool(press.closing),
                Input::Bool(press.closable),
                Input::Bool(press.accepts),
                Input::Bool(press.cancels),
                footer,
            ],
        );
        let consumed = field(&answer, "consume") == Value::Bool(true);
        (plan.word(&answer, "action"), consumed)
    };
    let mut goes = |event, press, action: &str, consumed| {
        assert_eq!(routed(event, press), (action.to_string(), consumed));
    };
    let busy = Press {
        accepts: true,
        loading: true,
        ..PRESS
    };
    goes("enter", busy, "ignore", true);
    goes("accept", busy, "ignore", true);
    goes("escape", busy, "askEscape", true);
    goes("escape", PRESS, "askEscape", true);
    goes("enter", PRESS, "askReturn", false);
    let fixed = Press {
        closable: false,
        ..PRESS
    };
    for event in ["rejected", "defaultBackground"] {
        goes(event, PRESS, "close", false);
        goes(event, fixed, "ignore", false);
    }
    let through = Press {
        redirects: true,
        ..PRESS
    };
    goes("background", PRESS, "background", false);
    goes("background", through, "ignore", false);
    let deaf = Press {
        handles: false,
        closable: false,
        ..through
    };
    for event in ["pointer", "any"] {
        goes(event, deaf, "close", false);
        goes(event, PRESS, "ignore", false);
    }
    let answers = Press {
        accepts: true,
        cancels: true,
        ..PRESS
    };
    for event in ["accept", "cancel"] {
        goes(event, answers, event, false);
        goes(event, PRESS, "close", false);
    }
    let closing = Press {
        closing: true,
        ..PRESS
    };
    goes("background", closing, "ignore", false);
    goes("escape", closing, "ignore", true);
}

#[test]
fn metrics_follow_the_installed_tokens() {
    let mut plan = Plan::new();
    let number = |plan: &Plan, answer: &Record, name: &str| plan.numbers(field(answer, name));
    let plain = plan.ask("metrics", &[]);
    assert_eq!(number(&plan, &plain, "morphCorner"), [10.]);
    assert_eq!(number(&plan, &plain, "resize"), [0.2]);
    assert_eq!(plan.word(&plain, "resizeCurve"), "easeOut");
    assert_eq!(number(&plan, &plain, "smallest"), [2.]);
    plan.install(&[
        ("modalMorphCornerRadius", Input::Int(8)),
        ("modalResize", Input::Int(300)),
    ]);
    let styled = plan.ask("metrics", &[]);
    assert_eq!(number(&plan, &styled, "morphCorner"), [8.]);
    assert_eq!(number(&plan, &styled, "resize"), [0.3]);
    assert_eq!(number(&plan, &styled, "dismiss"), [0.25]);
}

#[test]
fn a_root_keeps_to_the_window_inset_and_a_page_below_is_centred() {
    let mut plan = Plan::new();
    let window = [3., 4., 500., 340.].map(Input::Double);
    let page = [0., 0., 120., 60.].map(Input::Double);
    for (full, initial) in [(true, [3., 4., 500., 340.]), (false, [0., 0., 120., 60.])] {
        let answer = plan.ask(
            "modalRoot",
            &[
                Input::List(&window),
                Input::Double(12.),
                Input::Bool(full),
                Input::List(&page),
            ],
        );
        assert_eq!(
            plan.numbers(field(&answer, "rect")),
            [15., 16., 476., 316.]
        );
        assert_eq!(plan.numbers(field(&answer, "initial")), initial);
        assert_eq!(plan.numbers(field(&answer, "corner")), [12.]);
    }
    let parent = [0., 0., 501., 341.].map(Input::Double);
    let answer = plan.ask(
        "modalStandalone",
        &[Input::List(&parent), Input::List(&page)],
    );
    assert_eq!(
        plan.numbers(field(&answer, "rect")),
        [191., 141., 120., 60.]
    );
}

#[derive(Clone, Copy, Default)]
struct Sheet {
    reduced: bool,
    full: bool,
    below: bool,
    overlay: bool,
    layer: bool,
    source: bool,
    region: bool,
    dynamic: bool,
    placed: bool,
}

fn presented(plan: &mut Plan, kind: &str, sheet: Sheet) -> Record {
    let layer = if sheet.layer {
        Input::Double(200.)
    } else {
        Input::Null
    };
    plan.ask(
        "modalPresentation",
        &[
            Input::Text(kind),
            Input::Bool(true),
            Input::Bool(sheet.reduced),
            Input::Bool(sheet.full),
            Input::Bool(sheet.below),
            Input::Bool(sheet.overlay),
            layer,
            Input::Bool(sheet.source),
            Input::Bool(sheet.region),
            Input::Bool(sheet.dynamic),
            Input::Bool(sheet.placed),
        ],
    )
}

#[test]
fn a_layer_fade_wins_over_growing_from_a_control() {
    let mut plan = Plan::new();
    let both = Sheet {
        layer: true,
        source: true,
        region: true,
        ..Sheet::default()
    };
    for kind in ["bottom", "alpha", "scale"] {
        let answer = presented(&mut plan, kind, both);
        assert_eq!(plan.numbers(field(&answer, "layer")), [0.2]);
        assert!(chosen(&answer).is_empty());
    }
    let answer = presented(&mut plan, "rect", both);
    assert_eq!(field(&answer, "layer"), Value::Null);
    assert_eq!(chosen(&answer), ["ordinary", "region", "source"]);
    let calm = Sheet {
        reduced: true,
        source: true,
        ..Sheet::default()
    };
    assert!(chosen(&presented(&mut plan, "bottom", calm)).is_empty());
}

#[test]
fn a_page_below_the_sheet_stands_alone_and_does_not_grow() {
    let mut plan = Plan::new();
    let below = Sheet {
        below: true,
        layer: true,
        source: true,
        ..Sheet::default()
    };
    for (overlay, place) in [(true, "above"), (false, "below")] {
        let answer = presented(&mut plan, "bottom", Sheet { overlay, ..below });
        assert_eq!(plan.word(&answer, "standalone"), place);
        assert_eq!(field(&answer, "layer"), Value::Null);
        assert_eq!(chosen(&answer), ["ordinary"]);
    }
    let answer = presented(&mut plan, "bottom", Sheet::default());
    assert_eq!(plan.word(&answer, "standalone"), "none");
}

#[test]
fn a_sheet_takes_the_window_its_place_or_the_size_the_page_measures() {
    let mut plan = Plan::new();
    let mut sizes = |full, dynamic, placed| {
        let sheet = Sheet {
            full,
            dynamic,
            placed,
            ..Sheet::default()
        };
        let answer = presented(&mut plan, "bottom", sheet);
        assert_eq!(field(&answer, "measure") == Value::Bool(true), dynamic);
        ["initial", "resize"].map(|name| plan.word(&answer, name))
    };
    assert_eq!(sizes(false, false, false), ["keep", "keep"]);
    assert_eq!(sizes(false, false, true), ["clip", "clip"]);
    assert_eq!(sizes(true, false, false), ["window", "window"]);
    assert_eq!(sizes(true, false, true), ["window", "clip"]);
    assert_eq!(sizes(false, true, false), ["keep", "measure"]);
    assert_eq!(sizes(true, true, false), ["window", "measure"]);
}

#[test]
fn only_an_ordinary_animated_sheet_returns_to_its_control() {
    let mut plan = Plan::new();
    let mut lands = |bits: usize, layer, source, region| {
        let bit = |index: usize| Input::Bool(bits & (1 << index) != 0);
        let answer = plan.ask(
            "modalLanding",
            &[
                bit(0),
                bit(1),
                bit(2),
                bit(3),
                bit(4),
                if layer {
                    Input::Double(0.2)
                } else {
                    Input::Null
                },
                Input::Bool(source),
                Input::Bool(region),
            ],
        );
        chosen(&answer).join(" ")
    };
    for bits in 0..32 {
        let ordinary = bits == 0b00011;
        let source = if ordinary { "source stored" } else { "" };
        let region = if ordinary { "region stored" } else { "" };
        assert_eq!(lands(bits, false, true, false), source);
        assert_eq!(lands(bits, false, false, true), region);
        assert_eq!(lands(bits, false, false, false), "");
        assert_eq!(lands(bits, true, true, true), "");
    }
}

#[test]
fn a_control_lands_here_or_at_its_saved_picture() {
    let mut plan = Plan::new();
    let mut landing = |control, live, layer, saved, picture| {
        let args = [control, live, layer, saved, picture].map(Input::Bool);
        let answer = plan.ask("modalLandingTarget", &args);
        plan.word(&answer, "target")
    };
    for saved in [true, false] {
        for picture in [true, false] {
            assert_eq!(landing(true, false, false, saved, picture), "shape");
            assert_eq!(landing(true, true, true, saved, picture), "live");
            assert_eq!(landing(true, true, false, saved, picture), "none");
            assert_eq!(
                landing(false, false, false, saved, picture),
                if saved && picture { "picture" } else { "none" }
            );
        }
    }
}

#[test]
fn a_live_landing_asks_for_a_layer_only_when_it_can_land() {
    let mut plan = Plan::new();
    let mut asks = |held, w, h| {
        let args = [Input::Bool(held), Input::Double(w), Input::Double(h)];
        chosen(&plan.ask("modalLive", &args)) == ["ask"]
    };
    assert!(asks(true, 302., 202.));
    assert!(asks(true, 1., 1.));
    assert!(!asks(false, 302., 202.));
    assert!(!asks(true, 0.99, 202.));
    assert!(!asks(true, 302., 0.99));
}

#[test]
fn sources_use_the_magnitude_of_both_extents() {
    let mut plan = Plan::new();
    let mut accepts = |w, h| {
        chosen(&plan.ask("modalSource", &[w, h].map(Input::Double))) == ["accept"]
    };
    assert!(accepts(1., 3.5));
    assert!(accepts(-3., -1.));
    assert!(!accepts(0.99, 1.));
    assert!(!accepts(1., 0.99));
}

#[test]
fn a_snapshot_needs_a_recent_picture_and_a_place() {
    let mut plan = Plan::new();
    let mut accepts = |age, w, h| {
        chosen(&plan.ask("modalSnapshot", &[age, w, h].map(Input::Double))) == ["accept"]
    };
    assert!(accepts(0.45 - 0.3, 1., 3.5));
    assert!(accepts(0.4_f64.next_down(), 1., 3.5));
    assert!(!accepts(0.4, 1., 3.5));
    assert!(accepts(0., -3., -1.));
    assert!(!accepts(0., 0.99, 1.));
    assert!(!accepts(0., 1., 0.99));
}

#[test]
fn an_expired_owner_is_not_inspected() {
    let mut plan = Plan::new();
    let mut accepts = |age| chosen(&plan.ask("modalOwner", &[Input::Double(age)])) == ["accept"];
    assert!(accepts(79.99 - 20.));
    assert!(!accepts(70. - 10.));
}
