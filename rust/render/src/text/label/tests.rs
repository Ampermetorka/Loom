use super::*;

fn held(advances: &[f64], parts: &[Reading]) -> Label {
    let units = vec![97; advances.len()];
    let letters: Vec<_> = advances
        .iter()
        .enumerate()
        .map(|(location, &advance)| Letter { location: location as isize, length: 1, advance, color: false })
        .collect();
    let looks = [Look { attached: true, ..Look::default() }];
    open(&units, &letters, &[Span { end: advances.len() as isize, style: 0 }], &looks, &[], parts)
}

fn open(units: &[u16], letters: &[Letter], spans: &[Span], looks: &[Look], breaks: &[isize], readings: &[Reading]) -> Label {
    let source = Source { offset: 0, units, letters, spans, looks, breaks, fallback: &[], readings };
    Label::open(None, source).unwrap().0
}

fn turned() -> [Reading; 2] {
    [Reading { end: 1, level: 0, paragraph: 0 }, Reading { end: 3, level: 1, paragraph: 1 }]
}

#[test]
fn a_line_reads_the_direction_of_its_paragraph_with_its_levels() {
    let text = held(&[0.; 3], &turned());
    let found = text.line(0, 2, true).unwrap();
    assert_eq!((found.rtl, found.levels), (false, vec![0, 1]));
    assert!(text.line(1, 2, true).unwrap().rtl);
    let short = held(&[0.; 3], &turned()[..1]).line(0, 2, true).unwrap();
    assert_eq!((short.rtl, short.levels, short.row.logical), (false, vec![], 2));
}

#[test]
fn an_empty_line_of_a_right_to_left_paragraph_still_reads_right_to_left() {
    let text = held(&[0.; 3], &turned());
    assert!(text.line(1, 0, true).unwrap().rtl);
    assert!(text.line(2, 0, false).unwrap().rtl);
    assert!(held(&[], &turned()).line(1, 0, true).unwrap().placed.is_empty());
}

#[test]
fn a_cut_keeps_the_mark_after_the_clusters_that_fit() {
    let text = held(&[6., 6.], &[]);
    let looks = [Look::default(); 4];
    let mark = held(&[2.], &[]).line(0, 1, true).unwrap();
    let cut = text.cut(&text.line(0, 2, true).unwrap(), 8., &Mark { line: &mark, looks: &looks }, 0);
    assert_eq!((cut.row.cut_start, cut.row.cut_end, cut.row.width, cut.row.logical), (1, 2, 8., 1));
    assert_eq!(cut.placed.len(), 2);
    assert_eq!((cut.placed[1].style, cut.placed[1].token), (1, true));
    assert_eq!((cut.row.location, cut.row.length, cut.row.cut), (0, 2, true));
}

#[test]
fn the_breaks_of_the_host_allow_only_their_ends() {
    let letters = [Letter { location: 0, length: 1, advance: 0., color: false }];
    let spans = [Span { end: 1, style: 0 }];
    let text = open(&[9], &letters, &spans, &[Look::default()], &[1], &[]);
    assert!(text.tabs);
    assert_eq!(text.clusters[0].allowed, 1);
    let text = open(&[97], &letters, &spans, &[Look::default()], &[], &[]);
    assert_eq!((text.tabs, text.clusters[0].allowed), (false, 0));
}

#[test]
fn whitespace_is_the_unicode_white_space_set() {
    let found: Vec<u16> = (0..=u16::MAX).filter(|&unit| whitespace(unit)).collect();
    let expected: Vec<u16> = [0x09..=0x0d, 0x20..=0x20, 0x85..=0x85, 0xa0..=0xa0, 0x1680..=0x1680, 0x2000..=0x200a,
        0x2028..=0x2029, 0x202f..=0x202f, 0x205f..=0x205f, 0x3000..=0x3000]
        .into_iter()
        .flatten()
        .collect();
    assert_eq!(found, expected);
}

#[test]
fn a_tab_takes_no_advance_and_a_gap_follows_the_end_of_its_run() {
    let letters = [(0, 5.), (1, 5.), (2, 5.)]
        .map(|(location, advance)| Letter { location, length: 1, advance, color: false });
    let looks = [Look { gap: 2., ..Look::default() }, Look { gap: 3., attached: true, alike: 1, ..Look::default() }];
    let spans = [Span { end: 2, style: 0 }, Span { end: 3, style: 1 }];
    let text = open(&[97, 9, 97], &letters, &spans, &looks, &[], &[]);
    let found: Vec<_> = text.clusters.iter().map(|c| (c.advance, c.tab, c.joins)).collect();
    assert_eq!(found, [(5., 0, 1), (2., 1, 0), (8., 0, 0)]);
}

#[test]
fn only_a_line_of_mixed_directions_is_ordered_to_measure_it() {
    let cases: [(&str, &[isize], isize, bool); 5] = [
        ("plain words, 12 ", &[], 0, false),
        ("\u{05D0}\u{05D1} \u{05D2}. ", &[1, 1, 1, 1, 1, 1], 1, false),
        ("one \u{05D0}", &[0, 0, 0, 0, 1], 0, true),
        ("\u{05D0} 12", &[1, 1, 2, 2], 1, true),
        ("\u{05D0} one", &[1, 1, 2, 2, 2], 1, true),
    ];
    for (text, levels, paragraph, ordered) in cases {
        let units: Vec<u16> = text.encode_utf16().collect();
        let readings: Vec<_> = levels
            .iter()
            .enumerate()
            .map(|(index, &level)| Reading { end: index as isize + 1, level, paragraph })
            .collect();
        let label = held(&vec![10.; units.len()], &readings);
        let length = units.len() as isize;
        let measured = label.line(0, length, false).unwrap();
        let drawn = label.line(0, length, true).unwrap();
        assert_eq!(measured.levels.len(), if ordered { units.len() } else { 0 }, "{text:?}");
        assert_eq!((measured.row.width, measured.row.trailing), (drawn.row.width, drawn.row.trailing), "{text:?}");
    }
}

#[test]
fn a_cut_asked_for_a_range_cuts_it_even_when_it_fits() {
    let text = held(&[6., 6., 6.], &[]);
    let mark = held(&[2.], &[]).line(0, 1, true).unwrap();
    let looks = [Look::default()];
    let ask = Ask { start: 0, length: 2, width: 100., ..Ask::default() };
    let stacked = text.stack(ask, |_, _| Ok(Mark { line: &mark, looks: &looks })).unwrap().unwrap();
    let row = stacked.lines[0].row;
    assert_eq!((row.cut, row.location, row.length, row.width, stacked.lines[0].placed.len()), (true, 0, 2, 14., 3));
}

#[test]
fn an_empty_line_inside_a_joined_run_needs_no_shaping() {
    let letters = [(0, 5.), (1, 5.)].map(|(location, advance)| Letter { location, length: 1, advance, color: false });
    let spans = [Span { end: 2, style: 0 }];
    let label = open(&[97, 97], &letters, &spans, &[Look::default()], &[], &[]);
    let line = label.line(1, 0, true).unwrap();
    assert_eq!((line.row.location, line.row.length, line.row.width), (1, 0, 0.));
}

#[test]
fn a_stack_that_asks_for_letters_and_a_mark_goes_on_where_it_stopped() {
    let letters: Vec<_> = (0..60).map(|location| Letter { location, length: 1, advance: 5., color: false }).collect();
    let spans = [Span { end: 60, style: 0 }];
    let label = open(&[97; 60], &letters, &spans, &[Look::default()], &[], &[]);
    let mark = held(&[2.], &[]).line(0, 1, true).unwrap();
    let looks = [Look::default()];
    let ask = Ask { length: -1, width: 20., height: 10., stack: Stack { limit: 9, mode: 0, wraps: false }, ..Ask::default() };
    let (mut wanted, mut marked, mut asked) = (Vec::new(), false, 0);
    let stacked = loop {
        let found = label.stack(ask, |at, styled| {
            if marked { Ok(Mark { line: &mark, looks: &looks }) } else { Err(Missing::Mark { at, styled }) }
        });
        match found {
            Ok(stacked) => break stacked.unwrap(),
            Err(Missing::Letters(range)) => {
                assert!(!wanted.contains(&range), "{range:?}");
                wanted.push(range);
                let part = range.start as usize..(range.start + range.length) as usize;
                label.supply(range, &letters[part]);
            }
            Err(Missing::Mark { .. }) => marked = true,
        }
        asked += 1;
        assert!(asked < 40);
    };
    let again = label.stack(ask, |_, _| Ok(Mark { line: &mark, looks: &looks })).unwrap().unwrap();
    let rows = |stacked: &Stacked| stacked.lines.iter().map(|line| line.row).collect::<Vec<_>>();
    assert_eq!(rows(&stacked), rows(&again));
    assert_eq!((stacked.width, stacked.height, stacked.truncated), (again.width, again.height, again.truncated));
    assert_eq!((stacked.lines.len(), wanted.len(), asked), (9, 10, 11));
}
