use super::*;
use crate::text::{
    block_layout::Options,
    label::flow::{self, Wrap, Wrapped, tests::with},
    label::walk::LineSource,
};

fn range(location: isize, length: isize) -> Range {
    Range { location, length }
}

fn options(length: isize, width: f64, flush: f64) -> Options {
    Options { length, width, line_height: 20., spacing: 2., flush, ..Options::default() }
}

#[test]
fn a_range_across_reading_directions_is_boxed_where_its_letters_show() {
    with("ab CD ef", |source| {
        let line = source.line(0, 8)?;
        let wanted = range(1, 3);
        assert_eq!(spans(source, &line, wanted, false), [[10., 30.], [40., 50.]]);
        assert_eq!(segments(source, &line, &[wanted, range(0, 2)]), [[10., 40.], [0., 20.]]);
        let at = [Placed { line: &line, x: 100., y: 50. }];
        let found = frames(source, &at, &[wanted, range(20, 1)]);
        assert_eq!(
            found,
            [
                Area { want: 0, line: 0, rect: [110., 42., 20., 10.] },
                Area { want: 0, line: 0, rect: [140., 42., 10., 10.] },
            ]
        );
        let found = carets(source, &line);
        assert_eq!((found.len(), found[0], found[1]), (9, [0., 0.], [10., 10.]));
        Ok(())
    });
}

#[test]
fn a_picture_sits_on_its_letters_and_a_range_outside_the_lines_has_none() {
    with("abc", |source| {
        let line = source.line(0, 3)?;
        let at = [Placed { line: &line, x: 100.5, y: 50. }];
        assert_eq!(
            media(source, &at, &[range(1, 1), range(7, 1)], false),
            [Some([109., 40., 14., 14.]), None]
        );
        Ok(())
    });
}

#[test]
fn the_widest_line_counts_its_spaces_but_not_its_break() {
    with("aaaa bb\nc", |source| {
        let mut laid = Wrapped::default();
        let wrap = Wrap {
            width: 45.,
            indent: 0.,
            limit: isize::MAX,
            start: 0,
            done: 0,
            truncation: 0,
            clips: false,
        };
        flow::wrap(source, wrap, &mut laid)?;
        let lines: Vec<_> = laid.lines.iter().collect();
        assert_eq!(widest(source, &lines)?, 50.);
        Ok(())
    });
}

#[test]
fn rules_and_pictures_come_from_the_runs_of_each_line() {
    with("aa bb", |source| {
        let mut laid = Paragraph::default();
        flow::paragraph(source, &options(5, 200., 0.), &[], 0., 0, &mut laid)?;
        let [x, y] = [laid.rows[0].x, laid.rows[0].y];
        let runs = [
            Styled { range: range(0, 2), strikethrough: true, underline: true, cap_height: 5. },
            Styled { range: range(3, 2), strikethrough: true, underline: false, cap_height: 5. },
        ];
        let marks = Marks {
            runs: &runs,
            embedded: &[range(1, 1)],
            underlined: &[],
            undecorated: &[],
            width: 200.,
            line_height: 20.,
            scale: None,
        };
        let found = decorations(source, &laid, &marks);
        assert_eq!(
            found.embedded,
            [Embedded { index: 0, line: 0, range: range(1, 1), rect: [9. + x, y - 10., 14., 14.] }]
        );
        assert_eq!(
            found.rules,
            [
                Rule {
                    strikethrough: false,
                    run: 0,
                    line: 0,
                    range: range(0, 2),
                    rect: [0., 0., 20., 20.]
                },
                Rule {
                    strikethrough: true,
                    run: 1,
                    line: 0,
                    range: range(3, 2),
                    rect: [30., 0., 20., 5.]
                },
            ]
        );
        Ok(())
    });
}

#[test]
fn text_boxes_follow_the_lines_and_covers_follow_where_they_are_drawn() {
    with("aa bb", |source| {
        let mut laid = Paragraph::default();
        flow::paragraph(source, &options(5, 35., 1.), &[], 0., 0, &mut laid)?;
        assert_eq!(laid.rows.len(), 2);
        let top = |line: usize| laid.rows[line].y - 18.;
        let drawing = Drawing {
            width: 100.,
            line_height: 20.,
            box_width: 100.,
            right_to_left_inset: 0.,
            top_trailing: Some([15., laid.rows[0].y + 20.]),
        };
        let wanted = [range(1, 3)];
        assert_eq!(
            text_areas(source, &laid, &drawing, &wanted),
            [
                Area { want: 0, line: 0, rect: [10. + laid.rows[0].x, top(0), 20., 22.] },
                Area { want: 0, line: 1, rect: [laid.rows[1].x, top(1), 10., 22.] },
            ]
        );
        assert_eq!(
            cover_areas(source, &laid, &drawing, &wanted),
            [
                Area { want: 0, line: 0, rect: [75. + laid.rows[0].x, top(0), 20., 22.] },
                Area { want: 0, line: 1, rect: [80. + laid.rows[1].x, top(1), 10., 22.] },
            ]
        );
        Ok(())
    });
}
