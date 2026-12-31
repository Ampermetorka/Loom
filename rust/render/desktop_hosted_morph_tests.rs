use super::desktop_morph_tests::{Screen, open_size, picture};
use super::super::{desktop_rows::{Cut, Flow, Inset, rows}, desktop_text, resources::Row};
use super::{Drawn, Face, Frame, Moving, Pose, ShapedText, Shown, Span, TableRange, letters, text};
use loom_render::{
    page_text::host_text::{HostTextEntry, HostTextFont, HostTextLayout, HostTextPiece, HostTextStep},
    runtime::{PageEvent, Size, SlotId, StateInput},
};
use std::ops::Range;

struct Layout {
    source: String,
    host: HostTextLayout,
    block: ShapedText,
    rows: Vec<Row>,
}

impl Layout {
    fn new(source: &str, bold: usize, size: f32, width: f64, limit: usize) -> Self {
        let face = Face { family: ".SystemUIFont", size, weight: 400., flags: 0, color: 0x000000ff };
        let name = Face { color: 0xff0000ff, weight: 700., ..face };
        let spans: Vec<_> = [(0..bold, name), (bold..source.len(), face)].into_iter()
            .filter(|(range, _)| !range.is_empty())
            .map(|(range, face)| Span {
                bytes: TableRange { start: range.start as u32, count: range.len() as u32 },
                face, gap: 0., kern: 0., attachment: None,
            }).collect();
        let (rows, _, _, _, _) = rows(&mut Default::default(), source, &spans, face, width, Inset::First(0.), limit, Cut::End, Flow::Shaped).unwrap();
        let block = ShapedText::prepare(source, face, &spans, &rows).unwrap();
        let id = block.handle();
        let ascent = f64::from(text::loom_text_ascent(id));
        let height = (ascent + f64::from(text::loom_text_descent(id))).ceil();
        let mut steps = Vec::new();
        let mut widest = 0_f64;
        for (i, row) in rows.iter().enumerate() {
            let line = i as u32;
            widest = widest.max(block.measured_line(line, false).unwrap().width);
            let mut add = |value: &str, style: Face<'_>, start: u32, end: u32| {
                let font = HostTextFont { family: style.family.into(), size: style.size.into(), weight: style.weight.into(), features: String::new() };
                steps.push(HostTextStep::Letters(HostTextPiece {
                    text: value.into(), font, kern: 0., flags: 0,
                    color: Some([if style.color == name.color { 1. } else { 0. }, 0., 0., 1.]),
                    ink_changes: Vec::new(),
                    x: text::loom_text_extent(id, line, start, end).left.into(),
                    baseline: ascent + i as f64 * height,
                }));
            };
            let stop = row.cut.map_or(row.bytes.start + row.bytes.count, |cut| cut.start);
            for span in &spans {
                let start = span.bytes.start.max(row.bytes.start);
                let end = (span.bytes.start + span.bytes.count).min(stop);
                if start < end {
                    add(&source[start as usize..end as usize], span.face, start, end);
                }
            }
            if let Some(cut) = row.cut {
                add("…", face, cut.start, cut.start + cut.count);
            }
        }
        let host = HostTextLayout {
            size: Size { width: widest.ceil(), height: height * rows.len() as f64 },
            baseline: Some(ascent), lines: rows.len() as u32, steps,
        };
        assert!(host.validate());
        Self { source: source.into(), host, block, rows }
    }

    fn plain(source: &str) -> Self {
        Self::new(source, 0, 20., 1000., usize::MAX)
    }

    fn long(source: &str) -> Self {
        Self::new(source, 0, 10., 280., usize::MAX)
    }

    fn rect(&self, bytes: Range<usize>) -> Frame {
        let line = self.rows.partition_point(|row| row.bytes.start as usize <= bytes.start) - 1;
        let extent = text::loom_text_extent(self.block.handle(), line as u32, bytes.start as u32, bytes.end as u32);
        let height = self.host.size.height / self.rows.len() as f64;
        Frame { x: extent.left.into(), width: f64::from(extent.right - extent.left), y: height * line as f64, height }
    }
}

fn words(n: usize, word: &str) -> String {
    (0..n).map(|i| format!("{word}{i}")).collect::<Vec<_>>().join(" ")
}

fn check_position(old: &Layout, new: &Layout, from: usize, to: usize, pose: Pose) {
    let a = old.rect(from..from + 1);
    let b = new.rect(to..to + 1);
    assert_eq!(pose.opacity, 1.);
    assert!((b.x + pose.x - a.x).abs() <= 1.);
    assert!((b.y + pose.y - a.y).abs() <= 0.01);
}

fn open(modifiers: &str, test: impl FnOnce(&mut Screen<'_>)) {
    let source = format!(r#"state text = nil
VStack(spacing: 0, alignment: .leading) {{ Text(spans: text).contentTransition("textMorph"){modifiers}.id("text"); Spacer() }}.fillWidth().fillHeight()"#);
    open_size(&source, Size { width: 320., height: 520. }, false, test);
}

impl Screen<'_> {
    fn register(&mut self, layout: &Layout, revision: i64, now: f64) {
        let ids: Vec<_> = (1..=revision).map(|i| format!("chat/message.v{i}")).collect();
        let id = ids.last().unwrap();
        self.page.set_host_texts(&ids.iter().map(String::as_str).collect::<Vec<_>>());
        self.page.put_host_text_layouts(vec![(id.clone(), revision, HostTextEntry::Ready(layout.host.clone()))]);
        let span = [("gen", StateInput::Int(revision)), ("host", StateInput::Text(id)), ("text", StateInput::Text(&layout.source))];
        let value = [StateInput::Record(&span)];
        self.frame(now, &[PageEvent::Set(SlotId(0), StateInput::List(&value))]);
        let snapshot = self.page.snapshot().unwrap();
        assert!(matches!(snapshot.layout.host_text_layouts.get(id, revision), Some(HostTextEntry::Ready(_))));
    }

    fn hosted(&self) -> &Moving {
        let moving = self.morph();
        assert!(moving.source.host.is_some());
        assert!(self.native.labels.entries.values().next().unwrap().target.host.is_some());
        moving
    }

    fn at_rest(&self) -> bool {
        self.native.labels.entries.values().all(|label| label.moving.is_none())
    }
}

#[test]
fn kept_letters_start_where_they_stood_and_new_ones_fade_in() {
    open("", |screen| {
        let old = Layout::plain("at nine");
        let new = Layout::plain("at about nine");
        screen.register(&old, 1, 0.);
        screen.register(&new, 2, 1.);
        let moving = screen.hosted();
        let Drawn::Letters { new: side, .. } = &moving.drawn else { panic!("expected letters") };
        assert_eq!(side.bytes(), letters("at about nine").unwrap());
        let start = moving.at(1.);
        assert_eq!(start.len(), 6);
        for step in &start {
            let Shown::New(i) = step.shown else { panic!("expected kept letter") };
            let at = side.letters[i].bytes.start;
            check_position(&old, &new, if at < 2 { at } else { at - 6 }, at, step.pose);
        }
        assert!(start.last().unwrap().pose.x < -20.);
        let middle = moving.at(1.2);
        assert_eq!(middle.len(), 11);
        assert_eq!(middle.iter().filter(|s| s.pose.opacity > 0. && s.pose.opacity < 1.).count(), 5);
        screen.frame(1.2, &[]);
        screen.hosted();
        screen.frame(1.5, &[]);
        assert!(screen.at_rest());
    });
}

#[test]
fn every_styled_piece_gives_its_own_letters() {
    open("", |screen| {
        let styled = |name: &str, rest: &str| Layout::new(&format!("{name}{rest}"), name.len(), 20., 90., usize::MAX);
        let new = styled("Irina", " сказал: да");
        screen.register(&styled("Ira", " сказал: да"), 1, 0.);
        screen.register(&new, 2, 1.);
        let moving = screen.hosted();
        let Drawn::Letters { new: side, .. } = &moving.drawn else { panic!("expected styled letters") };
        assert!(new.host.lines > 1);
        assert_eq!(side.bytes(), letters("Irina сказал: да").unwrap());
        for letter in &side.letters {
            let rect = new.rect(letter.bytes.clone());
            assert!((letter.middle() - rect.x - rect.width / 2.).abs() <= 1.);
            assert!((rect.y..=rect.y + rect.height).contains(&letter.center));
        }
        assert!(moving.at(1.).iter().filter(|s| matches!(s.shown, Shown::New(_)) && s.pose.opacity == 1.).count() >= 9);
        screen.register(&styled("שלום", "!"), 3, 2.);
        let Drawn::Letters { new: side, .. } = &screen.hosted().drawn else { panic!("expected right-to-left letters") };
        let target = &screen.native.labels.entries.values().next().unwrap().target;
        let mut logical = Vec::new();
        let mut start = 0;
        for row in target.rows() {
            for bytes in side.bytes().into_iter().filter(|bytes| row.contains(&bytes.start)) {
                logical.push(start + bytes.start - row.start..start + bytes.end - row.start);
            }
            start += row.len();
        }
        assert_eq!(logical, letters("שלום!").unwrap());
    });
}

#[test]
fn an_interrupted_morph_goes_on_from_the_shown_letters() {
    open(".frame(width: 200)", |screen| {
        let first = Layout::plain("Follow");
        screen.register(&first, 1, 0.);
        screen.register(&Layout::plain("Following"), 2, 1.);
        let steps = screen.hosted().at(1.15);
        screen.register(&first, 3, 1.15);
        let leaving: Vec<_> = screen.hosted().at(1.15).iter().filter(|s| matches!(s.shown, Shown::Old(_))).map(|s| s.pose.opacity).collect();
        assert!(leaving.iter().copied().eq(steps[steps.len() - 3..].iter().map(|s| s.pose.opacity)));
        assert!(leaving.iter().all(|&opacity| opacity > 0. && opacity < 1.));
    });
}

#[test]
fn one_changed_word_of_a_long_message_leaves_the_rest_in_place() {
    open("", |screen| {
        let head = words(70, "word");
        let tail = words(70, "tail");
        let start = head.len() + 1;
        let old = Layout::long(&format!("{head} old {tail}"));
        let new = Layout::long(&format!("{head} new {tail}"));
        screen.register(&old, 1, 0.);
        screen.register(&new, 2, 1.);
        let moving = screen.hosted();
        let Drawn::Letters { kept, .. } = &moving.drawn else { panic!("expected unchanged ranges") };
        let steps = moving.at(1.);
        assert!(new.host.lines > 10);
        assert!(steps.len() < 40);
        let mut covered = vec![false; new.source.len()];
        let mut before = Vec::new();
        for step in steps {
            let Shown::Kept(i) = step.shown else { continue };
            let bytes = &kept.letters[i].bytes;
            if bytes.len() > 1 {
                covered[bytes.clone()].fill(true);
                if bytes.end <= start { before.push(step.pose); }
                check_position(&old, &new, bytes.start, bytes.start, step.pose);
            }
        }
        assert!(new.source.bytes().enumerate().all(|(i, b)| covered[i] || (start - 1..start + 4).contains(&i) || b == b' '));
        assert_eq!(before, [Pose::REST]);
        screen.frame(1.6, &[]);
        assert!(screen.at_rest());
    });
}

#[test]
fn a_long_message_that_is_replaced_changes_line_by_line() {
    open("", |screen| {
        let from = Layout::long(&words(130, "word"));
        let to = Layout::long(&words(130, "other"));
        screen.register(&from, 1, 0.);
        screen.register(&to, 2, 1.);
        let moving = screen.hosted();
        let Drawn::Lines { old, new, .. } = &moving.drawn else { panic!("expected line bands without fill fades") };
        assert_eq!([old.len(), new.len()], [from.rows.len(), to.rows.len()]);
        let steps = moving.at(1.13);
        let leaving: Vec<_> = steps.iter().filter(|s| matches!(s.shown, Shown::Old(_))).map(|s| s.pose.opacity).collect();
        let entering: Vec<_> = steps.iter().filter(|s| !matches!(s.shown, Shown::Old(_))).map(|s| s.pose.opacity).collect();
        assert!(leaving.is_sorted());
        assert_eq!(leaving.last(), Some(&1.));
        assert!(entering.iter().rev().is_sorted());
        assert!(!entering.is_empty());
    });
}

#[test]
fn a_shortened_excerpt_keeps_its_letters_and_its_ellipsis() {
    open("", |screen| {
        let rest = format!(" title of a message {}", words(200, "word"));
        let excerpt = |prefix| Layout::new(&format!("{prefix}{rest}"), 0, 20., 150., 1);
        screen.register(&excerpt("A long"), 1, 0.);
        screen.register(&excerpt("Another long"), 2, 1.);
        let moving = screen.hosted();
        let Drawn::Letters { new, is_whole: true, .. } = &moving.drawn else { panic!("expected whole letter morph with fill fades") };
        assert!(moving.at(1.).iter().filter(|s| matches!(s.shown, Shown::New(_)) && s.pose.opacity == 1.).count() >= 4);
        let rested: Vec<_> = moving.at(1.6).iter().map(|s| s.pose).collect();
        assert_eq!(rested, vec![Pose::REST; new.letters.len()]);
        let mark = new.letters.last().unwrap();
        let target = &screen.native.labels.entries.values().next().unwrap().target;
        assert_eq!(&target.value[mark.bytes.clone()], "…");
        assert_eq!(mark.left, new.letters.iter().map(|letter| letter.left).reduce(f64::max).unwrap());
    });
}

#[test]
fn boxes_that_the_mac_does_not_split_change_at_once() {
    use desktop_text::{PageTextImage, PageTextImageRequest, loom_host_page_text_images, loom_host_page_text_images_source};
    extern "C" fn emoji(_: safer_ffi::prelude::char_p::Raw, _: u64, query: PageTextImageRequest) {
        let image = PageTextImage { width: 20., height: 20., in_line: true, ..Default::default() };
        loom_host_page_text_images(query.width, query.height, 0, c"1".into(), [image].as_slice().into());
    }
    for case in 0..3 {
        open("", |screen| {
            let mut old = Layout::plain("at nine");
            let mut new = Layout::plain("at about nine");
            let cover = HostTextStep::Cover {
                rect: Frame { x: 0., y: 0., width: 20., height: 20. },
                color: Some([0., 0., 0., 1.]),
            };
            match case {
                0 => old.host.steps.push(cover),
                1 => new.host.steps.push(cover),
                _ => {}
            }
            screen.register(&old, 1, 0.);
            if case == 2 { loom_host_page_text_images_source(Some(emoji)); }
            screen.register(&new, 2, 1.);
            if case == 2 {
                loom_host_page_text_images_source(None);
                assert!(!screen.native.host_images.is_empty());
            }
            assert!(screen.at_rest());
        });
    }
}

#[test]
fn reduced_motion_and_a_new_layout_of_the_same_text_do_not_morph() {
    open("", |screen| {
        let old = Layout::plain("at nine");
        screen.register(&old, 1, 0.);
        screen.register(&Layout::new("at nine", 0, 22., 1000., usize::MAX), 2, 1.);
        assert!(screen.at_rest());
        screen.register(&Layout::plain("at about nine"), 3, 2.);
        screen.hosted();
        screen.register(&Layout::plain("at about nine"), 4, 2.1);
        assert!(screen.at_rest());
        screen.surface.reduces_motion = true;
        screen.register(&old, 5, 3.);
        assert!(screen.at_rest());
    });
}

fn drawn_at(layouts: fn() -> [Layout; 2], time: f64, is_wanted: fn([u8; 4]) -> bool) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let source = r##"state text = nil
VStack(spacing: 0, alignment: .leading) { Text(spans: text).contentTransition("textMorph").id("text"); Spacer() }.fillWidth().fillHeight().background("#ffffff")"##;
    open_size(source, Size { width: 320., height: 520. }, false, |screen| {
        let [old, new] = layouts();
        screen.register(&old, 1, 0.);
        screen.register(&new, 2, 1.);
        screen.frame(time, &[]);
        let (width, _, pixels) = picture(screen);
        let places = pixels.chunks_exact(4).enumerate().filter(|(_, p)| is_wanted([p[0], p[1], p[2], p[3]]));
        found = places.map(|(at, _)| (at % width, at / width)).collect();
    });
    found
}

fn is_dark([r, g, b, a]: [u8; 4]) -> bool {
    a > 100 && r < 100 && g < 100 && b < 100
}

#[test]
fn a_message_is_drawn_on_its_way_to_its_new_words() {
    fn longer() -> [Layout; 2] {
        [Layout::plain("at nine"), Layout::plain("at about nine")]
    }
    fn shorter() -> [Layout; 2] {
        [Layout::plain("at about nine"), Layout::plain("at nine")]
    }
    let end = |layouts, time| drawn_at(layouts, time, is_dark).into_iter().map(|(x, _)| x).max().unwrap();
    let before = end(shorter, 3.);
    let after = end(longer, 3.);
    assert!(after > before + 30, "{before} {after}");
    assert!(end(longer, 1.).abs_diff(before) <= 1);
    let middle = end(longer, 1.04);
    assert!(middle > before + 3 && middle < after - 3, "{before} {middle} {after}");
}

#[test]
fn a_mark_under_the_old_text_fades_away() {
    fn marked() -> [Layout; 2] {
        let mut old = Layout::plain("at nine");
        old.host.steps.insert(0, HostTextStep::Fill {
            rect: Frame { x: 0., y: 2., width: 40., height: 3. },
            color: Some([1., 0., 0., 1.]),
        });
        [old, Layout::plain("at about nine")]
    }
    let reds = |time| drawn_at(marked, time, |[r, g, b, a]| a > 200 && r > 200 && g < 80 && b < 80).len();
    assert!(reds(1.) > 80, "{}", reds(1.));
    assert_eq!(reds(3.), 0);
}

#[test]
fn leaving_lines_are_cut_at_the_new_frame() {
    fn fewer() -> [Layout; 2] {
        let old = Layout::new("one two three", 0, 20., 50., usize::MAX);
        assert!(old.host.lines > 1);
        [old, Layout::plain("one")]
    }
    let lowest = drawn_at(fewer, 1., is_dark).into_iter().map(|(_, y)| y).max().unwrap();
    let mut height = 0.;
    open("", |_| height = Layout::plain("one").host.size.height);
    assert!((lowest as f64) < height.ceil(), "{lowest} {height}");
}
