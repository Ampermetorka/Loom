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

struct List {
    lazy: bool,
    keyed: bool,
    rows: Vec<i64>,
    moves: Vec<(i64, f64, f64)>,
    left: Vec<(i64, f64, f64)>,
}

impl List {
    const FADE: [f64; 3] = [0.995_73, 0.618_44, 0.312_68];

    fn index(&self, row: i64) -> i64 {
        self.rows.iter().position(|&known| known == row).unwrap() as i64
    }

    fn path(&self, row: i64) -> Vec<Option<i64>> {
        let key = if self.keyed { row } else { self.index(row) };
        [3, 0, -2, 2, 0, -2, 1, 0, -2, 1, -1, key, 0, 0, -2].map(|n| (n > -2).then_some(n)).to_vec()
    }

    fn top(&self, row: i64) -> f64 {
        self.index(row) as f64 * 33. - 2000.
    }

    fn slide(&mut self, page: &mut Page, row: i64, y: f64) {
        page.slide(&self.path(row), by(0., y, "linear"));
        self.moves.push((if self.keyed { row } else { self.index(row) }, y, page.now));
    }

    fn drop(&mut self, row: i64) -> Vec<u8> {
        self.rows.retain(|&known| known != row);
        numbers(self.rows.iter().copied())
    }

    fn leave(&mut self, page: &mut Page, row: i64) {
        let (path, top) = (self.path(row), self.top(row));
        page.leave(&path, [0., top], self.drop(row));
        self.left.push((row, top, page.now));
    }

    fn take(&mut self, page: &mut Page, step: &str) {
        match step {
            "wheel" => {
                let wheel = [int(3), num(100.), num(120.), num(0.), num(-2000.), int(0), int(0), flag(true), int(0), flag(true)];
                page.input(&[num(100.), num(120.), int(0)], &[list(&wheel)]);
            }
            "slide" => {
                self.slide(page, 63, 50.);
                self.slide(page, 65, -20.);
            }
            "leave" => {
                self.leave(page, 64);
                self.slide(page, 65, 33.);
            }
            "gone" => {
                self.slide(page, 63, 40.);
                self.slide(page, 65, 40.);
                page.set("rows", self.drop(65));
            }
            "twice" => {
                page.set("rows", self.drop(62));
                self.slide(page, 66, 33.);
                self.leave(page, 63);
                self.slide(page, 67, 66.);
            }
            "leave and point" => {
                self.leave(page, 68);
                page.hover([100., 100.]);
            }
            _ => (),
        }
        page.wait(step);
    }

    fn still(&self, now: f64) -> String {
        let shown = |row: i64, y: f64, opacity: f64| {
            let color = format!("#{}{}a0", row % 80 + 10, row % 7 + 20);
            let width = if self.lazy { 200 } else { 160 };
            format!(r#"ZStack {{ }}.frame(width: {width}, height: 30).background("{color}").opacity({opacity}).offset(x: 0, y: {y:.6})"#)
        };
        let rows = self.rows.iter().map(|&row| {
            let key = if self.keyed { row } else { self.index(row) };
            let slid = self.moves.iter().rfind(|slid| slid.0 == key).map_or(0., |(_, y, start)| y * (1. - (now - start) / 0.4).max(0.));
            shown(row, self.top(row) + slid, 1.)
        });
        let left = self.left.iter().filter(|left| now - left.2 < 0.4).map(|&(row, y, start)| shown(row, y, Self::FADE[((now - start) * 10.) as usize]));
        let shown = rows.chain(left).collect::<Vec<_>>().join("\n");
        format!(r##"ZStack(alignment: .topLeading) {{ {shown} }}.frame(width: 200, height: 240).background("#ffffff")"##)
    }
}

#[test]
fn moves_in_a_scrolled_list_stay_with_their_rows() {
    let _guard = exclusive();
    let all = [
        "wheel", "wait 1", "wait 1", "wait 1", "slide", "wait 0.1", "wait 0.5", "leave", "wait 0.1", "wait 0.1", "wait 0.5", "gone", "wait 0.1", "wait 0.5",
        "twice", "wait 0.1", "wait 0.5", "leave and point", "wait 0.1", "wait 0.5",
    ];
    for (stack, keyed) in [("LazyVStack", true), ("VStack", true), ("LazyVStack", false), ("VStack", false)] {
        let source = format!(
            r##"
                state rows = []
                ScrollView {{ {stack}(spacing: 3) {{ for i in rows{} {{
                    ZStack {{ }}.frame(width: 160, height: 30).background("#\(i % 80 + 10)\(i % 7 + 20)a0").id("row-\(i)")
                }} }} }}.frame(width: 200, height: 240).background("#ffffff")
            "##,
            if keyed { " key i" } else { "" }
        );
        let steps: Vec<_> = all.into_iter().filter(|&step| keyed || step != "twice").collect();
        let mut seen = std::collections::HashSet::new();
        for count in 4..=steps.len() {
            let mut page = Page::open(&source, TALL);
            (page.flags, page.next) = (SHARP, 1.);
            page.set("rows", numbers(0..200));
            let rows = std::rc::Rc::new(RefCell::new(List { lazy: stack == "LazyVStack", keyed, rows: (0..200).collect(), moves: Vec::new(), left: Vec::new() }));
            let acts = steps[..count].iter().map(|&step| {
                let rows = rows.clone();
                Box::new(move |page: &mut Page| rows.borrow_mut().take(page, step)) as Step
            });
            let (page, _, shown) = film(page, acts.collect());
            let still = rows.borrow().still(page.now);
            let known = play(Page::open(&still, TALL), vec![]).1;
            assert!(apart(&shown, &known).iter().all(|&most| most <= 1), "{stack} {keyed} {count} {}", steps[count - 1]);
            seen.insert(shown);
        }
        assert!(seen.len() > 10, "{stack}");
    }
}

#[test]
fn a_removed_row_without_a_key_fades_once_over_the_row_that_takes_its_place() {
    let _guard = exclusive();
    let source = r##"
        state rows = [1, 2, 3, 4]
        ScrollView { VStack(spacing: 3) { for i in rows {
            ZStack { }.frame(width: 160, height: 30).background(["#000000", "#ff0000", "#00ff00", "#0000ff", "#ffff00"][i]).id("row-\(i)")
        } } }.frame(width: 200, height: 240).background("#ffffff")
    "##;
    let second = [3, 0, -2, 2, 0, -2, 1, 0, -2, 1, -1, 1, 0, 0, -2].map(|n| (n > -2).then_some(n));
    let leave = |rows: &'static [i64]| {
        Box::new(move |page: &mut Page| {
            page.leave(&second, [0., 33.], numbers(rows.iter().copied()));
            page.next = page.now + 0.001;
        }) as Step
    };
    let look = |steps: Vec<Step>| {
        let mut page = Page::open(source, TALL);
        (page.flags, page.next) = (SHARP, 1.);
        pixels(&play(page, steps).1)[(30, 48)].0
    };
    let wait = |count: usize| (0..count).map(|_| Box::new(|page: &mut Page| page.next = page.now + 0.1) as Step);
    for (count, left) in List::FADE.into_iter().enumerate() {
        let over = |front: [f64; 3], back: [f64; 3]| std::array::from_fn(|at| (front[at] * left + back[at] * (1. - left)).round() as u8);
        let once = look(std::iter::once(leave(&[1, 3, 4])).chain(wait(count)).collect());
        let twice = look(std::iter::once(leave(&[1, 3, 4])).chain(wait(1)).chain([leave(&[1, 4])]).chain(wait(count)).collect());
        let known: [[u8; 3]; 2] = [over([0., 255., 0.], [0., 0., 255.]), over([0., 0., 255.], [255., 255., 0.])];
        for (shown, known) in [once, twice].into_iter().zip(known) {
            assert!(shown.iter().zip(known).all(|(shown, known)| shown.abs_diff(known) <= 1), "{count}: {shown:?} is not {known:?}");
        }
    }
}
