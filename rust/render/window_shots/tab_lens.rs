use super::*;

const BAR: &str = r##"
meta tabGroup = "tabs"
meta tabGroupState = "group"
state tabs = ["a", "b", "c", "d"]
state group = ["selected": 1, "reorder": false, "hidden": false]
on tabSelect(index, dragged) { group = [...group, "selected": index] }
ZStack(alignment: .topLeading) {
    Rect().fill("#ffffff").frame(width: 440, height: 100)
    ZStack(alignment: .topLeading) {
        ZStack(alignment: .topLeading) {
            for i in range(count(tabs)) key tabs[i] {
                ZStack(alignment: .topLeading) {
                    ZStack { Rect().fill("#00c000").frame(width: 24, height: 24) }.frame(width: 24, height: 24).margin(leading: 37, top: 8).id("tabs.icon." + tabs[i])
                }.frame(width: 98, height: 40).margin(leading: 4 + i * 98, top: 4).id("tabs.item." + tabs[i])
            }
        }.id("tabs.items").frame(width: 400, height: 48)
    }.id("tabs").frame(width: 400, height: 48).glass(radius: 24).margin(leading: 20, top: 26)
}.fillWidth().fillHeight()
"##;
const INKS: &str = "meta tabGroupInk = \"text\"\nmeta tabGroupSelectedInk = \"accent\"\n";
const ELASTIC: &str = "meta tabGroupElasticSelection = true\n";
const ROW: &str = ".id(\"tabs.items\")";
const GROUP: &str = ".id(\"tabs\")";
const MIDDLE: f64 = 50.;

fn swapped(source: &str, old: &str, new: &str) -> String {
    assert!(source.contains(old), "{old}");
    source.replace(old, new)
}

fn plain() -> String {
    swapped(BAR, ".glass(radius: 24)", "")
}

fn picked(source: &str) -> String {
    swapped(source, "\"reorder\": false", "\"reorder\": true")
}

fn item(index: usize, shift: f64) -> f64 {
    20. + 4. + 98. * index as f64 + 49. + shift
}

fn open(source: &str, dark: bool) -> Shown {
    let mut shown = Shown::open(source, 440., 100., 2.);
    shown.dark(dark).lenses(true);
    shown
}

impl Shown {
    fn holds(&mut self, index: usize) -> &mut Self {
        self.press(item(index, 0.), MIDDLE).play(180)
    }

    fn pulls(&mut self, x: f64) -> &mut Self {
        self.drag(x, MIDDLE).play(180)
    }
}

impl Shot {
    fn dot(&self, x: f64, y: u32) -> [i32; 3] {
        let [r, g, b, _] = self.picture.get_pixel((x * 2.) as u32, y).0;
        [r, g, b].map(i32::from)
    }

    fn wide(&self, around: f64, belongs: impl Fn([i32; 3]) -> bool) -> f64 {
        (-60..60).filter(|&step| belongs(self.dot(around + f64::from(step) / 2., 100))).count() as f64
    }

    fn high(&self, x: f64, belongs: impl Fn([i32; 3]) -> bool) -> usize {
        (0..200).filter(|&y| belongs(self.dot(x, y))).count()
    }
}

fn is_green([r, g, b]: [i32; 3]) -> bool {
    g > 150 && r < 90 && b < 90
}

fn is_blue([r, _, b]: [i32; 3]) -> bool {
    b > 170 && b > r + 60
}

fn close(value: f64, expected: f64, accuracy: f64) -> bool {
    (value - expected).abs() <= accuracy
}

#[test]
fn without_the_lens_the_bar_looks_as_without_glass() {
    type Play = fn(&mut Shown);
    let plays: [Play; 3] = [|_| {}, |shown| { shown.holds(1); }, |shown| { shown.holds(1).pulls(200.); }];
    for dark in [false, true] {
        for (index, play) in plays.into_iter().enumerate() {
            let look = |lens: bool, flat: bool| {
                let mut shown = open(&plain(), dark);
                shown.lenses(lens);
                if flat {
                    shown.surface.flat_glass = true;
                }
                play(&mut shown);
                shown.shot()
            };
            let calm = look(false, false);
            assert_eq!(calm, look(false, true));
            assert_eq!(calm == look(true, false), index == 0, "a resting lens in a bar without glass is the flat marker");
        }
    }
}

#[test]
fn a_glass_bar_marks_the_selected_tab_at_rest() {
    for dark in [false, true] {
        let rest = open(BAR, dark).shot();
        assert!(rest.dot(item(1, -35.), 100)[1] < rest.dot(item(2, -35.), 100)[1] - 8, "{dark}");
    }
}

#[test]
fn the_lens_of_a_bar_that_stretches_stays_glass() {
    let mut shown = open(&format!("{ELASTIC}{BAR}"), false);
    let held = shown.holds(1).shot().wide(item(1, 0.), is_green);
    let dragged = shown.pulls(item(1, 4.)).shot().wide(item(1, 0.), is_green);
    assert!(held > 54., "{held}");
    assert!(close(dragged, held, 3.), "{held} {dragged}");
}

#[test]
fn the_lens_enlarges_the_icon_below_it_and_keeps_its_colors() {
    for source in [BAR, &plain()] {
        let mut shown = open(source, false);
        assert_eq!(shown.shot().wide(item(1, 0.), is_green), 48.);
        let pressed = shown.holds(1).shot();
        assert!(close(pressed.wide(item(1, 0.), is_green), 48. * 1.16, 3.));
        assert_eq!(pressed.wide(item(2, 0.), is_green), 48., "only the tab under the lens grows");
    }
}

#[test]
fn a_lifted_lens_bends_what_lies_below_it_and_has_an_outline_and_a_colored_rim() {
    let page = "Rect().fill(\"#ffffff\").frame(width: 440, height: 100)";
    let striped = swapped(&picked(&plain()), page, &format!("{page}\nRect().fill(\"#000000\").frame(width: 6, height: 100).margin(leading: 220)"));
    let source = swapped(&striped, "#00c000", "#00c00080");
    for (name, from) in [("the selected tab", 1), ("a picked tab", 0)] {
        let mut shown = open(&source, false);
        shown.holds(from);
        if from == 0 {
            shown.pulls(item(1, 0.));
        }
        let lens = shown.shot();
        let (left, right) = (item(1, -57.), item(1, 57.));
        let rim = lens.dot(left + 0.5, 96);
        assert!(lens.dot(right, 100)[1] < 200, "{name}: the outline");
        assert!(lens.dot(right - 4., 100)[1] > 200, "{name}: the stripe moves away from the end of the lens");
        assert!(rim[0] > rim[2] + 30, "{name}: the rim {rim:?}");
        assert!((lens.dot(item(1, 0.), 100)[0] - 127).abs() <= 10, "{name}: an icon that lets light through is drawn once");
    }
}

#[test]
fn tabs_that_stand_in_the_group_itself_lie_above_the_lens() {
    let mut shown = open(&swapped(BAR, ROW, ""), false);
    let rest = shown.shot();
    let pressed = shown.holds(1).shot();
    for picture in [&rest, &pressed] {
        assert_eq!(picture.wide(item(1, 0.), is_green), 48.);
    }
    assert_ne!(pressed.dot(item(1, 0.), 48), rest.dot(item(1, 0.), 48), "the lens reaches over the bar");
}

#[test]
fn in_a_bar_that_fades_the_marker_is_flat() {
    let source = picked(&swapped(&plain(), GROUP, ".id(\"tabs\").opacity(0.5)"));
    for from in [1, 0] {
        let mut shown = open(&source, false);
        shown.holds(from);
        if from == 0 {
            shown.pulls(item(1, 0.));
        }
        let marked = shown.shot();
        for (x, y) in [(item(1, 30.), 60), (item(1, -30.), 100), (item(1, 30.), 140)] {
            let [r, g, b] = marked.dot(x, y);
            assert!(close(r.into(), 255. * (1. - 0.08 * 0.5), 2.), "{from}: {r}");
            assert_eq!([g, b], [r, r], "{from}");
        }
    }
}

#[test]
fn copies_of_a_bar_are_drawn_under_the_lens_too() {
    let size = ".frame(width: 400, height: 48)";
    let copied = |source: &str, element: &str| swapped(source, &format!("{element}{size}"), &format!("{element}{size}.replicate(count: 2, y: 40)"));
    for (name, source, presses) in [
        ("a bar", copied(&plain(), GROUP), true), ("a bar without a row", copied(&swapped(&plain(), ROW, ""), GROUP), true), ("a row", copied(&plain(), ROW), false),
    ] {
        let mut shown = open(&source, false);
        for pressed in [false, true] {
            if pressed && presses {
                shown.holds(1);
            }
            let picture = shown.shot();
            for y in [100, 180] {
                assert!(is_green(picture.dot(item(2, 0.), y)), "{name} at {y}");
            }
        }
    }
}

#[test]
fn the_lens_colors_the_icons_with_the_inks_of_the_document() {
    for dark in [false, true] {
        let is_neutral = |p: [i32; 3]| p.iter().max().unwrap() - p.iter().min().unwrap() < 12 && if dark { p[1] > 215 } else { p[1] < 45 };
        let mut shown = open(&format!("{INKS}{BAR}"), dark);
        let rest = shown.shot();
        let pressed = shown.holds(1).shot();
        let between = shown.pulls(item(1, 49.)).shot();
        assert_eq!(rest.wide(item(1, 0.), is_blue), 48.);
        assert_eq!(rest.wide(item(2, 0.), is_neutral), 48.);
        assert!(close(pressed.wide(item(1, 0.), is_blue), 48. * 1.16, 3.));
        assert_eq!(pressed.wide(item(2, 0.), is_neutral), 48.);
        assert!(between.wide(item(1, 0.), is_blue) > 10.);
        assert!(between.wide(item(2, 0.), is_blue) > 10.);
        assert_eq!(between.wide(item(3, 0.), is_neutral), 48.);
        let middle = between.dot(item(1, 8.), 88);
        let mut x = item(1, 49. - 57.) + 3.;
        while x < item(1, 8.) {
            let p = between.dot(x, 88);
            assert!(p.iter().zip(middle).all(|(a, b)| (a - b).abs() < 12), "the icon beside the lens shines into it at {x}: {p:?}, {middle:?}");
            x += 0.5;
        }
    }
}

#[test]
fn the_ink_slides_with_its_tab() {
    let icon = "ZStack { Rect().fill(\"#00c000\")";
    let marked = swapped(BAR, icon, &format!("Rect().fill(\"#ff00ff\").frame(width: 4, height: 24).margin(leading: 65, top: 8)\n{icon}"));
    let source = INKS.to_owned() + &swapped(&marked, "on tabSelect", "on drop() { withAnimation(20) { tabs = [\"b\", \"c\", \"d\"] } }\non tabSelect");
    let mut shown = open(&source, false);
    shown.send("drop", &[]);
    let end = |picture: &Shot| (0..880_u32).rfind(|&x| matches!(picture.picture.get_pixel(x, 100).0, [r, g, b, _] if r > 200 && g < 90 && b > 200)).unwrap();
    let half = shown.at(10.).shot();
    let last = end(&half);
    assert!(last > end(&shown.at(30.).shot()) + 20, "the last tab is on its way");
    let ink = (last - 70..last - 8).filter(|&x| half.picture.get_pixel(x, 100).0[..3].iter().all(|&part| part < 60)).count();
    assert!(close(ink as f64, 48., 2.), "the icon lies beside the mark of its tab: {ink}");
}

#[test]
fn the_color_of_the_selected_tab_has_the_shape_of_the_bent_icon() {
    let [icons, colored] = [BAR.to_owned(), format!("{INKS}{BAR}")].map(|source| open(&source, false).holds(1).pulls(item(1, 49.)).shot());
    let (left, right) = ((item(1, -8.) * 2.) as u32 + 10, (item(1, 106.) * 2.) as u32 - 10);
    let missed = (left..right).flat_map(|x| (40..160).map(move |y| (f64::from(x) / 2., y))).filter(|&(x, y)| {
        let [r, _, b] = colored.dot(x, y);
        is_green(icons.dot(x, y)) && b < r + 40
    }).count();
    assert!(missed < 20, "{missed}");
}

#[test]
fn the_light_under_the_finger_in_an_elastic_bar_falls_on_the_icons_beside_the_lens() {
    let [calm, lit] = ["", ELASTIC].map(|meta| open(&format!("{meta}{INKS}{BAR}"), false).holds(1).shot().dot(item(2, 0.), 100)[1]);
    assert!(lit > calm + 8, "{calm} {lit}");
}

#[test]
fn a_picked_tab_keeps_the_icons_in_their_own_colors() {
    let shot = open(&format!("{INKS}{}", picked(BAR)), false).holds(0).pulls(item(0, 40.)).shot();
    for tab in [item(0, 40.), item(1, 0.), item(2, 0.)] {
        assert!(shot.wide(tab, is_green) > 40.);
    }
    assert_eq!(shot.high(item(0, 40.), is_green), 48, "the picked lens does not bend its own tab");
}

#[test]
fn tabs_that_do_not_fit_keep_a_horizontal_swipe() {
    let source = r#"Segments(titles: ["Posts", "Media", "Files", "Links", "Voice", "Music", "Groups"], selected: 0, fit: true).id("tabs")"#;
    for (width, expected) in [(200., 1), (900., 0)] {
        let mut shown = Shown::open(source, width, 40., 1.);
        shown.shot();
        let page = &mut shown.page;
        let tabs = page.named_instance("tabs").unwrap();
        let frame = page.inspected_frame(tabs).unwrap();
        let x = frame.x + frame.width / 2.;
        let mut swipe = |y| page.horizontal_swipe(Point { x, y }).unwrap().0;
        assert_eq!(swipe(frame.y + frame.height / 2.), expected);
        assert_eq!(swipe(frame.y + frame.height + 1.), 0);
    }
}
