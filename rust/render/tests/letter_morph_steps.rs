//! The twins of `Tests/LoomTests/TextMorphStepsTests.swift`, with the same texts, sizes and times.
use loom_render::{
    motion::letter_morph::{Change, Letter, Morph, Pose, Shown, Step, band_groups, changed_lines},
    text_pairs::{letters, pairs},
};

/// A text on one line: every letter 10 wide and 20 high at its offset, on a baseline of 15.
fn text(string: &str) -> Vec<Letter> {
    letters(string)
        .unwrap()
        .into_iter()
        .map(|bytes| Letter {
            left: bytes.start as f64 * 10.,
            width: 10.,
            height: 20.,
            baseline: 15.,
            bytes,
            ..Letter::default()
        })
        .collect()
}

struct Running<'a> {
    morph: Morph,
    new: &'a str,
    start: f64,
}

/// Starts a morph at `time`. A running one hands over the poses of its letters when they are the letters now shown.
fn morph<'a>(
    old: &str,
    new: &'a str,
    shift: [f64; 2],
    running: Option<&Running<'_>>,
    time: f64,
) -> Running<'a> {
    let [a, b] = [old, new].map(text);
    let bytes = |side: &[Letter]| {
        side.iter()
            .map(|letter| letter.bytes.clone())
            .collect::<Vec<_>>()
    };
    let mut poses = Vec::new();
    if let Some(running) = running
        && time - running.start < running.morph.duration()
        && bytes(&text(running.new)) == bytes(&a)
    {
        poses.resize(a.len(), Pose::REST);
        for step in running.morph.steps(time - running.start) {
            if let Shown::New(index) = step.shown {
                poses[index] = step.pose;
            }
        }
    }
    let hits = pairs(old, &bytes(&a), new, &bytes(&b));
    let change = Change {
        shift,
        ..Change::default()
    };
    let morph = Morph::letters(&a, &b, &hits, None, change, |i| {
        poses.get(i).copied().unwrap_or(Pose::REST)
    })
    .unwrap();
    Running {
        morph,
        new,
        start: time,
    }
}

fn at(running: &Running<'_>, time: f64) -> Vec<Step> {
    running.morph.steps(time - running.start).collect()
}

fn poses(steps: &[Step], new: bool) -> Vec<Pose> {
    steps
        .iter()
        .filter(|step| !matches!(step.shown, Shown::Old(_)) == new)
        .map(|step| step.pose)
        .collect()
}

#[test]
fn an_interrupted_morph_goes_on_from_the_shown_letters() {
    let first = morph("Follow", "Following", [12., 0.], None, 0.);
    let shown: Vec<_> = at(&first, 0.12).iter().map(|step| step.pose).collect();
    let next = at(
        &morph("Following", "Follows", [0.; 2], Some(&first), 0.12),
        0.12,
    );
    assert_eq!(poses(&next, true), shown[..6]);
    assert_eq!(poses(&next, false), shown[shown.len() - 3..]);
    let settled = at(
        &morph("Following", "Follows", [0.; 2], Some(&first), 1.),
        1.,
    );
    assert!(settled.iter().all(|step| step.pose == Pose::REST));
}

#[test]
fn an_interrupted_morph_with_the_same_count_but_different_letter_positions_starts_fresh() {
    let first = morph("abc", "ab c", [12., 0.], None, 0.);
    assert_eq!(text("ab c").len(), text("a bc").len());
    let next = morph("a bc", "a bcd", [0.; 2], Some(&first), 0.12);
    assert_eq!(
        at(&next, 0.12),
        at(&morph("a bc", "a bcd", [0.; 2], None, 0.12), 0.12)
    );
}

#[test]
fn lines_leave_and_enter_from_the_top() {
    let morph = Morph::lines(
        3,
        5,
        &[],
        Change {
            shift: [6., 0.],
            ..Change::default()
        },
    );
    let start: Vec<_> = morph.steps(0.).map(|step| step.pose).collect();
    assert_eq!(
        start,
        [Pose {
            x: 6.,
            ..Pose::REST
        }; 3]
    );
    let steps: Vec<_> = morph.steps(0.16).collect();
    let leaving: Vec<_> = steps
        .iter()
        .filter_map(|step| matches!(step.shown, Shown::Old(_)).then_some(step.shown))
        .collect();
    assert_eq!(leaving, [Shown::Old(1), Shown::Old(2)]);
    let entering: Vec<_> = steps
        .iter()
        .filter(|step| matches!(step.shown, Shown::New(_)))
        .collect();
    assert_eq!(
        entering.iter().map(|step| step.shown).collect::<Vec<_>>(),
        [Shown::New(0), Shown::New(1)]
    );
    assert!(entering[0].pose.opacity > entering[1].pose.opacity);
    assert!(entering[0].pose.y < entering[1].pose.y);
    assert!(0.43 < morph.duration());
    assert!(0.45 >= morph.duration());
    assert!(
        morph
            .steps(0.45)
            .all(|step| matches!(step.shown, Shown::New(_)) && step.pose == Pose::REST)
    );
}

#[test]
fn shared_line_window_and_bands() {
    let [old, new] = changed_lines(
        &[0..4, 4..8, 8..12],
        &[0..4, 4..10, 10..14],
        [&(5..7), &(5..9)],
    );
    assert_eq!([old, new], [1..2, 1..2]);
    // MAX_BANDS is 160.
    assert_eq!(band_groups(0..320).count(), 160);
    assert_eq!(band_groups(2..2).count(), 0);
}
