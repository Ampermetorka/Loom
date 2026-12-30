use super::{Tokens, ds, hex, joined, shown, single};
use loom_glass::outline::{self, Outline};
use loom_glass::sdf::Step;
use loom_glass::{Point, Rect};

pub fn point(tokens: &mut Tokens) -> Point {
    Point::new(tokens.double(), tokens.double())
}

pub fn rect(tokens: &mut Tokens) -> Rect {
    let [x, y, width, height] = std::array::from_fn(|_| tokens.double());
    Rect::new(x, y, width, height)
}

pub fn step(verb: &str, mut point: impl FnMut() -> Point) -> Step {
    match verb {
        "M" => Step::Move(point()),
        "L" => Step::Line(point()),
        "Q" => Step::Quad(point(), point()),
        "C" => Step::Cubic(point(), point(), point()),
        _ => Step::Close,
    }
}

pub fn rect_words(rect: Rect) -> String {
    ds(&[rect.x, rect.y, rect.width, rect.height])
}

fn vector(words: &[&str]) -> Vec<Step> {
    let mut words = words.iter();
    let mut steps = Vec::new();
    while let Some(verb) = words.next() {
        let mut number = || f64::from(single(words.next().expect("a number")));
        steps.push(step(verb, || Point::new(number(), number())));
    }
    steps
}

fn step_words(steps: &[Step]) -> String {
    let words = |step: &Step| match step {
        Step::Move(a) => format!("M {}", ds(&[a.x, a.y])),
        Step::Line(a) => format!("L {}", ds(&[a.x, a.y])),
        Step::Quad(a, b) => format!("Q {}", ds(&[a.x, a.y, b.x, b.y])),
        Step::Cubic(a, b, c) => format!("C {}", ds(&[a.x, a.y, b.x, b.y, c.x, c.y])),
        Step::Close => "Z".into(),
    };
    joined(steps.iter().map(words), " ")
}

fn coverage(bytes: Option<Vec<u8>>) -> String {
    shown(bytes, |bytes| hex(&bytes))
}

fn side(tokens: &mut Tokens) -> usize {
    tokens.int().try_into().expect("a side")
}

pub fn fit(tokens: &mut Tokens) -> String {
    let into = rect(tokens);
    let words: Vec<&str> = std::iter::from_fn(|| tokens.next_word()).collect();
    let cut = words
        .iter()
        .position(|word| *word == "/")
        .expect("a frame after the path");
    let (path, frame) = (&words[..cut], &words[cut + 1..]);
    let frame = (frame != ["-"]).then(|| vector(frame));
    shown(outline::fit(&vector(path), into, frame.as_deref()), |fit| {
        format!("{} / {}", step_words(&fit.steps), rect_words(fit.bounds))
    })
}

pub fn place(tokens: &mut Tokens) -> String {
    let (width, height) = (side(tokens), side(tokens));
    let area = rect(tokens);
    let scale = tokens.double();
    let origin = point(tokens);
    let box_rect = rect(tokens);
    let mut steps = Vec::new();
    while let Some(verb) = tokens.next_word() {
        steps.push(step(verb, || point(tokens)));
    }
    let made: Outline = outline::outline(&steps, box_rect, area, origin, scale);
    format!(
        "{} / {} / {} / {}",
        step_words(&made.steps),
        ds(&made.box_rect),
        ds(&made.rect),
        coverage(made.coverage(width, height))
    )
}

pub fn rings(tokens: &mut Tokens) -> String {
    let (width, height) = (side(tokens), side(tokens));
    let area = rect(tokens);
    let scale = tokens.double();
    let mut rings = Vec::new();
    while let Some(count) = tokens.next_word() {
        let count: usize = count.parse().expect("a count");
        rings.push((0..count).map(|_| point(tokens)).collect());
    }
    coverage(outline::coverage(&rings, area, scale, width, height))
}
