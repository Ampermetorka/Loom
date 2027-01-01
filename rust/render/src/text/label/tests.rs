use super::*;
use loom_text_tools::composed_sequence;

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
    Label::open(Source { units, letters, spans, looks, breaks, fallback: &[], readings }).unwrap()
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
    assert_eq!((stacked.lines.len(), wanted.len(), asked), (9, 9, 10));
}

fn plain(units: &[u16]) -> Label {
    let letters: Vec<_> = (0..units.len() as isize)
        .map(|location| Letter { location, length: 1, advance: 1., color: false })
        .collect();
    let looks = [Look { attached: true, ..Look::default() }];
    open(units, &letters, &[Span { end: units.len() as isize, style: 0 }], &looks, &[], &[])
}

fn composed_as_apple(label: &Label, units: &[u16]) {
    for at in 0..units.len() {
        let expected = composed_sequence(units, at).len() as isize;
        assert_eq!(label.composed(at as isize), expected, "{units:04x?} at {at}");
    }
}

#[test]
fn marks_joiners_and_flags_extend_the_letter_before_them() {
    let cases = [
        ("a e", "\u{301} b", 2),
        ("x \u{1F468}", "\u{200D}\u{1F469}\u{200D}\u{1F467} y", 8),
        ("x \u{1F468}\u{200D}", "\u{1F469}", 5),
        ("x \u{1F1E6}", "\u{1F1EA}\u{1F1FA}", 4),
        ("\u{1F1E6}\u{1F1EA}\u{1F1FA}", "\u{1F1E6}z", 4),
        ("1", "\u{FE0F}\u{20E3}", 3),
        ("one two three \u{301}q", " x", 1),
        ("one two three \u{200D}q", " x", 1),
        ("one two three \u{915}\u{94D}", "\u{937} x", 3),
        ("one two three \u{1F1E6}", "\u{1F1EA} x", 4),
    ];
    for (before, after, letter) in cases {
        let units: Vec<u16> = before.encode_utf16().chain(after.encode_utf16()).collect();
        let label = plain(&units);
        assert_eq!(label.composed(before.encode_utf16().count() as isize - 1), letter, "{before:?} {after:?}");
        composed_as_apple(&label, &units);
    }
}

#[test]
fn composed_letters_match_the_ones_of_the_text_at_every_unit() {
    let alphabet: [&[u16]; 31] = [
        &[0x61], &[0x20], &[0x09], &[0x0D], &[0x0A], &[0x31], &[0xA9], &[0x301], &[0x200D], &[0xFE0F], &[0x20E3],
        &[0xD83D, 0xDC68], &[0xD83D, 0xDC69], &[0xD83C, 0xDDE6], &[0xD83C, 0xDDEA], &[0xD83C, 0xDFFD],
        &[0x1100], &[0x1161], &[0x915], &[0x94D], &[0x600], &[0xD800], &[0xF862], &[0xAC00], &[0x430], &[0x4E00], &[0x3042],
        &[0x628], &[0x64E], &[0x5D0], &[0x93F],
    ];
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    let mut random = move |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % limit as u64) as usize
    };
    for round in 0..20_000 {
        let calm = if round % 4 == 0 { 10 + random(30) } else { 0 };
        let length = if round % 4 == 1 { 40 } else { 9 };
        let mut pieces: Vec<_> = (0..calm).map(|_| [0, 1, 24][random(3)]).collect();
        pieces.extend((0..1 + random(length)).map(|_| random(alphabet.len())));
        let units: Vec<u16> = pieces.iter().flat_map(|&piece| alphabet[piece].iter().copied()).collect();
        composed_as_apple(&plain(&units), &units);
    }
}

#[test]
fn a_held_label_keeps_no_characters() {
    let secret = |text: &str| {
        let units: Vec<u16> = text.encode_utf16().collect();
        let letters: Vec<_> = (0..units.len() as isize)
            .map(|location| Letter { location, length: 1, advance: 5., color: false })
            .collect();
        open(&units, &letters, &[Span { end: units.len() as isize, style: 0 }], &[Look::default()], &[4], &[])
    };
    let (first, other) = (secret("open sesame 42"), secret("mina turtle 17"));
    let Label { classes, unlike, spans, looks, clusters, readings, tabs, reshaped, progress, flowing } = first;
    assert_eq!((classes, unlike, spans, looks, tabs, readings.len()), (other.classes, other.unlike, other.spans, other.looks, other.tabs, 0));
    let held = |clusters: &[Shaped]| {
        clusters.iter().map(|c| (c.location, c.length, c.style, c.advance, c.whitespace, c.tab, c.allowed, c.hard)).collect::<Vec<_>>()
    };
    assert_eq!(held(&clusters), held(&other.clusters));
    assert!(reshaped.into_inner().unwrap().is_empty() && progress.into_inner().unwrap().is_none());
    assert!(flowing.into_inner().unwrap().is_none());
}

#[test]
fn a_text_that_is_cut_only_when_text_remains_takes_any_room() {
    let label = held(&[10.; 3], &[]);
    let lines = |width, cuts_only_when_text_remains| {
        let ask = Ask { length: -1, width, height: 10., cuts_only_when_text_remains, ..Ask::default() };
        let laid = label.stack(ask, |at, styled| Err(Missing::Mark { at, styled })).unwrap();
        laid.map(|laid| laid.lines.iter().map(|line| line.row.length).collect::<Vec<_>>())
    };
    assert_eq!([lines(0., true), lines(f64::INFINITY, true)], [Some(vec![1; 3]), Some(vec![3])]);
    assert_eq!([lines(0., false), lines(f64::INFINITY, false), lines(f64::NAN, true)], [None, None, None]);
}

#[test]
fn a_label_that_keeps_its_widest_line_does_not_look_for_a_room_with_the_same_lines() {
    let label = held(&[10., -5.], &[]);
    let laid = |keeps_widest_line| {
        let ask = Ask { length: -1, width: 18., height: 10., keeps_widest_line, ..Ask::default() };
        let laid = label.stack(ask, |at, styled| Err(Missing::Mark { at, styled })).unwrap().unwrap();
        (laid.width, laid.lines.len())
    };
    assert_eq!((laid(true), laid(false)), ((5., 1), (18., 1)));
}

#[test]
fn wanted_ranges_come_back_for_each_line_that_shows_them() {
    let text = held(&[4., 6., 5.], &[]);
    let lines = [text.line(0, 2, true).unwrap(), text.line(2, 1, true).unwrap()];
    let wants = [Want { location: 1, length: 2, ink: true }, Want { location: 0, length: 1, ink: false }, Want { location: 3, length: 1, ink: true }];
    let mut found = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        line.spots(index, &wants, &mut found);
    }
    let shown: Vec<_> = found.iter().map(|found| (found.line, found.want, found.spot.from.primary, found.spot.to.primary)).collect();
    assert_eq!(shown, [(0, 0, 4., 10.), (0, 1, 0., 4.), (1, 0, 0., 5.)]);
    assert_eq!((found[0].spot.extent.found, found[1].spot.extent.found), (true, false));
    assert_eq!((lines[0].edge(), lines[1].edge()), (0, 2));
}

#[test]
fn a_flow_goes_on_where_it_stopped_for_its_mark() {
    let label = held(&[10.; 6], &[]);
    let mark = held(&[2.], &[]).line(0, 1, true).unwrap();
    let looks = [Look::default()];
    let options = Options { length: 6, limit: 2, width: 25., line_height: 20., spacing: 2., ..Options::default() };
    let blocks = [Block { start: 0, length: 2, padding: 1., ..Block::default() }];
    let ask = Ask { length: -1, width: 25., ..Ask::default() };
    let stopped = label.flow(ask, &options, &blocks, |at, styled| Err(Missing::Mark { at, styled }));
    assert!(matches!(stopped, Err(Missing::Mark { styled: false, .. })));
    assert_eq!(label.flowing.lock().unwrap().as_ref().unwrap().laid.rows.len(), 1);
    let laid = label.flow(ask, &options, &blocks, |_, _| Ok(Mark { line: &mark, looks: &looks })).unwrap();
    assert!(label.flowing.lock().unwrap().is_none());
    let rows: Vec<_> = laid.lines.iter().map(|line| (line.row.location, line.row.cut, line.row.boxed)).collect();
    assert_eq!((rows, laid.truncated, laid.boxes.len()), (vec![(0, false, true), (2, true, false)], true, 1));
}

#[test]
fn a_space_goes_with_a_french_mark_but_not_with_a_smile() {
    for face in [":)", ":-)"] {
        let text: Vec<_> = format!("one more word {face}").encode_utf16().collect();
        for cut in 14..=text.len() {
            let end = if cut == 14 || cut == text.len() { 14 } else { 13 };
            assert_eq!(plain(&text[..cut]).count(0, 13.).unwrap(), end, "{face} at {cut}");
        }
    }
}

#[test]
fn a_french_mark_in_another_style_wraps_with_the_word_before_it() {
    let looks = [Look::default(); 2];
    for (text, end) in [("aa Bonjour !", 3), ("aa Bonjour x", 11)] {
        let units: Vec<u16> = text.encode_utf16().collect();
        let letters: Vec<_> =
            (0..units.len() as isize).map(|location| Letter { location, length: 1, advance: 1., color: false }).collect();
        let spans = [Span { end: 11, style: 0 }, Span { end: 12, style: 1 }];
        let breaks: &[isize] = if end == 3 { &[3, 12] } else { &[3, 11, 12] };
        let label = open(&units, &letters, &spans, &looks, breaks, &[]);
        assert_eq!(label.count(0, 10.).unwrap(), end, "{text}");
    }
}

#[test]
fn page_text_counts_the_indent_and_caps_the_ink_inside_the_requested_width() {
    let label = held(&[10., 10., 10., 10.], &[]);
    let ask = Ask {
        length: -1, width: 35., height: 15., spacing: 1., indent: 12., alignment: 2,
        cuts_only_when_text_remains: true, keeps_widest_line: true, ..Ask::default()
    };
    let lay = |ask| label.stack(ask, |at, styled| Err(Missing::Mark { at, styled })).unwrap().unwrap();
    let placed = lay(ask);
    let rows = |answer: &Stacked| answer.lines.iter()
        .map(|line| (line.row.location, line.row.length, line.row.x, line.row.y))
        .collect::<Vec<_>>();
    assert_eq!((placed.width, placed.height), (32., 32.));
    assert_eq!(rows(&placed), [(0, 2, 12., 13.), (2, 2, 12., 29.)]);
    let tight = lay(Ask { width: 4.25, indent: 0., ..ask });
    assert_eq!((tight.width, tight.height), (5., 64.));
    assert_eq!(rows(&tight)[0], (0, 1, -5., 13.));
}

#[test]
fn a_resumed_paragraph_places_kept_rtl_rows_and_new_rows_on_the_same_fixed_grid() {
    let label = held(&[10.; 5], &[]);
    let ask = Ask {
        start: 2, above: 1, length: -1, width: 75., height: 19.375, fixed: true, fixed_baseline: 14.25,
        natural: true, cuts_only_when_text_remains: true, keeps_widest_line: true, ..Ask::default()
    };
    let mut kept = [Row { length: 2, width: 18., trailing: 2., contains_rtl: true, x: 90., ..Row::default() }];
    let laid = label.stack_lines(ask, true, &mut kept, |_, _| unreachable!()).unwrap().unwrap();
    assert_eq!((laid.width, laid.height, laid.lines.len()), (30., 38.75, 1));
    assert_eq!((kept[0].x, kept[0].y, kept[0].width, kept[0].trailing), (14., 14.5, 18., 2.));
    let tail = laid.lines[0].row;
    assert_eq!((tail.location, tail.length, tail.x, tail.y), (2, 3, 0., 33.5));
    kept[0].width = 45.25;
    let ask = Ask { natural: false, alignment: 1, ..ask };
    let laid = label.stack_lines(ask, true, &mut kept, |_, _| unreachable!()).unwrap().unwrap();
    assert_eq!((laid.width, kept[0].x, laid.lines[0].row.x), (44., 0.375, 7.));
}

#[test]
fn a_right_indent_and_a_cut_use_only_the_visible_ink() {
    let label = held(&[10.; 8], &[]);
    let ask = Ask {
        length: -1, width: 45., height: 16., spacing: 2., lift: -0.5, indent: 10., indents_from_right: true,
        alignment: 1, stack: Stack { limit: 1, ..Stack::default() },
        cuts_only_when_text_remains: true, keeps_widest_line: true, ..Ask::default()
    };
    let mark = held(&[2.], &[]).line(0, 1, true).unwrap();
    let looks = [Look::default()];
    let laid = label.stack(ask, |_, _| Ok(Mark { line: &mark, looks: &looks })).unwrap().unwrap();
    assert!(laid.has_source && laid.truncated);
    assert_eq!((laid.width, laid.height, laid.lines.len()), (42., 18., 2));
    assert_eq!((laid.lines[0].row.x, laid.lines[0].row.y, laid.lines[1].row.width), (0., 11.5, 80.));
    let clipped = label.stack(Ask { truncation: 4, ..ask }, |_, _| unreachable!()).unwrap().unwrap();
    assert!(clipped.truncated && !clipped.has_source);
    assert_eq!((clipped.width, clipped.height, clipped.lines[0].row.length), (40., 18., 3));
}

#[test]
fn an_empty_page_has_one_advance_and_no_lines() {
    let label = held(&[], &[]);
    let ask = Ask {
        length: -1, width: 45., height: 15., spacing: 1.,
        cuts_only_when_text_remains: true, keeps_widest_line: true, ..Ask::default()
    };
    let laid = label.stack(ask, |_, _| unreachable!()).unwrap().unwrap();
    assert_eq!((laid.width, laid.height, laid.lines.len()), (0., 16., 0));
    assert!(label.stack(Ask { cuts_only_when_text_remains: false, ..ask }, |_, _| unreachable!()).unwrap().is_none());
}
