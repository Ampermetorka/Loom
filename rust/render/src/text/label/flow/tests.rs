use super::*;
use crate::text::label::{Clusters, Label, Letter, Line, Look, Mark, Missing, Source, Span};
use crate::text::line_fit::Reading;
use std::sync::OnceLock;

pub(in crate::text::label) fn held(text: &str) -> Label {
    let units: Vec<u16> = text.encode_utf16().collect();
    let letters: Vec<_> = (0..units.len() as isize)
        .map(|location| Letter { location, length: 1, advance: 10., color: false })
        .collect();
    let breaks: Vec<isize> = (1..=units.len() as isize)
        .filter(|&end| {
            matches!(units[end as usize - 1], 0x20 | 0x0a) || end as usize == units.len()
        })
        .collect();
    let mut readings: Vec<Reading> = Vec::new();
    for (at, letter) in text.chars().enumerate() {
        let level = isize::from(letter.is_ascii_uppercase());
        match readings.last_mut() {
            Some(last) if last.level == level => last.end = at as isize + 1,
            _ => readings.push(Reading { end: at as isize + 1, level, paragraph: 0 }),
        }
    }
    if readings.iter().all(|reading| reading.level == 0) {
        readings.clear();
    }
    let looks = [Look { ascent: 8., descent: 2., ..Look::default() }];
    let source = Source {
        offset: 0,
        same: 0,
        first: 0,
        units: &units,
        letters: &letters,
        spans: &[Span { end: units.len() as isize, style: 0 }],
        looks: &looks,
        breaks: &breaks,
        fallback: &[],
        readings: &readings,
    };
    Label::open(None, source).unwrap()
}

type Marker = fn(isize, bool) -> Result<Mark<'static>, Missing>;

fn ellipsis(_: isize, _: bool) -> Result<Mark<'static>, Missing> {
    static LINE: OnceLock<Line> = OnceLock::new();
    let line = LINE.get_or_init(|| held("…").line(0, 1, true).unwrap());
    Ok(Mark { line, looks: &[] })
}

pub(in crate::text::label) fn with(
    text: &str,
    run: impl Fn(&mut Clusters<'_, 'static, Marker>) -> Result<(), Missing>,
) {
    let label = held(text);
    let mut mark: Marker = ellipsis;
    loop {
        let mut source = Clusters { label: &label, mark: &mut mark, held: None, fitting: 0 };
        match run(&mut source) {
            Ok(()) => return,
            Err(Missing::Letters(wanted)) => {
                let letters: Vec<_> = (wanted.start..wanted.start + wanted.length)
                    .map(|location| Letter { location, length: 1, advance: 10., color: false })
                    .collect();
                label.supply(wanted, &letters);
            }
            Err(missing) => panic!("{missing:?}"),
        }
    }
}

fn shown<S: FlowSource>(source: &S, lines: &[S::Line]) -> Vec<(isize, isize, f64)> {
    lines
        .iter()
        .map(|line| {
            let measure = source.measure(line);
            (measure.start, measure.length, measure.ink())
        })
        .collect()
}

fn options(length: isize, limit: isize, width: f64, quote: bool) -> Options {
    Options { length, limit, width, line_height: 20., spacing: 2., quote, ..Options::default() }
}

fn wrapping(width: f64, limit: isize, truncation: u8, clips: bool) -> Wrap {
    Wrap { width, indent: 0., limit, start: 0, done: 0, truncation, clips }
}

#[test]
fn a_wrap_takes_whole_words_and_cuts_only_its_last_allowed_line() {
    with("aaa bbb ccc ddd", |source| {
        let mut all = Wrapped::default();
        wrap(source, wrapping(35., isize::MAX, 0, false), &mut all)?;
        assert_eq!(
            shown(source, &all.lines),
            [(0, 4, 30.), (4, 4, 30.), (8, 4, 30.), (12, 3, 30.)]
        );
        assert!(!all.truncated && all.source.is_none());
        let mut cut = Wrapped::default();
        wrap(source, wrapping(35., 2, 0, false), &mut cut)?;
        assert_eq!(shown(source, &cut.lines), [(0, 4, 30.), (4, 11, 30.)]);
        assert!(cut.truncated);
        assert_eq!(shown(source, cut.source.as_slice()), [(4, 11, 110.)]);
        let mut clipped = Wrapped::default();
        wrap(source, wrapping(35., 2, 0, true), &mut clipped)?;
        assert_eq!(shown(source, &clipped.lines), [(0, 4, 30.), (4, 4, 30.)]);
        assert!(clipped.truncated && clipped.source.is_none());
        Ok(())
    });
}

#[test]
fn a_wrap_indents_its_first_line_and_goes_on_after_kept_lines() {
    with("aaa bbb ccc", |source| {
        let mut all = Wrapped::default();
        wrap(source, Wrap { indent: 40., ..wrapping(75., isize::MAX, 0, false) }, &mut all)?;
        assert_eq!(shown(source, &all.lines), [(0, 4, 30.), (4, 7, 70.)]);
        let mut rest = Wrapped::default();
        let kept = Wrap { indent: 40., start: 4, done: 1, ..wrapping(75., 2, 0, false) };
        wrap(source, kept, &mut rest)?;
        assert_eq!(shown(source, &rest.lines), [(4, 7, 70.)]);
        assert!(!rest.truncated);
        Ok(())
    });
}

#[test]
fn a_hard_break_ends_the_last_wrapped_line_with_the_mark_and_a_wide_mark_leaves_the_line() {
    with("ab\ncd ef", |source| {
        let mut cut = Wrapped::default();
        wrap(source, wrapping(75., 1, 0, false), &mut cut)?;
        assert!(cut.truncated);
        let line = &cut.lines[0];
        assert_eq!((line.row.cut, line.row.length, line.row.width), (true, 2, 30.));
        let mut narrow = Wrapped::default();
        wrap(source, wrapping(5., 1, 1, false), &mut narrow)?;
        assert_eq!(shown(source, &narrow.lines), [(0, 1, 10.)]);
        assert!(!narrow.lines[0].row.cut && narrow.truncated);
        Ok(())
    });
}

#[test]
fn balancing_finds_the_narrowest_width_of_the_same_line_count() {
    with("aaa bbb ccc ddd", |source| {
        assert_eq!(balanced(source, 135.)?, 70.);
        assert_eq!(balanced(source, 500.)?, 500.);
        assert_eq!(balanced(source, f64::MAX)?, f64::MAX);
        Ok(())
    });
}

#[test]
fn a_quote_insets_its_lines_and_boxes_them_together() {
    with("aa\nbb cc\ndd", |source| {
        let blocks =
            [Block { start: 3, length: 6, id: 0, padding: 4., trailing: 20., ..Block::default() }];
        let options = options(11, 0, 68., true);
        let mut laid = Quoted::default();
        quoted(source, &options, &blocks, 0, &mut laid)?;
        assert_eq!(
            shown(source, &laid.lines),
            [(0, 3, 20.), (3, 3, 20.), (6, 3, 20.), (9, 2, 20.)]
        );
        assert!(laid.source.is_none());
        assert_eq!(laid.origins[1][0], 8.);
        assert_eq!(laid.boxes.len(), 1);
        assert_eq!((laid.boxes[0].start, laid.boxes[0].index), (3, 0));
        Ok(())
    });
}

#[test]
fn a_paragraph_cuts_its_last_allowed_line_within_the_reserved_room() {
    with("aaa bbb ccc ddd", |source| {
        let mut laid = Paragraph::default();
        paragraph(source, &options(15, 2, 75., false), &[], 30., 0, &mut laid)?;
        assert_eq!(laid.rows.len(), 2);
        assert_eq!((laid.rows[0].start, laid.rows[0].length, laid.rows[0].last), (0, 8, false));
        assert_eq!((laid.rows[1].start, laid.rows[1].length, laid.rows[1].last), (8, 7, true));
        assert!(!laid.truncated);
        let mut cut = Paragraph::default();
        paragraph(source, &options(15, 1, 75., false), &[], 30., 0, &mut cut)?;
        assert_eq!((cut.rows.len(), cut.truncated), (1, true));
        assert_eq!((cut.rows[0].line.row.cut, cut.rows[0].width), (true, 40.));
        Ok(())
    });
}

#[test]
fn a_paragraph_reads_each_line_by_its_first_letter_and_the_last_by_all_of_them() {
    with("aa AB cc", |source| {
        let mut laid = Paragraph::default();
        paragraph(source, &options(8, 1, 200., false), &[], 0., 0, &mut laid)?;
        assert!(laid.rows[0].rtl);
        let mut free = Paragraph::default();
        paragraph(source, &options(8, 0, 200., false), &[], 0., 0, &mut free)?;
        assert!(!free.rows[0].rtl);
        Ok(())
    });
}
