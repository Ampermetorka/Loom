use super::{Frame, Map, Node, Place, Snapshot, Style, Tree};
use crate::page::{ControlResources, host::counter_text};
use loom_runtime::display::{Loop, LoopPart, RollTiming, contains_right_to_left};
use loom_motion::{COUNTER_ROLL, ContentPose, CounterSegment, CurveKind, RollingDigit, digit, is_nondecreasing};

const DIGIT: u32 = 512;
const DECREASING: u32 = 1024;

pub(super) fn transition(old: &Node, new: &Node) -> Option<Style> {
    if new.style.kind != 9 || old.style.kind != 9 || new.style.flags & old.style.flags & DIGIT == 0
        || old.name == new.name || new.identity != old.identity
    {
        return None;
    }
    let CurveKind::Bezier(color) = COUNTER_ROLL.kind else { return None };
    let direction = if new.style.flags & DECREASING != 0 { -1. } else { 1. };
    let pose = ContentPose::away(direction);
    Some(Style { color, args: [COUNTER_ROLL.duration, pose.offset, pose.scale, pose.opacity, 0., 0.], ..Style::default() })
}

/// The places where a text with letters outside ASCII is cut: beside a digit, and in a separate
/// count wherever two letters don't meet. Letters stay together, since many scripts join them.
fn breaks(text: &str, whole: bool) -> Vec<usize> {
    let mut at = 0;
    let mut before = None;
    let mut found = Vec::new();
    for character in loom_strings::characters(text) {
        let mut letters = character.chars();
        let first = letters.next();
        let is_digit = letters.next().is_none() && first.and_then(digit).is_some();
        let is_letter = first.is_some_and(char::is_alphabetic);
        if let Some((was_digit, was_letter)) = before.replace((is_digit, is_letter))
            && if whole { was_digit || is_digit } else { !(was_letter && is_letter) }
        {
            found.push(at);
        }
        at += character.len();
    }
    found
}

struct Glyph {
    bytes: Vec<u8>,
    at: f64,
    phase: f64,
    advance: f64,
    digit: Option<RollingDigit>,
}

impl Glyph {
    fn transform(&self, height: f64, pose: ContentPose) -> [f64; 4] {
        let inset = 1. - pose.scale;
        [pose.opacity, pose.scale, (self.phase + self.advance / 2.) * inset, height * (pose.offset + inset / 2.)]
    }
}

pub(super) struct Run {
    look: u64,
    resource: u64,
    scale: f64,
    width: f64,
    height: f64,
    glyphs: Vec<Glyph>,
    segments: Vec<CounterSegment>,
    decreasing: bool,
    turns: Option<u32>,
    prepared: Option<(RollTiming, Vec<Loop>)>,
}

#[derive(Default)]
pub(super) struct Cache(Map<u32, Run>);

impl Cache {
    pub(super) fn retire_rolls(&mut self) {
        self.0.retain(|_, run| run.prepared.is_none());
    }

    pub(super) fn get(
        &mut self,
        page: &Snapshot<'_, '_>,
        labels: &mut ControlResources<'_>,
        instance: u32,
        text: &str,
        count: impl FnOnce() -> String,
        look: u64,
        scale: f64,
        turns: Option<u32>,
    ) -> Option<&mut Run> {
        if text.encode_utf16().take(129).count() > 128
            || turns.is_none() && (text.len() < 2 || contains_right_to_left(text))
        {
            return None;
        }
        if look != 0
            && self.0.get(&instance).is_some_and(|r| {
                r.look == look
                    && r.resource == page.resources
                    && r.scale == scale
                    && r.turns == turns
            })
        {
            return self.0.get_mut(&instance);
        }
        let mut digits = match turns {
            Some(turns) => RollingDigit::all(text, |_| false, turns)?,
            None => Vec::new(),
        }
        .into_iter()
        .peekable();
        let count = if turns.is_some() {
            text.to_owned()
        } else {
            count()
        };
        let whole = count == text;
        let plain = turns.is_some() || text.is_ascii();
        let breaks = if plain {
            (1..text.len())
                .filter(|&i| !whole || text.as_bytes()[i - 1..=i].iter().any(u8::is_ascii_digit))
                .collect()
        } else {
            breaks(text, whole)
        };
        let pieces = loom_motion::segments(text, &count, &breaks);
        if pieces.len() < 2 && turns.is_none() {
            return None;
        }
        let metrics = labels.line_carets(counter_text(page, instance, text, Some(0.))?)?;
        let [width, height, edges @ ..] = metrics.as_slice() else {
            return None;
        };
        if edges.len() != text.encode_utf16().count()
            || *height <= 0.
            || plain && edges.windows(2).any(|w| w[0] > w[1])
        {
            return None;
        }
        let decreasing = turns.is_none() && self.0.get(&instance).is_some_and(|old| !is_nondecreasing(&old.segments, &pieces));
        let mut glyphs = Vec::with_capacity(pieces.len());
        let (mut from, mut byte) = (0, 0);
        for piece in &pieces {
            let edge = *edges.get(from)?;
            let at = (edge * scale).floor() / scale;
            let digit = digits.next_if(|d| d.byte == byte);
            byte += piece.text.len();
            from += piece.text.encode_utf16().count();
            let advance = edges.get(from).unwrap_or(width) - edge;
            // Inside a letter with marks the places may go back, between the pieces they may not.
            if !plain && advance < 0. {
                return None;
            }
            let bytes = counter_text(page, instance, &piece.text, Some(edge - at))?;
            glyphs.push(Glyph {
                bytes,
                at,
                phase: edge - at,
                advance,
                digit,
            });
        }
        if self.0.len() >= 32 {
            self.0.clear();
        }
        self.0.insert(
            instance,
            Run {
                look,
                resource: page.resources,
                scale,
                width: *width,
                height: *height,
                glyphs,
                segments: pieces,
                decreasing,
                turns,
                prepared: None,
            },
        );
        self.0.get_mut(&instance)
    }
}

impl Run {
    pub(super) fn fits(&self, style: &Style) -> bool {
        self.width <= style.frame[2] + 0.5
    }

    pub(super) fn parts(
        &mut self,
        style: &Style,
        labels: &mut ControlResources<'_>,
        instance: u32,
        identity: u64,
        tree: &mut Tree,
        reserve: &mut impl FnMut(u64, u32) -> Option<(Place, u64)>,
        page: &Snapshot<'_, '_>,
        element: u32,
        progress: f64,
    ) -> Option<Vec<u64>> {
        let [x, y, w, h] = style.frame;
        let dx = match style.flags & 3 {
            1 => ((w - self.width) / 2.).round(),
            2 => w - self.width,
            _ => 0.,
        };
        let y = y + ((h - self.height) / 2.).round().max(0.);
        let mut children = tree.take_children();
        let animate = self.turns.is_none() && page.layout.counter_time().is_some();
        let reversed = animate && page.session.instances().get(instance as usize)?.properties.slice(page.session.properties())?
            .iter().rev().find(|p| p.key == 134 && p.action.is_none()).is_some_and(|p| page.session.values().truth(p.value) == Ok(true));
        let timing = if self.turns.is_some() && labels.native_rolls.is_some()
            && self.glyphs.iter().filter_map(|g| g.digit).map(|d| d.steps + 1).sum::<u32>() <= 256
        {
            page.layout.roll_timing(element)
        } else { None };
        if let Some(timing) = timing && self.prepared.as_ref().is_none_or(|(old, _)| *old != timing) {
            let mut layers = Vec::new();
            for g in &self.glyphs {
                if let Some(digit) = g.digit {
                    layers.extend(timing.layers(digit, |pose| g.transform(self.height, pose)));
                }
            }
            self.prepared = Some((timing, layers));
        }
        let mut layers = self.prepared.iter().flat_map(|(_, tracks)| tracks);
        for (g, segment) in self.glyphs.iter().zip(&self.segments) {
            let mut glyph = style.clone();
            glyph.flags = super::ANIMATED_TEXT | if labels.direct { super::SHAPED_TEXT } else { 0 } | if animate && segment.numeric {
                DIGIT | if self.decreasing != reversed { DECREASING } else { 0 }
            } else { 0 } | if labels.direct { super::SHAPED_TEXT } else { 0 };
            glyph.args[2] = 1.;
            glyph.args[4] = g.phase;
            glyph.args[5] = self.scale;
            glyph.rect(Frame {
                x: x + dx.max(0.) + g.at,
                y,
                width: g.advance.ceil() + 4.,
                height: self.height,
            });
            let mut variants = [None; 10];
            let mut label = |tree: &mut Tree, value: Option<u32>| -> Option<Node> {
                let mut name = tree.labels.pop().unwrap_or_default();
                if let Some(value) = value {
                    name.push(char::from_digit(value, 10)?);
                } else {
                    name.push_str(&segment.text);
                }
                let resource_instance = if let Some(id) = value.and_then(|v| variants[v as usize]) {
                    id
                } else if name == segment.text {
                    labels.keep_copy(&g.bytes)?
                } else {
                    labels.keep(counter_text(page, instance, &name, Some(g.phase))?)?
                };
                if let Some(v) = value { variants[v as usize] = Some(resource_instance); }
                Some(Node {
                    name,
                    instance,
                    identity,
                    look: self.look,
                    resource: self.resource,
                    resource_instance,
                    style: glyph.clone(),
                    ..Node::default()
                })
            };
            if let Some(digit) = g.digit {
                let mut add = |step, pose| -> Option<()> {
                    let part = label(tree, Some(step % 10));
                    let parts = tree.add_parts([part], reserve)?;
                    let (place, id) = reserve(identity, 6)?;
                    let [opacity, scale, tx, ty] = g.transform(self.height, pose);
                    let mut radii = [0.; 4];
                    let looped = if let Some(timing) = timing.filter(|_| digit.steps != 0) {
                        radii[2..].copy_from_slice(&[1., timing.start]);
                        Some(Box::new((layers.next()?.clone(), LoopPart::Turn)))
                    } else { None };
                    let style = Style {
                        kind: 6,
                        flags: 64,
                        color: [0., 0., 0., opacity],
                        radii,
                        frame: glyph.frame,
                        args: [scale, 0., 0., scale, tx, ty],
                        ..Style::default()
                    };
                    tree.add(
                        id,
                        Node {
                            identity,
                            instance,
                            style,
                            children: parts,
                            looped,
                            ..Node::default()
                        },
                        place,
                    );
                    children.push(id);
                    Some(())
                };
                if timing.is_some() {
                    for step in 0..=digit.steps {
                        add(step, ContentPose { opacity: f64::from(step == digit.steps), ..ContentPose::REST })?;
                    }
                } else {
                    for (value, pose) in digit.shown(progress) { add(value, pose)?; }
                }
            } else {
                let (place, id) = reserve(identity, glyph.kind)?;
                let part = label(tree, None)?;
                tree.add(id, part, place);
                children.push(id);
            }
        }
        if timing.is_some() { labels.native_rolls.as_mut()?.push(element); }
        Some(children)
    }
}

#[test]
fn a_native_download_counter_changes_digits_without_driving_the_page_clock() {
    use super::Presenter;
    use crate::page::{Output, host::tests::hosted_document, motion_tests, step};

    let document = motion_tests::test_document(r#"
        state high = false
        Text(high ? "8" : "2").font(size: 10).counter()
    "#);
    let page = motion_tests::hosted(hosted_document(&document, 1));
    let mut presenter = Presenter::default();
    let mut wakes = 0;
    for high in [false, true, false, true] {
        let packet = motion_tests::packet(Some(high), None);
        assert_eq!(step(page, Some(&packet), Output::Host).state, crate::DONE);
        let tree = crate::page::with_display(page, |s, labels| {
            wakes += usize::from(s.moves_on);
            presenter.collect_frame(s, 2., &mut None, Some(labels))
        }).flatten().unwrap();
        let digit = tree.nodes.iter().map(|(_, n)| n).find(|n| n.style.kind == 9).unwrap();
        assert_eq!(digit.name, if high { "8" } else { "2" });
        assert_ne!(digit.resource_instance, 0);
    }
    assert!(crate::free(page));
    assert_eq!(wakes, 0);
}

#[test]
fn counter_glyphs_use_one_line_of_tabular_digits_without_replacing_the_control() {
    use super::Presenter;
    use crate::page::{host::tests::hosted_document, motion_tests::test_document};

    let page = hosted_document(
        &test_document(
            r#"VStack {
        Text("25").font(size: 16).counter(count: 25)
        Text("00:06").counter(reversed: true)
        Text("42").monospaced().counter()
        Text("Ordinary")
    }"#,
        ),
        1,
    );
    let mut presenter = Presenter::default();
    let tree = crate::page::with_display(page, |s, labels| {
        presenter.collect_frame(s, 2., &mut None, Some(labels))
    })
    .flatten()
    .unwrap();
    let nodes: Vec<_> = tree
        .nodes
        .iter()
        .map(|(_, n)| n)
        .filter(|n| n.style.kind == 9)
        .collect();
    let [first, time, mono, ordinary] = nodes[..] else {
        panic!()
    };
    assert_eq!(ordinary.resource_instance, 0);
    for (node, text, tabular) in [(first, "25", true), (time, "00:06", true), (mono, "42", false)] {
        assert_eq!(node.name, text);
        assert_ne!(node.resource_instance, 0);
        let bytes = |instance| {
            let mut buf = [0; 256];
            let row = crate::page::element_into(page, instance, &mut buf);
            assert_eq!(row.state, crate::DONE);
            buf[..row.length].to_vec()
        };
        let glyphs = bytes(node.resource_instance);
        assert_eq!(glyphs.windows(6).any(|s| s == b"digits"), tabular);
        assert!(glyphs.windows(4).any(|s| s == [27, 0, 3, 1]));
        assert!(!glyphs.windows(2).any(|s| s == [131, 0]));
        assert!(bytes(node.instance).windows(2).any(|s| s == [131, 0]));
    }
    assert!(crate::free(page));
}

#[test]
fn only_changed_digits_roll_and_carries_keep_the_direction_of_the_whole_count() {
    use super::Presenter;
    use crate::page::{Output, host::tests::hosted_document, motion_tests, step};
    let document = motion_tests::test_document(r#"
        state high = false
        Text(high ? "1120" : "1119").counter()
    "#);
    let page = motion_tests::hosted(hosted_document(&document, 14));
    let mut presenter = Presenter::default();
    for (high, expected) in [(false, vec![]), (true, vec![0.6, 0.6]), (false, vec![-0.6, -0.6])] {
        let packet = motion_tests::packet(Some(high), None);
        assert_eq!(step(page, Some(&packet), Output::Host).state, crate::DONE);
        let tree = crate::page::with_display(page, |s, labels| {
            presenter.collect_frame(s, 2., &mut None, Some(labels))
        }).flatten().unwrap();
        let rolls: Vec<_> = presenter.previous.nodes.iter().zip(&tree.nodes)
            .filter_map(|((_, old), (_, new))| transition(old, new).map(|roll| roll.args[1]))
            .collect();
        assert_eq!(rolls, expected);
        presenter.previous = tree;
    }
    assert!(crate::free(page));
}

/// The labels and the rolls of a counter that goes from one text to the other, and how often the page asked for a frame.
#[cfg(test)]
fn turned(old: &str, new: &str, count: &str, host: u64) -> (Vec<String>, Vec<f64>, usize) {
    use super::Presenter;
    use crate::page::{Output, host::tests::hosted_document, motion_tests, step};
    let document = motion_tests::test_document(&format!(r#"
        state high = false
        Text(high ? "{new}" : "{old}").counter({count}).frame(width: 600)
    "#));
    let page = motion_tests::hosted(hosted_document(&document, host + old.encode_utf16().count() as u64));
    let mut presenter = Presenter::default();
    let (mut names, mut rolls, mut wakes) = (Vec::new(), Vec::new(), 0);
    for high in [Some(false), Some(true), None, None] {
        let packet = motion_tests::packet(high, None);
        assert_eq!(step(page, Some(&packet), Output::Host).state, crate::DONE);
        let tree = crate::page::with_display(page, |s, labels| {
            wakes += usize::from(s.moves_on);
            presenter.collect_frame(s, 2., &mut None, Some(labels))
        }).flatten().unwrap();
        rolls.extend(presenter.previous.nodes.iter().zip(&tree.nodes)
            .filter_map(|((_, old), (_, new))| transition(old, new).map(|roll| roll.args[1])));
        names = tree.nodes.iter().map(|(_, n)| n).filter(|n| n.style.kind == 9).map(|n| n.name.clone()).collect();
        presenter.previous = tree;
    }
    assert!(crate::free(page));
    (names, rolls, wakes)
}

#[test]
fn digits_roll_beside_letters_of_any_language_and_the_words_stay_whole() {
    for (old, new, pieces, rolls) in [
        ("3 comments", "4 comments", &["4", " comments"][..], &[0.6][..]),
        ("3 комментария", "4 комментария", &["4", " комментария"], &[0.6]),
        ("12 комментариев", "11 комментариев", &["1", "1", " комментариев"], &[-0.6]),
        ("3 ük", "4 ük", &["4", " ük"], &[0.6]),
        ("1\u{a0}239", "1\u{a0}240", &["1", "\u{a0}", "2", "4", "0"], &[0.6, 0.6]),
        ("\u{2212}123", "\u{2212}124", &["\u{2212}", "1", "2", "4"], &[-0.6]),
        ("3条评论", "4条评论", &["4", "条评论"], &[0.6]),
        ("3 टिप्पणियाँ", "4 टिप्पणियाँ", &["4", " टिप्पणियाँ"], &[0.6]),
        ("३ टिप्पणियाँ", "४ टिप्पणियाँ", &["४", " टिप्पणियाँ"], &[0.6]),
        ("e\u{301}3e\u{301}", "e\u{301}4e\u{301}", &["e\u{301}", "4", "e\u{301}"], &[0.6]),
        ("🇷🇺3👨‍👩‍👧", "🇷🇺4👨‍👩‍👧", &["🇷🇺", "4", "👨‍👩‍👧"], &[0.6]),
    ] {
        // The second host steps back inside a word, as a letter with marks does.
        for host in [1000, 2000] {
            if host == 2000 && !new.ends_with("टिप्पणियाँ") {
                continue;
            }
            let (names, found, wakes) = turned(old, new, "", host);
            assert_eq!(names, pieces, "{new}");
            assert_eq!(found, rolls, "{new}");
            assert_eq!(wakes, 0, "{new}");
        }
    }
}

#[test]
fn a_text_that_cannot_be_cut_stays_one_label() {
    for (old, new) in [
        ("3 تعليقات", "4 تعليقات"),
        ("٣ تعليقات", "٤ تعليقات"),
        ("3 תגובות", "4 תגובות"),
        ("\u{200f}3 a", "\u{200f}4 a"),
        ("3\u{fe0f}\u{20e3}é", "4\u{fe0f}\u{20e3}é"),
    ] {
        let (names, rolls, wakes) = turned(old, new, "", 1000);
        assert_eq!((names, rolls, wakes), (vec![new.to_owned()], vec![], 0), "{new}");
    }
    // A place that goes back between two pieces.
    assert_eq!(turned("1234é", "1235é", "", 2000).0, ["1235é"]);
}

#[test]
fn a_separate_count_rolls_and_never_divides_joined_letters() {
    let counted = |old: &str, new: &str, a: &str, b: &str| turned(old, new, &format!(r#"count: high ? "{b}" : "{a}""#), 1000);
    let (names, rolls, wakes) = counted("Ещё 12 тыс. é", "Ещё 13 тыс. é", "12 тыс.", "13 тыс.");
    assert_eq!(names, ["Ещё ", "1", "3", " ", "тыс", ".", " é"]);
    assert_eq!((rolls, wakes), (vec![0.6], 0));
    // The count ends inside a word, so the text stays whole.
    let (names, rolls, _) = counted("Уже 12раз", "Уже 13раз", "12р", "13р");
    assert_eq!((names, rolls), (vec!["Уже 13раз".to_owned()], vec![]));
}

#[test]
fn cuts_stand_only_between_whole_characters() {
    let parts = [
        "3", "12", "٣", "३", " ", "\u{a0}", ".", "\u{2212}", "é", "e\u{301}", "й", "и\u{306}", "क्षि", "टिप्पणी", "กำ", "한", "\u{1112}\u{1161}\u{11ab}",
        "👍🏽", "🇷🇺", "👨‍👩‍👧", "3\u{fe0f}\u{20e3}", "\u{301}", "\u{200d}", "\u{fe0f}", "🇷", "\u{0}", "𝟛", "ش", "ß",
    ];
    for a in parts {
        for b in parts {
            for c in parts {
                let text = format!("{a}{b}{c}");
                let mut ends: Vec<_> = loom_strings::characters(&text).map(str::len).scan(0, |at, n| { *at += n; Some(*at) }).collect();
                ends.pop();
                for whole in [true, false] {
                    let cuts = breaks(&text, whole);
                    assert!(cuts.iter().all(|cut| ends.contains(cut)), "{text:?} {cuts:?}");
                    for count in [text.as_str(), a, b, c] {
                        let pieces = loom_motion::segments(&text, count, &cuts);
                        assert_eq!(pieces.iter().map(|p| p.text.as_str()).collect::<String>(), text);
                    }
                }
            }
        }
    }
}

#[test]
fn tabular_digits_preserve_each_subpixel_phase_and_the_trailing_edge() {
    use super::Presenter;
    use crate::page::{host::tests::hosted_document, motion_tests::test_document};
    let page = hosted_document(
        &test_document(r#"Text("100%").counter().textAlign(.trailing)"#),
        14,
    );
    let mut presenter = Presenter::default();
    let tree = crate::page::with_display(page, |s, labels| {
        presenter.collect_frame(s, 2., &mut None, Some(labels))
    })
    .flatten()
    .unwrap();
    let text: Vec<_> = tree
        .nodes
        .iter()
        .map(|(_, n)| n)
        .filter(|n| n.style.kind == 9)
        .collect();
    assert_eq!(
        text.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(),
        ["1", "0", "0", "%"]
    );
    assert_eq!(
        text.iter().map(|n| n.style.args[4]).collect::<Vec<_>>(),
        [0., 0.25, 0., 0.25]
    );
    assert_eq!(
        text.iter().map(|n| n.style.frame[0]).collect::<Vec<_>>(),
        [280., 288., 296.5, 304.5]
    );
    assert!(crate::free(page));
}

#[test]
fn a_direct_page_asks_for_the_measured_ink_of_every_digit() {
    use super::Presenter;
    use crate::page::{host::tests::hosted_document, motion_tests::test_document, with_display};
    let page = hosted_document(&test_document(r#"Text("1:07").counter()"#), 14);
    for direct in [false, true] {
        let tree = with_display(page, |s, labels| {
            labels.direct = direct;
            Presenter::default().collect_frame(s, 2., &mut None, Some(labels))
        }).flatten().unwrap();
        let texts: Vec<_> = tree.nodes.iter().map(|(_, n)| n).filter(|n| n.style.kind == 9).collect();
        assert_eq!(texts.len(), 4);
        assert!(texts.iter().all(|n| (n.style.flags & super::SHAPED_TEXT != 0) == direct));
    }
    assert!(crate::free(page));
}

#[test]
fn reused_label_slots_replace_longer_rows_and_discard_missing_glyphs() {
    use crate::page::{
        element_into, host::tests::hosted_document, motion_tests::test_document, with_display,
    };
    let page = hosted_document(&test_document("Text(\"123\").counter()"), 14);
    let (first, last) = with_display(page, |_, labels| {
        labels.clear();
        (
            labels.keep(vec![1; 40]).unwrap(),
            labels.keep_copy(&[2; 20]).unwrap(),
        )
    })
    .unwrap();
    let slot = with_display(page, |_, labels| {
        labels.clear();
        labels.keep_copy(&[3, 4]).unwrap()
    })
    .unwrap();
    assert_eq!(slot, first);
    let mut buf = [0; 64];
    let answer = element_into(page, slot, &mut buf);
    assert_eq!(answer.state, crate::DONE);
    assert_eq!(&buf[..answer.length], [3, 4]);
    assert_eq!(element_into(page, last, &mut buf).state, crate::REFUSED);
    assert!(crate::free(page));
}

#[test]
fn counter_literals_share_a_label_and_digits_keep_their_own_carets() {
    use super::Presenter;
    use crate::page::{
        element_into, host::tests::hosted_document, motion_tests::test_document, with_display,
    };
    let page = hosted_document(&test_document(r#"Text("AB12").kerning(1.5).counter()"#), 14);
    let mut presenter = Presenter::default();
    let tree = with_display(page, |s, labels| {
        presenter.collect_frame(s, 2., &mut None, Some(labels))
    })
    .flatten()
    .unwrap();
    let parts = tree
        .nodes
        .iter()
        .map(|(_, n)| n)
        .filter(|n| n.style.kind == 9)
        .collect::<Vec<_>>();
    assert_eq!(
        parts.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(),
        ["AB", "1", "2"]
    );
    assert_eq!(parts[2].style.args[4], 0.25);
    for part in parts {
        let mut bytes = [0; 256];
        let row = element_into(page, part.resource_instance, &mut bytes);
        assert_eq!(row.state, crate::DONE);
        assert!(
            !bytes[..row.length]
                .windows(2)
                .any(|pair| pair == 271u16.to_le_bytes())
        );
    }
    assert!(crate::free(page));
}

#[test]
fn idle_roll_passes_only_the_static_ink_to_the_native_label() {
    use crate::page::{element_into, host::tests::hosted_document, motion_tests::test_document};
    let page = hosted_document(
        &test_document(r#"Text("—").roll(pending: false, at: 0, duration: 0, turns: 2)"#),
        14,
    );
    let tree = crate::page::with_display(page, |s, labels| {
        super::Presenter::default().collect_frame(s, 2., &mut None, Some(labels))
    })
    .flatten()
    .unwrap();
    let label = tree
        .nodes
        .iter()
        .map(|(_, n)| n)
        .find(|n| n.style.kind == 9)
        .unwrap();
    assert_eq!(label.name, "—");
    let mut buf = [0; 512];
    let row = element_into(page, label.instance, &mut buf);
    assert_eq!(row.state, crate::DONE);
    assert!(
        !buf[..row.length]
            .windows(2)
            .any(|s| s == 173u16.to_le_bytes())
    );
    assert!(crate::free(page));
}

#[test]
fn a_resting_roll_is_the_same_label_as_the_text_beside_it() {
    use crate::page::{host::tests::hosted_document, motion_tests::test_document};
    for smooth in [false, true] {
        let page = hosted_document(
            &test_document(&format!(r#"HStack(alignment: .top) {{
                Text("$3.00").font(size: 15).lineLimit(1).smoothFonts({smooth}).roll(pending: false, at: 0, turns: 2)
                Text("$3.00").font(size: 15).lineLimit(1).smoothFonts({smooth})
            }}"#)),
            14,
        );
        let tree = crate::page::with_display(page, |s, labels| {
            labels.direct = true;
            super::Presenter::default().collect_frame(s, 2., &mut None, Some(labels))
        })
        .flatten()
        .unwrap();
        let looks: Vec<_> = tree.nodes.iter().map(|(_, n)| &n.style).filter(|s| s.kind == 9)
            .map(|s| (s.flags, s.args, s.frame[1], s.frame[3])).collect();
        assert_eq!(looks.len(), 2);
        assert_eq!(looks[0], looks[1], "smooth {smooth}");
        assert!(crate::free(page));
    }
}

#[test]
fn pending_roll_keeps_the_currency_and_running_digits_settle_to_one_label() {
    use crate::page::{
        Output, element_into, host::tests::hosted_document, motion_tests::test_document, step,
    };
    for pending in [true, false] {
        let page = hosted_document(
            &test_document(&format!(
                r#"Text("€123").roll(pending: {pending}, at: 1, duration: 1, turns: 2)"#
            )),
            14,
        );
        let mut presenter = super::Presenter::default();
        let mut frame = |t: f64| {
            let time = [b"LPI0".as_slice(), &t.to_le_bytes()].concat();
            assert_eq!(step(page, Some(&time), Output::Advance).state, crate::DONE);
            let tree = crate::page::with_display(page, |s, labels| {
                presenter.collect_frame(s, 2., &mut None, Some(labels))
            })
            .flatten()
            .unwrap();
            let mut names = Vec::new();
            for (_, n) in &tree.nodes {
                if n.style.kind != 9 {
                    continue;
                }
                if n.resource_instance != 0 {
                    let mut bytes = [0; 512];
                    let row = element_into(page, n.resource_instance, &mut bytes);
                    assert_eq!(row.state, crate::DONE);
                    assert!(
                        !bytes[..row.length]
                            .windows(2)
                            .any(|s| s == 173u16.to_le_bytes())
                    );
                }
                names.push(n.name.clone());
            }
            names
        };
        assert_eq!(frame(0.5), ["€", "0", "0", "0"]);
        let halfway = frame(1.5);
        if pending {
            assert_eq!(halfway, ["€", "0", "0", "0"]);
        } else {
            assert_eq!(halfway[0], "€");
            assert_eq!(halfway.len(), 7);
            assert_eq!(frame(2.1), ["€123"]);
        }
        assert!(crate::free(page));
    }
}

#[test]
fn roll_start_uses_media_time_even_without_a_time_function_in_the_document() {
    use crate::page::{host::tests::hosted_document, motion_tests::test_document};
    let document = test_document(r#"Text("5").roll(at: 1, duration: 0.5)"#);
    for (host, expects_frames) in [(1, true), (3, false)] {
        let page = hosted_document(&document, host);
        assert_eq!(
            crate::with_page_snapshot(page, |s| s.moves_on),
            Some(expects_frames)
        );
        assert!(crate::free(page));
    }
}
