use super::*;

const TALL: [f64; 2] = [200., 240.];
const MOVES: [&str; 18] = [
    "slide", "wait 0.1", "wait 0.1", "again", "wait 0.1", "part", "wait 0.2", "wait 0.4", "cut", "wait 0.1", "wait 0.2", "wait 0.2", "leave", "wait 0.1",
    "wait 0.1", "back", "wait 0.1", "wait 0.5",
];
const LEAVE: usize = 12;

struct Move<'a> {
    by: Option<[f64; 2]>,
    fades: bool,
    height: Option<f64>,
    curve: &'a str,
}

fn by(x: f64, y: f64, curve: &str) -> Move<'_> {
    Move { by: Some([x, y]), fades: false, height: None, curve }
}

impl Page {
    fn slide(&mut self, path: &[Option<i64>], Move { by, fades, height, curve }: Move) {
        let by = by.map_or(vec![0], |[x, y]| list(&[num(x), num(y)]));
        let height = height.map_or(vec![0], num);
        self.slides.push(list(&[way(path), by, int(fades.into()), height, num(self.now), num(0.4), text(curve)]));
    }

    fn leave(&mut self, path: &[Option<i64>], at: [f64; 2], rows: Vec<u8>) {
        let row = self.observe(&[text("watchRow"), way(path)]);
        let row = i64::from_le_bytes(row.try_into().unwrap());
        self.tick();
        let [width, height] = self.size.map(|side| side as f32);
        window::loom_host_page_begin();
        assert!(window::loom_host_page_draw(self.id, width, height, self.scale as f32));
        self.set("rows", rows);
        assert_eq!(self.observe(&[text("fadeRow"), int(row), num(at[0]), num(at[1]), num(self.now), num(0.4)]), [1]);
        self.left = Some(row);
    }

    fn wait(&mut self, step: &str) {
        self.next = self.now + step.strip_prefix("wait ").map_or(0.001, |time| time.parse().unwrap());
    }
}

fn row(key: i64) -> Vec<Option<i64>> {
    [6, 0, -1, 5, 0, -1, 4, 0, -1].map(|n| (n >= 0).then_some(n)).into_iter().chain([Some(4), Some(-1), Some(key), Some(3), Some(0), None]).collect()
}

fn numbers(rows: impl IntoIterator<Item = i64>) -> Vec<u8> {
    list(&rows.into_iter().map(int).collect::<Vec<_>>())
}

fn moved(count: usize, scale: f64, flags: i64, round: i64) -> Vec<u8> {
    let source = r##"
        state rows = [1, 2, 3, 4]
        state head = 0
        state round = 0
        ZStack(alignment: .topLeading) {
            VStack(alignment: .leading, spacing: 4) {
                Rect().frame(width: 10, height: head)
                for row in rows key row {
                    HStack(spacing: 6) {
                        ZStack { }.frame(width: 30, height: 20).background("#c0\(row + 10)20").id("part-\(row)")
                        ZStack { }.frame(width: 60, height: 12).background("#10\(row + 10)a0").cornerRadius(row == 3 ? round : 6)
                    }.padding(5).background(row % 2 == 0 ? "#50\(row + 10)40" : "#00000000").opacity(row == 2 ? 0.6 : 1).id("row-\(row)")
                }
            }
        }.fillWidth().fillHeight().background("#ffffff")
    "##;
    let mut page = Page::open(source, TALL);
    (page.scale, page.flags, page.next) = (scale, SHARP | flags, 1.);
    page.set("round", int(round));
    let steps = MOVES[..count].iter().map(|&step| Box::new(move |page: &mut Page| advance(page, step)) as Step);
    play(page, steps.collect()).1
}

fn advance(page: &mut Page, step: &str) {
    match step {
        "slide" => {
            page.slide(&row(1), by(0., 60., "easeInOut"));
            page.slide(&row(3), Move { fades: true, ..by(12., -40., "linear") });
        }
        "again" => page.slide(&row(1), Move { fades: true, ..by(0., -30.5, "easeOut") }),
        "part" => page.slide(&[row(1), vec![Some(1), Some(0), None]].concat(), by(-5., 0., "linear")),
        "cut" => page.slide(&row(2), Move { height: Some(8.), ..by(0., 20., "easeInOut") }),
        "leave" => {
            let x = if page.flags & RIGHT_TO_LEFT != 0 { 94. } else { 0. };
            page.leave(&row(3), [x, 72.], numbers([1, 2, 4]));
            page.slide(&row(4), by(0., 34., "easeInOut"));
        }
        "back" => {
            page.set("rows", numbers(1..=4));
            let left = page.left.take().unwrap();
            assert_eq!(page.observe(&[text("dropRows"), numbers([left])]), [1]);
            page.slide(&row(4), by(0., -34., "easeInOut"));
        }
        _ => (),
    }
    page.wait(step);
}

#[test]
fn moved_rows_are_drawn_as_recorded() {
    let _guard = exclusive();
    let mut known = frames("RustHostedRowMovesTests.testMovedRowsAreDrawnAsInSwift").into_iter();
    for (flags, scale) in [(0, 1.), (RIGHT_TO_LEFT, 2.), (REDUCED_MOTION, 1.)] {
        let mut shown = std::collections::HashSet::new();
        for (at, step) in MOVES.iter().enumerate() {
            let known = known.next().unwrap();
            assert!(moved(at + 1, scale, flags, 0) == known, "{at} {step}, scale {scale}, flags {flags}");
            if [LEAVE, LEAVE + 1].contains(&at) && scale == 1. {
                assert!(pixels(&known)[(20, 86)][1] < 200, "the row that leaves is seen");
            }
            shown.insert(known);
        }
        assert!(shown.len() > 14);
    }
    assert!(known.next().is_none());
}

#[test]
fn a_round_corner_of_a_fading_row_keeps_the_pixels_of_the_row_at_rest() {
    let _guard = exclusive();
    let known = frames("RustHostedRowMovesTests.testARoundCornerOfAFadingRowKeepsThePixelsOfTheRowAtRest");
    let [rest, leaving @ ..] = &known[..] else { panic!() };
    assert!(moved(LEAVE, 1., 0, 6) == *rest);
    for (at, known) in leaving.iter().enumerate() {
        let apart = apart(&moved(LEAVE + 1 + at, 1., 0, 6), known);
        assert!(pixels(known)[(20, 86)][1] < 200);
        assert!(apart.iter().max().unwrap() <= &25);
        assert!(apart.iter().filter(|&&n| n > 0).count() <= 120);
    }
    assert_eq!(leaving.len(), 2);
}

#[test]
fn overlapping_parts_of_a_fading_row_differ_from_the_recording() {
    let _guard = exclusive();
    let source = r##"
        ZStack(alignment: .topLeading) {
            ZStack(alignment: .topLeading) { ZStack { }.frame(width: 40, height: 20).background("#c00d20").offset(x: 10, y: 5) }.frame(width: 100, height: 30).background("#500d40").id("row")
        }.fillWidth().fillHeight().background("#ffffff")
    "##;
    let known = frames("RustHostedRowMovesTests.testOverlappingPartsOfAFadingRowDifferFromSwift");
    let mut page = Page::open(source, TALL);
    (page.flags, page.next) = (SHARP, 1.);
    page = film(page, vec![]).0;
    page.slide(&[Some(2), Some(0), None, Some(1), Some(0), None], Move { by: None, fades: true, height: None, curve: "linear" });
    let mut shown = Vec::new();
    for time in [1., 1.12, 1.5] {
        page.next = time;
        let (after, _, picture) = film(page, vec![]);
        page = after;
        shown.push(picture);
    }
    assert!(shown[0] == known[1] && shown[2] == known[3] && known[1] != known[3]);
    let [[row, part], [known_row, known_part]] = [&shown[1], &known[2]].map(|picture| [(80, 15), (30, 15)].map(|at| pixels(picture)[at].0));
    assert_eq!(row, known_row);
    let opacity = f64::from(255 - row[1]) / f64::from(255 - 13);
    assert!((opacity - 0.45).abs() < 0.05);
    for (at, color) in [192., 13., 32.].into_iter().enumerate() {
        let alone = color * opacity + 255. * (1. - opacity);
        let over = color * opacity + f64::from(row[at]) * (1. - opacity);
        assert!((f64::from(part[at]) - alone).abs() < 1.5, "{at}");
        assert!((f64::from(known_part[at]) - over).abs() < 1.5, "{at}");
    }
}
