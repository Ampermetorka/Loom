use super::super::{DesktopMeasurer, NativePage};
use super::{Drawn, Label, Moving, Run, letters};
use crate::desktop::{media, stage::runtime_render::{Capture, Input}, text};
use loom_render::{
    Frame,
    list::Trust,
    motion::letter_morph::{MAX_LETTERS, Pose, Shown, Step},
    runtime::{Page, PageEvent, PageSurface, Size, SlotId, StateInput},
    text::ShownText,
};
use std::{ops::Range, time::{Duration, Instant}};

pub(super) struct Screen<'a> {
    pub(super) page: Page<'a>,
    pub(super) surface: PageSurface,
    pub(super) measure: DesktopMeasurer,
    pub(super) native: NativePage,
}

fn open(source: &str, reduces_motion: bool, test: impl FnOnce(&mut Screen<'_>)) {
    open_size(source, Size { width: 300., height: 120. }, reduces_motion, test);
}

pub(super) fn open_size(source: &str, viewport: Size, reduces_motion: bool, test: impl FnOnce(&mut Screen<'_>)) {
    let _guard = media::tests::exclusive();
    text::tests::install_bundled();
    let options = loom_compiler::Options {
        trust: loom_compiler::Trust::App, prelude: None, libraries: &loom_compiler::libraries::Libraries::standard(),
        resolver: None, source_id: None, lints: false, pixels: false,
    };
    let bytes = loom_compiler::compile(source, &options).unwrap().document.encoded().unwrap();
    let surface = PageSurface { viewport, reduces_motion, renders_frames: true, ..Default::default() };
    let mut measure = DesktopMeasurer::new(1.);
    let page = Page::open_bytes(&bytes, Trust::App, &[], &[], surface, &mut measure).unwrap();
    let mut native = NativePage::default();
    native.proof_scene(&page.snapshot().unwrap()).unwrap();
    test(&mut Screen { page, surface, measure, native });
}

impl Screen<'_> {
    pub(super) fn frame(&mut self, now: f64, events: &[PageEvent<'_>]) {
        self.surface.now = now;
        let snapshot = self.page.step(events, &[], self.surface, &mut self.measure).unwrap();
        self.native.proof_scene(&snapshot).unwrap();
    }

    fn change(&mut self, text: &str, now: f64) {
        self.frame(now, &[PageEvent::Set(SlotId(0), StateInput::Text(text))]);
    }

    fn label(&self) -> &Label {
        let labels = &self.native.labels.entries;
        assert_eq!(labels.len(), 1);
        labels.values().next().unwrap()
    }

    pub(super) fn morph(&self) -> &Moving {
        let moving = self.label().moving.as_deref().unwrap();
        assert!(!matches!(moving.drawn, Drawn::Whole));
        moving
    }

    fn fades(&self) -> bool {
        let labels = &self.native.labels.entries;
        let moving = labels.values().next().and_then(|label| label.moving.as_deref());
        labels.len() == 1 && matches!(moving.map(|m| &m.drawn), Some(Drawn::Whole))
    }

    fn shown(&mut self) -> ShownText {
        let instance = self.page.named_instance("label").unwrap();
        self.page.shown_text(instance, &mut self.measure).unwrap().unwrap()
    }
}

impl Moving {
    pub(super) fn at(&self, time: f64) -> Vec<Step> {
        self.morph.steps(time - self.start).collect()
    }

    fn bytes(&self, shown: Shown) -> Range<usize> {
        let Drawn::Letters { old, new, kept, .. } = &self.drawn else { panic!("expected letters") };
        match shown {
            Shown::Old(i) => &old.letters[i],
            Shown::New(i) => &new.letters[i],
            Shown::Kept(i) => &kept.letters[i],
        }.bytes.clone()
    }
}

fn label(text: &str, modifiers: &str) -> String {
    format!("state text = \"{text}\"\nVStack {{ Text(text).font(20).contentTransition(\"textMorph\"){modifiers}.id(\"label\") }}")
}

fn words(first: usize, count: usize) -> String {
    (first..first + count).map(|i| format!("word{i}")).collect::<Vec<_>>().join(" ")
}

fn long(text: &str, modifiers: &str) -> String {
    format!("state text = \"{text}\"\nVStack(alignment: .leading) {{ Text(text).font(10).contentTransition(\"textMorph\"){modifiers}.frame(width: 280).id(\"label\") }}")
}

fn rect(shown: &ShownText, byte: usize) -> Frame {
    let unit = shown.text[..byte].encode_utf16().count();
    shown.letters.iter().find(|letter| letter.units.start == unit).unwrap().frame
}

fn is_new(step: &Step) -> bool {
    !matches!(step.shown, Shown::Old(_))
}

fn line_bytes(run: &Run, lines: &Range<usize>) -> Range<usize> {
    run.row(lines.start).start..run.row(lines.end - 1).end
}

#[test]
fn kept_letters_move_and_new_ones_fade_in() {
    open(&label("Follow", ""), false, |screen| {
        screen.change("Following", 1.);
        let start = screen.morph().at(1.);
        assert!(start.iter().map(|s| s.shown).eq((0..6).map(Shown::New)));
        assert!(start.iter().all(|s| s.pose.opacity == 1. && s.pose.x > 1. && s.pose == start[0].pose));
        assert_eq!(screen.morph().at(1.2).len(), 9);
        assert!(!screen.page.snapshot().unwrap().session.instances().is_empty());
        screen.frame(1.2, &[]);
        screen.morph();
        screen.frame(1.4, &[]);
        assert!(screen.label().moving.is_none());
    });
    open(&label("Follow", ".animation(0.8)"), false, |screen| {
        screen.change("Following", 1.);
        assert_eq!(screen.morph().at(1.).iter().map(|s| s.pose.x).collect::<Vec<_>>(), [0.; 6]);
    });
}

#[test]
fn every_letter_stands_where_the_text_draws_it() {
    open(&label("one two three four", ".frame(width: 100).lineLimit(0)"), false, |screen| {
        let text = "one two four nine six";
        screen.change(text, 1.);
        let shown = screen.shown();
        let Drawn::Letters { new, .. } = &screen.morph().drawn else { panic!("expected letters") };
        assert!(screen.label().target.lines.len() > 1);
        assert_eq!(new.letters.iter().map(|l| l.style).collect::<std::collections::HashSet<_>>().len(), 1);
        assert_eq!(new.bytes(), letters(text).unwrap());
        for letter in &new.letters {
            let frame = rect(&shown, letter.bytes.start);
            assert!((letter.middle() - frame.x - frame.width / 2.).abs() <= 0.01);
            assert!((letter.center - frame.y - frame.height / 2.).abs() <= 0.01);
        }
    });
}

#[test]
fn letters_of_a_right_to_left_text_stand_from_the_right() {
    open(&label("مرحبا", ""), false, |screen| {
        let run = &screen.label().target;
        let side = run.side(letters(&run.value).unwrap()).unwrap();
        let centers: Vec<_> = side.letters.iter().map(|letter| letter.middle()).collect();
        assert_eq!(centers.len(), 5);
        assert!(centers.is_sorted_by(|a, b| a >= b));
        let origin = run.start(0)[0];
        assert!(centers[4] > origin);
        assert!(centers[0] < origin + f64::from(text::loom_text_line_width(run.block.handle(), 0)));
        screen.change("مرحبا بكم", 1.);
        assert_eq!(screen.morph().at(1.).iter().filter(|s| is_new(s) && s.pose.opacity == 1.).count(), 5);
    });
}

#[test]
fn a_ligature_is_one_wide_letter() {
    let mut ligature = false;
    open(&label("fi", ""), false, |screen| {
        let run = &screen.label().target;
        let side = run.side(letters(&run.value).unwrap()).unwrap();
        ligature = side.letters.len() == 1;
        if ligature {
            let extent = text::loom_text_extent(run.block.handle(), 0, 0, 2);
            let center = run.start(0)[0] + f64::from(extent.left + extent.right) / 2.;
            assert!((side.letters[0].middle() - center).abs() <= 0.01);
        }
    });
    if ligature {
        open(&label("five in the office", ""), false, |screen| {
            screen.change("office and five", 1.);
            assert_eq!(screen.morph().at(1.05).iter().filter(|s| is_new(s) && s.pose.opacity == 1.).count(), 5);
        });
    }
}

#[test]
fn an_interrupted_morph_goes_on_from_the_shown_letters() {
    open(&label("Follow", ".frame(width: 200)"), false, |screen| {
        screen.change("Following", 1.);
        let first = screen.morph().at(1.15);
        screen.change("Follow", 1.15);
        let leaving: Vec<_> = screen.morph().at(1.15).iter().filter(|s| !is_new(s)).map(|s| s.pose.opacity).collect();
        assert!(leaving.iter().copied().eq(first[first.len() - 3..].iter().map(|s| s.pose.opacity)));
        assert!(leaving.iter().all(|&opacity| opacity > 0. && opacity < 1.));
    });
}

#[test]
fn a_size_replaced_before_it_fades_in_never_flashes() {
    open(&label("12 MB", ".frame(width: 200)"), false, |screen| {
        screen.change("13 MB", 1.);
        assert!(!screen.morph().at(1.05).iter().any(|s| s.shown == Shown::New(1)));
        screen.change("14 MB", 1.05);
        for time in [1.05, 1.1] {
            assert!(!screen.morph().at(time).iter().any(|s| s.shown == Shown::Old(1)));
        }
        assert!(screen.morph().at(1.25).iter().any(|s| s.shown == Shown::New(1)));
    });
}

#[test]
fn a_new_look_does_not_end_the_morph() {
    let source = "state faded = false\n".to_owned() + &label("Follow", ".opacity(faded ? 0.5 : 1)");
    open(&source, false, |screen| {
        screen.frame(1., &[PageEvent::Set(SlotId(1), StateInput::Text("Following"))]);
        screen.frame(1.1, &[PageEvent::Set(SlotId(0), StateInput::Bool(true))]);
        screen.morph();
        screen.frame(1.4, &[]);
        assert!(screen.label().moving.is_none());
    });
}

#[test]
fn a_new_width_ends_the_morph() {
    let source = "state wide = false\n".to_owned() + &label("Follow", ".textAlign(.center).frame(width: wide ? 260 : 200)");
    open(&source, false, |screen| {
        screen.frame(1., &[PageEvent::Set(SlotId(1), StateInput::Text("Following"))]);
        screen.morph();
        assert_eq!(screen.label().target.frame.width, 200.);
        screen.frame(1.1, &[PageEvent::Set(SlotId(0), StateInput::Bool(true))]);
        assert!(screen.label().moving.is_none());
        assert_eq!(screen.label().target.frame.width, 260.);
    });
}

#[test]
fn text_that_cannot_be_split_fades() {
    let hidden = "state text = \"Follow\"\nVStack { Text { Span(text).spoiler() }.contentTransition(\"textMorph\") }";
    for source in [hidden.to_owned(), label("Follow", ".glyphRange(0, 3)")] {
        open(&source, false, |screen| {
            screen.change("Following", 1.);
            assert!(screen.fades(), "{source}");
        });
    }
}

#[test]
fn one_changed_word_of_a_long_text_leaves_the_rest_in_place() {
    let (head, tail) = (words(0, 60), words(100, 60));
    open(&long(&format!("{head} old {tail}"), ""), false, |screen| {
        let text = format!("{head} new {tail}");
        let start = head.len() + 1;
        assert!(screen.label().target.lines.len() > 10);
        screen.change(&text, 1.);
        let morph = screen.morph();
        for time in [1., 1.05, 1.2] {
            let kept: Vec<_> = morph.at(time).into_iter().filter(|s| is_new(s) && morph.bytes(s.shown).len() > 1).collect();
            let covered: std::collections::HashSet<_> = kept.iter().flat_map(|s| morph.bytes(s.shown)).collect();
            assert!(kept.iter().all(|s| s.pose.opacity == 1.));
            let prefix: Vec<_> = kept.iter().filter(|s| morph.bytes(s.shown).end <= start).map(|s| s.pose).collect();
            assert_eq!(prefix, [Pose::REST]);
            assert!(text.bytes().enumerate().all(|(i, b)| covered.contains(&i) || (start - 1..start + 4).contains(&i) || b == b' '));
        }
        assert!(morph.at(1.05).iter().any(|s| !is_new(s) && (start..start + 3).contains(&morph.bytes(s.shown).start) && s.pose.opacity < 1.));
        assert!(morph.at(1.).len() < 20);
        screen.frame(1.5, &[]);
        assert!(screen.label().moving.is_none());
    });
}

#[test]
fn words_that_wrap_move_from_their_old_line() {
    for (word, align) in [("word", ""), ("слово", ".textAlign(.trailing)"), ("מילה", ".textAlign(.natural)")] {
        let rest = (0..120).map(|i| format!("{word}{}", i % 7)).collect::<Vec<_>>().join(" ");
        open(&long(&format!("a {rest}"), align), false, |screen| {
            let before = screen.shown();
            screen.change(&format!("wwwwwwwwwwwwwwwwwww {rest}"), 1.);
            let after = screen.shown();
            let morph = screen.morph();
            let parts: Vec<_> = morph.at(1.).into_iter().filter(|s| is_new(s) && morph.bytes(s.shown).len() > 10).collect();
            assert!(parts.len() > 5, "{word}");
            for step in parts {
                let byte = morph.bytes(step.shown).start;
                let (from, to) = (rect(&before, byte - 18), rect(&after, byte));
                assert!((to.x + step.pose.x - from.x).abs() <= 0.6, "{word} at {byte}");
                assert!((to.y + step.pose.y - from.y).abs() <= 0.01, "{word} at {byte}");
            }
            assert!(morph.at(1.5).iter().all(|s| s.pose == Pose::REST));
        });
    }
}

#[test]
fn text_added_to_a_long_text_fades_in_alone() {
    let text = words(0, 80);
    open(&long(&text, ""), false, |screen| {
        screen.change(&format!("{text} and more"), 1.);
        let morph = screen.morph();
        let start = morph.at(1.);
        assert_eq!(start.len(), 1);
        assert!(is_new(&start[0]));
        assert_eq!(morph.bytes(start[0].shown), 0..text.len());
        assert_eq!(start[0].pose, Pose::REST);
        assert_eq!(morph.at(1.2).len(), 8);
    });
}

#[test]
fn a_long_text_that_is_replaced_changes_line_by_line() {
    open(&long(&words(0, 100), ""), false, |screen| {
        let text = (0..100).map(|i| format!("other{i}")).collect::<Vec<_>>().join(" ");
        screen.change(&text, 1.);
        let morph = screen.morph();
        let target = &screen.label().target;
        let Drawn::Lines { old, new: next, kept } = &morph.drawn else { panic!("expected lines") };
        assert!(kept.is_empty());
        for (run, bands) in [(&morph.source, old), (target, next)] {
            assert_eq!(bands.iter().map(|lines| line_bytes(run, lines)).collect::<Vec<_>>(), run.rows());
        }
        let steps = morph.at(1.13);
        let leaving: Vec<_> = steps.iter().filter(|s| !is_new(s)).map(|s| s.pose.opacity).collect();
        let entering: Vec<_> = steps.iter().filter(|s| is_new(s)).map(|s| s.pose.opacity).collect();
        assert!(leaving.is_sorted());
        assert!(leaving[0] < 0.1);
        assert_eq!(leaving.last(), Some(&1.));
        assert!(!entering.is_empty() && entering.len() < target.lines.len());
        assert!(entering.is_sorted_by(|a, b| a >= b));
        assert!(morph.at(1.7).iter().all(|s| is_new(s) && s.pose == Pose::REST));
    });
}

#[test]
fn quotes_backgrounds_and_shortened_texts_keep_their_lines() {
    let quote = r#"Text(spans: [["text": "Same line\n"], ["text": text, "quote": ["id": "q", "color": "accent"]]])"#;
    let marked = r#"Text(spans: [["text": "Same line\n"], ["text": text, "background": "red"]])"#;
    for body in [quote, marked] {
        let source = format!("state text = \"Follow\"\nVStack(alignment: .leading) {{ {body}.contentTransition(\"textMorph\").id(\"label\") }}");
        open(&source, false, |screen| {
            screen.change("Following", 1.);
            let morph = screen.morph();
            let steps = morph.at(1.);
            assert!(steps.iter().map(is_new).eq([false, true]), "{body}");
            let Drawn::Lines { new, kept, .. } = &morph.drawn else { panic!("expected lines") };
            let Shown::Kept(i) = steps[1].shown else { panic!("expected a kept line") };
            let target = &screen.label().target;
            assert_eq!(target.lines.len(), 2, "{body}");
            assert_eq!(target.row(0), 0..9, "{body}");
            assert_eq!(line_bytes(target, &kept[i]), 0..9, "{body}");
            assert_eq!(steps[1].pose, Pose::REST, "{body}");
            let line = target.bands.frame(&new[0]).unwrap();
            let kept = target.bands.frame(&kept[i]).unwrap();
            assert!((kept.y + kept.height - line.y).abs() <= 0.01, "{body}");
        });
    }
    open(&label("A long title", ".lineLimit(1).frame(width: 60)"), false, |screen| {
        screen.change("Another long title", 1.);
        screen.frame(1.12, &[]);
        assert!(screen.label().target.block.truncated);
        assert!(screen.morph().at(1.12).iter().map(is_new).eq([false, true]));
    });
}

#[test]
fn lines_below_an_added_line_move_down() {
    let source = r#"state text = "Follow"
VStack { Text(spans: [["text": text, "background": "red"], ["text": "\nSame line"]]).contentTransition("textMorph").id("label"); Spacer() }.fillHeight()"#;
    open(source, false, |screen| {
        screen.change("Follow\nthem", 1.);
        let morph = screen.morph();
        let target = &screen.label().target;
        assert_eq!([morph.source.lines.len(), target.lines.len()], [2, 3]);
        let Drawn::Lines { kept, .. } = &morph.drawn else { panic!("expected lines") };
        let step = morph.at(1.).into_iter().find(|s| matches!(s.shown, Shown::Kept(i) if line_bytes(target, &kept[i]) == (12..21))).unwrap();
        assert_eq!(step.pose.opacity, 1.);
        assert!((target.start(2)[1] + step.pose.y - morph.source.start(1)[1]).abs() <= 0.01);
        assert!(step.pose.y < -5.);
        assert!(morph.at(1.7).iter().all(|s| is_new(s) && s.pose == Pose::REST));
    });
}

#[test]
fn huge_texts_start_quickly() {
    let text = words(0, 20_000);
    open(&long(&text, ".lineLimit(0)"), false, |screen| {
        let start = Instant::now();
        screen.change(&format!("first {text}"), 1.);
        let spent = start.elapsed();
        let count = match &screen.morph().drawn {
            Drawn::Letters { new, kept, .. } => new.letters.len() + kept.letters.len(),
            Drawn::Lines { new, kept, .. } => new.len() + kept.len(),
            Drawn::Whole => panic!("expected a morph"),
        };
        assert!(count < MAX_LETTERS * 2);
        let start = Instant::now();
        screen.frame(1.1, &[]);
        let again = start.elapsed();
        assert!(spent < Duration::from_secs(20), "{spent:?}");
        assert!(again < Duration::from_secs(2), "{again:?}");
    });
}

#[test]
fn reduced_motion_fades_the_text() {
    open(&label("Follow", ""), true, |screen| {
        screen.change("Following", 1.);
        assert!(screen.fades());
    });
}

pub(super) fn picture(screen: &mut Screen<'_>) -> (usize, usize, Vec<u8>) {
    let snapshot = screen.page.snapshot().unwrap();
    let prepared = screen.native.proof_scene(&snapshot).unwrap();
    let mut capture = Capture::open(300., 260., 1.).unwrap();
    capture.render(prepared.revision(), Input::Runtime(prepared.frame())).unwrap();
    let image = capture.expose().unwrap();
    (image.width() as usize, image.height() as usize, image.into_raw())
}

#[test]
fn the_unchanged_lines_of_a_long_text_are_drawn_as_at_rest() {
    let (head, tail) = (words(0, 60), words(100, 60));
    let old = format!("{head} old {tail}");
    for body in ["Text(text)", r#"Text(spans: [["text": text, "quote": ["id": "q", "color": "accent"]]])"#] {
        let source = format!("state text = \"{old}\"\nVStack {{ {body}.font(10).foreground(\"#ffffff\").contentTransition(\"textMorph\").frame(width: 280) }}");
        open_size(&source, Size { width: 300., height: 260. }, false, |screen| {
            screen.change(&format!("{head} new {tail}"), 1.);
            screen.frame(1.1, &[]);
            let (width, height, moving) = picture(screen);
            screen.frame(3., &[]);
            let (_, _, rest) = picture(screen);
            let plain = &rest[..4];
            let rows = |differs: &dyn Fn(usize) -> bool| (0..height).filter(|y| (0..width).any(|x| differs((y * width + x) * 4))).collect::<Vec<_>>();
            let changed = rows(&|at| moving[at..at + 4] != rest[at..at + 4]);
            assert!(rows(&|at| rest[at..at + 4] != *plain).len() > 80, "{body}");
            assert!(!changed.is_empty(), "{body}");
            assert!(changed[changed.len() - 1] - changed[0] < 24, "{body}: rows {} to {}", changed[0], changed[changed.len() - 1]);
        });
    }
}
