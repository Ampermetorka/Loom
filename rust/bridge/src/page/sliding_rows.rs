use super::stage::{Stage, ease, eased, near, numbers, within};
use loom_runtime::session::{Input, Input::{Bool, Double, Int, List, Null, Text}};
use std::collections::BTreeMap;

const ROWS: &str = "List(spacing: 0)";
const GRID: &str = "LazyGrid(columns: 3, spacing: 0, rowSpacing: 0)";
const LAST: [(&str, f64); 5] = [("26", 0.), ("27", 20.), ("28", 40.), ("29", 60.), ("30", 80.)];

fn items(parts: &[&[i64]], rest: impl IntoIterator<Item = i64>) -> Vec<Input<'static>> {
    numbers(parts.concat().into_iter().chain(rest))
}

fn all(count: i64) -> String {
    format!("{:?}", (1..=count).collect::<Vec<_>>())
}

struct Scrolled {
    stage: Stage,
    asked: bool,
}

struct Setup<'a> {
    offset: f64,
    anchor: &'a str,
    row: &'a str,
    foot: &'a str,
    asked: bool,
    container: &'a str,
}

const TOP: Setup<'_> = Setup { offset: 0., anchor: "", row: "", foot: "", asked: false, container: ROWS };
const END: Setup<'_> = Setup { anchor: "(anchor: .bottom)", ..TOP };

impl Scrolled {
    fn open(setup: &Setup<'_>) -> Self {
        let Setup { offset, anchor, row, foot, asked, container } = *setup;
        let meta = if asked { "" } else { "meta structuralAnimation = 1" };
        let mut stage = Stage::ready(&format!(r#"
            {meta}
            state items = {}
            ZStack(alignment: .topLeading) {{ ScrollView{anchor} {{ VStack(spacing: 0, alignment: .leading) {{
                {container} {{ for item in items key item {{ Image("\(item)").frame(width: 20, height: 20){row} }} }}
                {foot}
            }} }}.scrollIndicators(false).fillWidth().frame(height: 100).id("scroll") }}.fillWidth().fillHeight()
        "#, all(30)));
        if offset > 0. {
            stage.scroll("scroll", offset);
        }
        assert_eq!(stage.draw(0.5, &[]), None);
        Self { stage, asked }
    }

    fn draw(&mut self, time: f64, items: Option<&[Input<'_>]>) -> BTreeMap<String, f64> {
        if self.asked && items.is_some() {
            self.stage.animate(ease(1.));
        }
        match items {
            Some(items) => self.stage.draw(time, &[("items", List(items))]),
            None => self.stage.draw(time, &[]),
        };
        self.shown()
    }

    fn shown(&self) -> BTreeMap<String, f64> {
        self.stage.pictures().into_iter().map(|(name, frame)| (name, frame.y)).filter(|&(_, y)| y > -20. && y < 100.).collect()
    }
}

#[track_caller]
fn check(drawn: &BTreeMap<String, f64>, wanted: &[(&str, f64)]) {
    let mut names: Vec<_> = wanted.iter().map(|&(name, _)| name).collect();
    names.sort_unstable();
    assert_eq!(drawn.keys().map(String::as_str).collect::<Vec<_>>(), names);
    for &(name, y) in wanted {
        within(drawn[name], y, 0.02);
    }
}

fn without(mut drawn: BTreeMap<String, f64>, name: &str) -> BTreeMap<String, f64> {
    drawn.remove(name);
    drawn
}

#[test]
fn rows_in_view_stay_when_rows_above_them_change() {
    let still = [("6", 0.), ("7", 20.), ("8", 40.), ("9", 60.), ("10", 80.)];
    let top = Setup { offset: 100., ..TOP };
    let setups = [Setup { ..top }, Setup { asked: true, ..top }, Setup { row: r#".animation(duration: 2, curve: "linear")"#, ..top }, Setup { foot: "Rect().frame(height: 20)", ..top }];
    for setup in setups {
        let mut page = Scrolled::open(&setup);
        let changes = [
            (1., 7, items(&[&[91, 92]], 1..=30)), (3., 3, numbers(3..=30)),
            (5., 206, numbers(-200..=30)), (7., 208, numbers((-200..=5).chain([93, 94]).chain(6..=30))),
        ];
        for (time, above, items) in changes {
            check(&page.draw(time, Some(&items)), &still);
            assert_eq!(page.stage.offset("scroll"), f64::from(above) * 20., "{time}");
            assert_eq!(page.stage.draw(time, &[]), None, "{time}");
            check(&page.draw(time + 0.5, None), &still);
        }
    }
}

#[test]
fn tiles_in_view_stay_when_a_grid_gets_rows_or_a_view_above_them() {
    let names: Vec<_> = (10..=24).map(|tile| tile.to_string()).collect();
    let still: Vec<_> = names.iter().zip(0..).map(|(name, at)| (name.as_str(), f64::from(at / 3 * 20))).collect();
    let head = "if count(items) > 30 { Rect().frame(width: 20, height: 40) }; ";
    for (head, items) in [("", items(&[&[91, 92, 93]], 1..=30)), (head, numbers(1..=33))] {
        for asked in [false, true] {
            let mut page = Scrolled::open(&Setup { offset: 60., asked, container: &format!("{head}{GRID}"), ..TOP });
            check(&page.draw(1., Some(&items)), &still);
            assert_ne!(page.stage.offset("scroll"), 60.);
            assert_eq!(page.stage.draw(1., &[]), None, "{head} {asked}");
            check(&page.draw(1.5, None), &still);
        }
    }
}

#[test]
fn tiles_take_the_place_of_a_visible_one_that_leaves_a_scrolled_grid() {
    let names: Vec<_> = (11..=25).map(|tile| tile.to_string()).collect();
    let places = |progress: f64| {
        let place = |(name, at): (&'_ String, i32)| (name.clone(), f64::from((at + 1) / 3 * 20) + f64::from(at / 3 * 20 - (at + 1) / 3 * 20) * progress);
        names.iter().zip(0..).map(place).filter(|&(_, y)| y < 100.).collect::<BTreeMap<_, _>>()
    };
    let same = |drawn: BTreeMap<String, f64>, progress| {
        let wanted = places(progress);
        check(&drawn, &wanted.iter().map(|(name, &y)| (name.as_str(), y)).collect::<Vec<_>>());
    };
    for asked in [false, true] {
        let mut page = Scrolled::open(&Setup { offset: 60., asked, container: GRID, ..TOP });
        same(without(page.draw(1., Some(&numbers((1..=9).chain(11..=30)))), "10"), 0.);
        assert_eq!(page.stage.offset("scroll"), 60.);
        same(without(page.draw(1.5, None), "10"), eased(0.5));
        same(page.draw(2.5, None), 1.);
    }
}

#[test]
fn tiles_with_their_own_animation_stay_when_one_above_the_window_leaves() {
    let mut page = Scrolled::open(&Setup { offset: 60., row: r#".animation(duration: 2, curve: "linear")"#, container: GRID, ..TOP });
    let left = numbers(2..=30);
    for (time, items) in [(1., Some(&left[..])), (1.5, None), (2.5, None), (3.5, None)] {
        let drawn = page.draw(time, items);
        for (name, y) in [("10", 0.), ("13", 20.), ("16", 40.), ("19", 60.), ("22", 80.)] {
            within(drawn[name], y, 0.02);
        }
        assert_eq!(page.stage.offset("scroll"), 40., "{time}");
    }
}

#[test]
fn only_the_rows_below_a_new_one_slide_when_the_list_also_grows_above_the_window() {
    let (mut page, half) = (Scrolled::open(&Setup { offset: 100., ..TOP }), eased(0.5));
    let grown = numbers([91, 92].into_iter().chain(1..=7).chain([93]).chain(8..=30));
    check(&without(page.draw(1., Some(&grown)), "93"), &[("6", 0.), ("7", 20.), ("8", 40.), ("9", 60.), ("10", 80.)]);
    check(&without(page.draw(1.5, None), "93"), &[("6", 0.), ("7", 20.), ("8", 40. + 20. * half), ("9", 60. + 20. * half), ("10", 80. + 20. * half)]);
    check(&page.draw(2., None), &[("6", 0.), ("7", 20.), ("93", 40.), ("8", 60.), ("9", 80.)]);
}

#[test]
fn a_list_at_its_end_slides_up_for_a_new_row() {
    let half = eased(0.5);
    for (asked, container) in [(false, ROWS), (true, ROWS), (false, "VStack(spacing: 0, alignment: .leading)")] {
        let mut page = Scrolled::open(&Setup { asked, container, ..END });
        check(&page.draw(1., Some(&numbers(1..=31))), &LAST);
        assert_eq!(page.stage.offset("scroll"), 520.);
        assert!(page.stage.draw(1.25, &[]).is_some());
        let up = 20. * half;
        check(&page.draw(1.5, None), &[("26", -up), ("27", 20. - up), ("28", 40. - up), ("29", 60. - up), ("30", 80. - up), ("31", 100. - up)]);
        let shown = 20. - up;
        check(&page.draw(1.5, Some(&numbers(1..=32))), &[("26", shown - 20.), ("27", shown), ("28", shown + 20.), ("29", shown + 40.), ("30", shown + 60.), ("31", shown + 80.)]);
        check(&page.draw(2.5, None), &[("28", 0.), ("29", 20.), ("30", 40.), ("31", 60.), ("32", 80.)]);
        assert_eq!(page.stage.draw(2.5, &[]), None);
    }
}

#[test]
fn two_rows_between_two_frames_slide_the_list_by_both() {
    let mut page = Scrolled::open(&END);
    for last in [31, 32] {
        page.stage.set("items", List(&numbers(1..=last)));
        page.stage.place();
    }
    check(&page.draw(1., None), &LAST);
    check(&page.draw(2., None), &[("28", 0.), ("29", 20.), ("30", 40.), ("31", 60.), ("32", 80.)]);
}

#[test]
fn rows_that_come_in_follow_the_ones_that_move_up() {
    let (mut page, left) = (Scrolled::open(&Setup { offset: 100., ..TOP }), 40. * (1. - eased(0.5)));
    check(&page.draw(1., Some(&items(&[&[91, 92]], (1..=7).chain(10..=30)))), &[("6", 0.), ("7", 20.), ("10", 80.)]);
    let wanted: Vec<_> = [("6", 0.), ("7", 20.), ("10", 40. + left), ("11", 60. + left), ("12", 80. + left)].into_iter().filter(|&(_, y)| y < 100.).collect();
    check(&page.draw(1.5, None), &wanted);
}

#[test]
fn a_list_at_its_end_stays_when_a_page_lands_above_it() {
    let mut page = Scrolled::open(&END);
    check(&page.draw(1., Some(&numbers(-200..=30))), &LAST);
    assert_eq!(page.stage.offset("scroll"), 226. * 20.);
    assert_eq!(page.stage.draw(1., &[]), None);
    for step in 1..=9 {
        check(&page.draw(1. + f64::from(step) / 10., None), &LAST);
    }
}

#[test]
fn a_list_at_its_end_makes_room_in_the_middle() {
    let (mut page, up) = (Scrolled::open(&END), 20. * eased(0.5));
    check(&without(page.draw(1., Some(&numbers((1..=28).chain([91, 29, 30])))), "91"), &LAST);
    check(&without(page.draw(1.5, None), "91"), &[("26", -up), ("27", 20. - up), ("28", 40. - up), ("29", 60.), ("30", 80.)]);
    check(&page.draw(2., None), &[("27", 0.), ("28", 20.), ("91", 40.), ("29", 60.), ("30", 80.)]);
}

#[test]
fn a_list_that_loses_its_last_row_slides_down() {
    let (mut page, down) = (Scrolled::open(&Setup { offset: 500., ..TOP }), 20. * eased(0.5));
    check(&without(page.draw(1., Some(&numbers(1..=29))), "25"), &LAST[..4]);
    check(&page.draw(1.5, None), &[("25", down - 20.), ("26", down), ("27", 20. + down), ("28", 40. + down), ("29", 60. + down)]);
    check(&page.draw(2., None), &[("25", 0.), ("26", 20.), ("27", 40.), ("28", 60.), ("29", 80.)]);
}

fn page(rows: &str, meta: &str) -> Stage {
    let mut stage = Stage::ready(&format!(r#"
        {meta}
        state open = true
        ZStack(alignment: .topLeading) {{ ScrollView {{ VStack(spacing: 0, alignment: .leading) {{ {rows} }} }}
            .scrollIndicators(false).fillWidth().frame(height: 100).id("scroll") }}.fillWidth().fillHeight()
    "#));
    stage.scroll("scroll", 1000.);
    assert_eq!(stage.draw(0.5, &[]), None);
    stage
}

fn tops(stage: &Stage, names: [&str; 2]) -> [f64; 2] {
    let pictures = stage.pictures();
    names.map(|name| pictures[name].y)
}

#[test]
fn a_page_slides_down_when_the_section_at_its_end_closes() {
    let views = (1..=4).map(|i| format!("Image(\"{i}\").frame(width: 20, height: 40)\n")).collect::<String>();
    let end = "if open { Image(\"end\").frame(width: 20, height: 80) }";
    let rows = "for i in open ? [1, 2, 3, 4, 5, 6] : [1, 2, 3, 4] key i { Image(\"\\(i)\").frame(width: 20, height: 40) }";
    let list = "if open { for i in [1, 2] key i { Image(\"end\\(i)\").frame(width: 20, height: 40) } }";
    for rows in [format!("{views}{end}"), format!("VStack(spacing: 0) {{ {views} }}\n{end}"), format!("List(spacing: 0) {{ {views}{list} }}"), rows.to_owned()] {
        for meta in ["", "meta structuralAnimation = 1"] {
            let mut stage = page(&rows, meta);
            assert_eq!(tops(&stage, ["3", "4"]), [-60., -20.]);
            if meta.is_empty() {
                stage.animate(ease(1.));
            }
            assert!(stage.draw(1., &[("open", Bool(false))]).is_some());
            assert_eq!((stage.offset("scroll"), tops(&stage, ["3", "4"])), (60., [-60., -20.]), "{rows}");
            stage.draw(1.5, &[]);
            let down = 80. * eased(0.5);
            for (top, old) in tops(&stage, ["3", "4"]).into_iter().zip([-60., -20.]) {
                within(top, old + down, 0.02);
            }
            assert_eq!(stage.draw(2., &[]), None);
            assert_eq!(tops(&stage, ["3", "4"]), [20., 60.]);
        }
    }
}

#[test]
fn views_in_sight_stay_when_a_section_above_them_closes() {
    for motion in ["", r#".animation(duration: 2, curve: "linear")"#] {
        let views = (1..=4).map(|i| format!("Image(\"{i}\").frame(width: 20, height: 40){motion}\n")).collect::<String>();
        let mut stage = page(&format!("if open {{ Image(\"top\").frame(width: 20, height: 80) }}\n{views}"), "");
        stage.animate(ease(1.));
        for (time, changes) in [(1., &[("open", Bool(false))][..]), (1.5, &[]), (2.5, &[]), (3.5, &[])] {
            stage.draw(time, changes);
            assert_eq!((stage.offset("scroll"), tops(&stage, ["3", "4"])), (60., [20., 60.]), "{motion} {time}");
        }
    }
}

#[test]
fn another_page_in_the_same_scroll_view_opens_at_its_top() {
    let mut stage = page(r#"if open { Image("old").frame(width: 20, height: 400) } else { Image("1").frame(width: 20, height: 40); Image("2").frame(width: 20, height: 40) }"#, "");
    stage.animate(ease(1.));
    stage.draw(1., &[("open", Bool(false))]);
    for time in [1.5, 2.] {
        stage.draw(time, &[]);
        assert_eq!((stage.offset("scroll"), tops(&stage, ["1", "2"])), (0., [0., 40.]), "{time}");
    }
}

#[test]
fn what_follows_a_list_stays_with_its_rows() {
    let mut page = Scrolled::open(&Setup { offset: 520., foot: r#"Image("foot").frame(width: 20, height: 20)"#, ..TOP });
    let still = [("27", 0.), ("28", 20.), ("29", 40.), ("30", 60.), ("foot", 80.)];
    check(&page.draw(1., Some(&items(&[&[91, 92]], 1..=30))), &still);
    assert_eq!(page.stage.offset("scroll"), 560.);
    assert_eq!(page.stage.draw(1., &[]), None);
    check(&page.draw(1.5, None), &still);
}

#[test]
fn scrolling_during_a_slide_moves_the_rows_along() {
    let mut page = Scrolled::open(&END);
    page.draw(1., Some(&numbers(1..=31)));
    let left = 20. * (1. - eased(0.5));
    let target = page.stage.offset("scroll") - 30.;
    page.stage.scroll("scroll", target);
    let drawn = page.draw(1.5, None);
    assert_eq!((page.stage.offset("scroll"), page.stage.sticks("scroll")), (target, false));
    within(drawn["30"], 90. + left, 0.02);
    within(drawn["26"], 10. + left, 0.02);
    within(page.draw(2., None)["26"], 10., 0.02);
}

#[test]
fn a_pinned_header_stays_during_the_slide() {
    let mut page = Scrolled::open(&Setup { row: ".sticky(item == 1)", ..END });
    let grown = numbers(1..=31);
    for (time, items, up) in [(1., Some(&grown[..]), 0.), (1.5, None, 20. * eased(0.5)), (2., None, 20.)] {
        let drawn = page.draw(time, items);
        within(drawn["1"], 0., 0.02);
        within(drawn["30"], 80. - up, 0.02);
    }
}

#[test]
fn a_pinned_header_and_its_row_stand_still_when_a_row_comes_below_them() {
    let rows: Vec<_> = (0..12).flat_map(|section| (0..6).map(move |row| section * 100 + row)).collect();
    let grown = numbers(rows[..4].iter().copied().chain([50]).chain(rows[4..].iter().copied()));
    let head = |height: u32, end: &str| format!(r#"Image("h\(item)").frame(width: 20, height: {height}){end}"#);
    let row = r#"Image("b\(item)").frame(width: 20, height: 44)"#;
    for (view, is_mixed) in [
        (format!("if item % 100 == 0 {{ {} }} else {{ {row} }}", head(30, ".sticky()")), false),
        (format!("if item % 100 == 0 {{ {} }}\n{row}", head(30, ".sticky()")), true),
    ] {
        for offset in [50., 100.] {
            let mut stage = Stage::open(&format!(r#"meta structuralAnimation = 1
                state items = {rows:?}
                ScrollView {{ List(spacing: 0) {{ for item in items key item {{ {view} }} }} }}.fillWidth().fillHeight().id("scroll")"#));
            stage.size = [400., 600.];
            stage.draw(0., &[]);
            stage.scroll("scroll", offset);
            stage.draw(0.5, &[]);
            let start = if is_mixed { 250. } else { 206. } - offset;
            for (time, items, moved) in [(0.6, None, 0.), (1., Some(&grown[..]), 0.), (1.5, None, 44. * eased(0.5)), (2., None, 44.)] {
                match items {
                    Some(items) => stage.draw(time, &[("items", List(items))]),
                    None => stage.draw(time, &[]),
                };
                let art = stage.art();
                assert_eq!(art.last().map(|picture| (picture.name.as_str(), picture.frame.y)), Some(("h0", 0.)), "{time}");
                let top = |name: &str| art.iter().find(|picture| picture.name == name).map(|picture| picture.frame.y);
                assert_eq!(top("b0"), is_mixed.then_some(30. - offset), "{time}");
                within(top("b5").unwrap(), start + moved, 0.02);
                assert_eq!(stage.offset("scroll"), offset);
            }
        }
    }
}

#[test]
fn views_of_a_horizontal_list_slide() {
    for (name, count, offset, held) in [("12", 30, 200., 11), ("2", 30, 0., 0), ("2", 5, 0., 0)] {
        let mut stage = Stage::open(&format!(r#"meta structuralAnimation = 1
            state items = {}
            ZStack(alignment: .topLeading) {{ ScrollView(.horizontal) {{ List(axis: .horizontal, spacing: 0) {{ for item in items key item {{ Image("\(item)").frame(width: 20, height: 20) }} }} }}.fillWidth().frame(height: 20).id("scroll") }}.fillWidth().fillHeight()"#, all(count)));
        let grown: Vec<_> = (1..=held).chain([91, 92]).chain(held + 1..=count).collect();
        stage.draw(0., &[]);
        stage.scroll("scroll", offset);
        stage.draw(0.5, &[]);
        assert_eq!(stage.pictures()[name].x, 20.);
        stage.draw(1., &[("items", List(&numbers(grown.iter().copied())))]);
        assert_eq!(stage.pictures()[name].x, 20.);
        let alpha = |stage: &Stage| stage.art().iter().find(|picture| picture.name == "91").map(|picture| picture.alpha);
        assert_eq!(alpha(&stage), None);
        stage.draw(1.5, &[]);
        within(alpha(&stage).unwrap(), eased(0.5), 0.001);
        near(stage.pictures()[name].x, 20. + 40. * eased(0.5));
        stage.draw(2., &[]);
        assert_eq!(stage.pictures()[name].x, 60.);
        if held > 0 {
            for time in [3., 3.5, 4.] {
                stage.draw(time, &[("items", List(&items(&[&[93, 94], &grown], [])))]);
                assert_eq!(stage.pictures()[name].x, 60., "{time}");
            }
        }
    }
}

#[test]
fn a_scrolled_strip_keeps_its_columns_when_others_arrive() {
    for right_to_left in [false, true] {
        for (pull, from, to) in [(None, 0, 100), (Some(30.), 0, 100), (Some(30.), 10, 110)] {
            let mut stage = Stage::open(&format!(r#"meta structuralAnimation = 1
                state items = {:?}
                ScrollView(.horizontal) {{ List(.horizontal, spacing: 4) {{ for item in items key item {{ Image("\(item)").frame(width: 60, height: 80) }} }} }}.frame(width: 400, height: 80).id("scroll")"#, (10..100).collect::<Vec<_>>()));
            stage.size = [400., 80.];
            stage.right_to_left = right_to_left;
            stage.draw(0., &[]);
            let furthest = 90. * 64. - 4. - 400.;
            let along = |distance: f64| if right_to_left { furthest - distance } else { distance };
            stage.scroll("scroll", along(if pull.is_some() { furthest } else { 1_290. }));
            stage.draw(0.5, &[]);
            if let Some(pull) = pull {
                let at = stage.instance("scroll") as usize;
                let node = stage.page(|live| live.page.session().instances()[at].node.0);
                let x = along(furthest + pull);
                let told = [Int(node.into()), Int(stage.identity("scroll") as i64), Double(x), Double(0.), Int(0), Int(0), Double(0.), Double(f64::NAN), Bool(true), Bool(false)];
                let options = [Bool(true), Bool(false), Bool(false), Int(250), Int(16384), Int(64), Bool(true), List(&[])];
                stage.ask(&[Text("place"), List(&stage.surface()), List(&options), List(&[List(&told)]), List(&[]), Bool(true), Int(0), Null]);
                stage.draw(0.6, &[]);
                assert_eq!(stage.offset("scroll"), x);
            }
            let shown = |stage: &Stage| -> BTreeMap<String, f64> { stage.pictures().into_iter().map(|(name, frame)| (name, frame.x)).filter(|&(_, x)| x > -59. && x < 400.).collect() };
            let before = shown(&stage);
            assert!(before.len() > 5);
            for time in [1., 1.5, 2.] {
                stage.draw(time, &[("items", List(&numbers(from..to)))]);
                let after = shown(&stage);
                for (name, x) in &before {
                    within(after[name], *x, 0.01);
                }
            }
        }
    }
}
