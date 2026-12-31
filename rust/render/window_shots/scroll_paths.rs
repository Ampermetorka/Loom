use super::*;

fn page(views: &str) -> String {
    format!(r##"
        state y = 0
        state turned = false
        on turn() {{ turned = true }}
        ZStack(alignment: .topLeading) {{
            ScrollView(offset: $y) {{ Rect().frame(height: 2000).fillWidth() }}.fillWidth().fillHeight()
            {views}
        }}.fillWidth().fillHeight().background("#ffffff")"##)
}

fn at(views: &str, offset: f64, right_to_left: bool) -> Shot {
    let mut shown = Shown::directed(&compiled(&page(views), Trust::App), [200., 300.], 2., 0., Trust::App, right_to_left);
    if offset > 0. {
        shown.scroll(199., 299., -offset);
    }
    shown.at(0.001).shot()
}

fn moved(before: &Shot, after: &Shot, beyond: u8) -> usize {
    before.picture.pixels().zip(after.picture.pixels()).filter(|(a, b)| a.0.iter().zip(b.0).any(|(a, b)| a.abs_diff(b) > beyond)).count()
}

fn drawn(view: &str, path: &str, offset: f64, placed: &str, right_to_left: bool, slack: u8) {
    let [shown, expected, before] = [format!("{view}{path}"), placed.to_owned(), view.to_owned()].map(|views| at(&views, offset, right_to_left));
    assert_eq!(moved(&shown, &expected, slack), 0, "{view}{path}");
    assert!(moved(&shown, &before, 0) > 100, "the view does not move: {view}{path}");
}

#[test]
fn a_path_draws_a_view_as_one_placed_there_by_hand() {
    let card = r##"
        HStack(spacing: 4) { Circle().fill("#0060c0").frame(width: 20, height: 20); Text("Name").font(size: 14).color("#ffffff") }
            .padding(6).background("#c00000").cornerRadius(9).clip()"##;
    let path = |scale: &str| format!(".scrollPath(offset: 0, at: [0, 200], x: [10, 50], y: [200, 40], scale: {scale}, opacity: [1, 0.5])");
    drawn(&format!("{card}.offset(x: 10, y: 200)"), &path("[1, 0.5]"), 100., &format!("{card}.anchor(.topLeading).scale(0.75).opacity(0.75).offset(x: 30, y: 120)"), false, 0);
    drawn(&format!("{card}.anchor(.topLeading).scale(2).offset(x: 10, y: 200)"), &path("[2, 1]"), 200., &format!("{card}.opacity(0.5).offset(x: 50, y: 40)"), false, 0);
    drawn(&format!("{card}.offset(y: 900)"), ".scrollPath(offset: 0, at: [0, 200], y: [900, 40])", 200., &format!("{card}.offset(y: 40)"), false, 0);
}

#[test]
fn a_turned_view_is_scaled_before_its_turn_and_moved_after_it() {
    let turned = r##"ZStack(alignment: .topLeading) { Rect().fill("#c00000").frame(width: 60, height: 60)"##;
    let turn = r#"}.frame(width: 60, height: 60).rotation3D(50, axis: "y", perspective: 200)"#;
    let path = ".scrollPath(offset: 0, at: [0, 200], x: [20, 60], y: [200, 40], scale: [1, 0.5])";
    drawn(&format!("{turned} {turn}.offset(x: 20, y: 200)"), path, 200., &format!("{turned}.anchor(.topLeading).scale(0.5) {turn}.offset(x: 60, y: 40)"), false, 12);
}

#[test]
fn a_path_brings_a_view_out_of_transparency_and_back_into_it() {
    let view = r##"Rect().fill("#c00000").frame(width: 40, height: 40)"##;
    drawn(&format!("{view}.opacity(0)"), ".scrollPath(offset: 0, at: [0, 100], opacity: [0, 1])", 100., view, false, 0);
    let fades = format!("{view}.scrollPath(offset: 0, at: [0, 100], opacity: [1, 0])");
    assert!(moved(&at(&fades, 0., false), &at("", 0., false), 0) > 100);
    assert_eq!(moved(&at(&fades, 100., false), &at("", 100., false), 0), 0);
}

#[test]
fn a_path_is_drawn_the_other_way_in_a_right_to_left_interface() {
    let view = |width: u32, height: u32| format!(r##"Rect().fill("#c00000").frame(width: {width}, height: {height})"##);
    let path = ".scrollPath(offset: 0, at: [0, 200], x: [10, 50], y: [100, 0], scale: [1, 0.5])";
    drawn(&format!("{}.offset(x: 10, y: 100)", view(40, 20)), path, 200., &format!("{}.offset(x: 50)", view(20, 10)), true, 0);
}

#[test]
fn a_view_of_a_row_follows_the_scroll_that_carries_the_row() {
    let mut list = Shown::open(r##"
        ScrollView { List(spacing: 0) { for row in range(40) key row {
            ZStack(alignment: .topLeading) { Rect().fill("#e0e0e0").fillWidth().fillHeight(); Rect().fill("#c00000").frame(width: 20, height: 20).scrollPath(offset: 0, at: [0, 1000], x: [0, 100]) }.fillWidth().frame(height: 50)
        }.rowHeight(50) } }.fillWidth().fillHeight()"##, 200., 300., 2.);
    for left in [10_u32, 20, 30] {
        let picture = list.scroll(100., 150., -100.).at(f64::from(left)).shot().picture;
        let red: Vec<_> = (0..400).filter(|&x| picture.get_pixel(x, 220).0[1] < 100).collect();
        assert_eq!(red, (left * 2..left * 2 + 40).collect::<Vec<_>>());
    }
}

#[test]
fn a_part_that_lifts_out_of_its_block_leaves_from_where_the_path_put_it() {
    let mut shown = Shown::open(&page(r##"
        if !turned {
            ZStack(alignment: .topLeading) {
                Rect().fill("#000000").frame(width: 40, height: 40).scrollPath(offset: 0, at: [0, 200], x: [0, 30]).transition("|fade/1/linear+blur8+lift")
            }.scrollPath(offset: 0, at: [0, 200], y: [0, 100]).transition("|fade/0.2/linear")
        }"##), 200., 300., 1.);
    let middle = |shot: Shot| {
        let ink = |x: u32, y: u32| f64::from(250_u8.saturating_sub(shot.picture.get_pixel(x, y).0[0]));
        let (mut all, mut across, mut down) = (0., 0., 0.);
        for (x, y) in (0..100).flat_map(|x| (70..170).map(move |y| (x, y))) {
            all += ink(x, y);
            across += ink(x, y) * (f64::from(x) + 0.5);
            down += ink(x, y) * (f64::from(y) + 0.5);
        }
        assert!(all > 0.);
        [across / all, down / all]
    };
    let rest = middle(shown.scroll(199., 299., -200.).at(1.).shot());
    let first = middle(shown.send("turn", &[]).shot());
    let half = middle(shown.at(1.5).shot());
    for place in [rest, first, half] {
        assert!((place[0] - 50.).abs() < 0.5 && (place[1] - 120.).abs() < 0.5, "{place:?}");
    }
}
