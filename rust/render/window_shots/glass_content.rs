use super::*;

const GRAY: [u8; 3] = [128; 3];
const RED: [u8; 3] = [255, 0, 0];

fn open(source: &str) -> Shown {
    let mut shown = Shown::open(source, 400., 300., 2.);
    glass::set_window_effects(true);
    shown.lit();
    shown
}

fn shot(source: &str) -> Shot {
    open(source).shot()
}

#[test]
fn the_children_are_drawn_bent_into_the_glass_above_them() {
    let [plain, lensed] = ["", ", contentLensing: true"].map(|lensing| shot(&format!(r##"
        ZStack(alignment: .topLeading) {{
            Rect().fill("#808080").frame(width: 400, height: 300)
            ZStack(alignment: .topLeading) {{
                Rect().fill("#FF0000").frame(width: 200, height: 20).offset(x: 0, y: 20)
                Rect().fill("#0000FF").frame(width: 200, height: 6).offset(x: 0, y: 3)
            }}.frame(width: 200, height: 150).glass(radius: 12{lensing}).offset(x: 100, y: 75)
        }}.frame(width: 400, height: 300)"##)));
    assert_eq!(plain.rgb(200., 105.)[0], 255);
    let [r, g, _] = lensed.rgb(200., 105.);
    assert!(r > 200 && g < 60);
    let different = (150..=180).map(|y| f64::from(y) / 2.).filter(|&y| plain.rgb(200., y) != lensed.rgb(200., y)).count();
    assert!(different > 4, "{different}");
    assert_eq!(lensed.rgb(200., 30.), plain.rgb(200., 30.));
}

#[test]
fn a_scaled_glass_bends_its_children_at_its_size() {
    let bar = |zoom: f64, lensing: bool| {
        let picture = shot(&format!(r##"
            ZStack {{
                Rect().fill("#808080").frame(width: 400, height: 300)
                ZStack(alignment: .topLeading) {{
                    Rect().fill("#FF0000").frame(width: 200, height: 2).offset(y: 6)
                }}.frame(width: 200, height: 150).glass(radius: 12, contentLensing: {lensing}).scale({zoom})
            }}.frame(width: 400, height: 300)"##));
        let top = 150. - 75. * zoom;
        (0..=(24. * zoom) as u32).map(|step| f64::from(step) / 2.).find(|step| picture.rgb(200., top + step)[1] < 60).unwrap() / zoom
    };
    let (plain, rest) = (bar(1., false), bar(1., true));
    assert!(rest < plain - 1., "{rest} {plain}");
    for zoom in [0.6, 1.5] {
        assert!((bar(zoom, true) - rest).abs() <= 0.6 / zoom, "{zoom}");
    }
}

#[test]
fn a_rounded_parent_cuts_the_children_of_a_scaled_glass() {
    for zoom in [0.6, 1.5] {
        let card = shot(&format!(r##"
            ZStack {{
                Rect().fill("#808080").frame(width: 400, height: 300)
                ZStack {{
                    ZStack {{ Rect().fill("#FF0000").frame(width: 200, height: 150) }}.frame(width: 200, height: 150).glass(radius: 0, contentLensing: true)
                }}.frame(width: 200, height: 150).cornerRadius(40).clip().scale({zoom})
            }}.frame(width: 400, height: 300)"##));
        for (x, y) in [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)] {
            assert_eq!(card.rgb(200. + x * 96. * zoom, 150. + y * 71. * zoom), GRAY, "{zoom} {x} {y}");
        }
        assert_eq!(card.rgb(200., 150.), RED);
    }
}

#[test]
fn the_children_end_at_the_glass_with_their_own_alpha_and_below_the_next_view() {
    let [clear, plain, lensed] = [(false, false), (true, false), (true, true)].map(|(content, lensing)| shot(&format!(r##"
        ZStack(alignment: .topLeading) {{
            Rect().fill("#444444").frame(width: 400, height: 300)
            ZStack(alignment: .topLeading) {{
                if {content} {{ Rect().fill("#ff0000").opacity(0.5).frame(width: 240, height: 80).offset(x: -20) }}
            }}.frame(width: 200, height: 150).glass(radius: 40, contentLensing: {lensing}).offset(x: 100, y: 75)
            Rect().fill("#0000ff").frame(width: 20, height: 20).offset(x: 190, y: 100)
        }}.frame(width: 400, height: 300)"##)));
    for (x, y) in [(90., 120.), (102., 78.)] {
        assert_ne!(plain.rgb(x, y), clear.rgb(x, y));
        assert_eq!(lensed.rgb(x, y), clear.rgb(x, y));
    }
    assert_eq!(lensed.rgb(200., 110.), [0, 0, 255]);
    assert_eq!(lensed.rgb(200., 190.), clear.rgb(200., 190.));
    assert!(lensed.rgb(200., 130.).iter().zip(plain.rgb(200., 130.)).all(|(a, b)| a.abs_diff(b) <= 2));
}

#[test]
fn a_glass_that_fades_fades_its_tint_and_its_children_once() {
    for lensing in [false, true] {
        for look in ["", ", tint: \"#00FF00\"", ", interactive: true", ", tint: \"#00FF00\", interactive: true"] {
            let drawn = |children: bool, opacity: f64| shot(&format!(r##"
                ZStack(alignment: .topLeading) {{
                    Rect().fill("#808080").frame(width: 400, height: 300)
                    ZStack(alignment: .topLeading) {{
                        if {children} {{ Rect().fill("#FF0000").frame(width: 200, height: 20).offset(x: 0, y: 20) }}
                    }}.frame(width: 200, height: 150).glass(radius: 12, contentLensing: {lensing}{look}).offset(x: 100, y: 75).opacity({opacity})
                }}.frame(width: 400, height: 300)"##)).rgb(200., 105.);
            let check = |picture: [u8; 3], below: [u8; 3], above: [u8; 3], opacity: f64, what: &str| {
                for ((a, b), c) in picture.into_iter().zip(below).zip(above) {
                    let mixed = f64::from(b) * (1. - opacity) + f64::from(c) * opacity;
                    assert!((f64::from(a) - mixed).abs() <= 3., "{what}, lensing {lensing}{look}, opacity {opacity}: {a} {mixed}");
                }
            };
            let opaque = drawn(false, 1.);
            for opacity in [0.01, 0.5] {
                let glass = drawn(false, opacity);
                check(glass, GRAY, opaque, opacity, "glass");
                check(drawn(true, opacity), glass, RED, opacity, "child");
            }
        }
    }
}

#[test]
fn continuous_corners_of_a_child_keep_their_shape_inside_the_glass() {
    let [plain, continuous, circular] = [(false, "continuous"), (true, "continuous"), (true, "circular")].map(|(lensing, curve)| shot(&format!(r##"
        ZStack {{
            Rect().fill("#808080").fillWidth().fillHeight()
            ZStack {{
                Rect().fill("#FF0000").frame(width: 140, height: 120).cornerRadius(32, curve: "{curve}")
            }}.frame(width: 260, height: 200).glass(radius: 20, contentLensing: {lensing})
        }}.fillWidth().fillHeight()"##)).rgb(269.5, 179.));
    assert_eq!(continuous, plain);
    assert!(continuous[0] < circular[0] - 15);
    assert!(circular[0] > 220 && circular[1] < 60);
}

#[test]
fn the_children_change_without_the_glass() {
    let mut shown = open(r##"
        state on = false
        on light() { on = true }
        ZStack {
            ZStack {
                Rect().fill(on ? "#00ff00" : "#ff0000").frame(width: 140, height: 48)
            }.frame(width: 140, height: 48).glass(radius: 24, contentLensing: true)
        }.fillWidth().fillHeight()"##);
    assert_eq!(shown.shot().rgb(200., 150.), RED);
    let changed = shown.send("light", &[]).shot();
    assert_eq!(changed.rgb(200., 150.), [0, 255, 0]);
    assert_ne!(changed.rgb(131., 127.), [0, 255, 0]);
}

#[test]
fn moving_children_go_through_the_places_of_still_ones_inside_the_lens() {
    let page = |x: &str| open(&format!(r##"
        state moved = false
        on go() {{ moved = true }}
        ZStack {{
            ZStack(alignment: .topLeading) {{
                Rect().fill("#ff0000").frame(width: 20, height: 60).offset(x: {x}).animation(duration: 1, curve: "linear")
            }}.frame(width: 160, height: 60).glass(radius: 30, contentLensing: true)
        }}.fillWidth().fillHeight()"##));
    let mut moving = page("moved ? 120 : 20");
    let first = moving.shot();
    let middle = moving.send_at(1., "go", &[]).at(1.5).shot();
    assert_ne!(first, middle);
    assert_eq!(middle, page("70").shot());
}

#[test]
fn the_children_scroll_with_their_glass() {
    let mut shown = open(r##"
        ScrollView {
            VStack(spacing: 0) {
                ZStack {
                    Rect().fill("#ff0000").frame(width: 160, height: 48)
                }.frame(width: 160, height: 48).glass(radius: 24, contentLensing: true).margin(top: 100)
                Rect().frame(width: 10, height: 900)
            }.fillWidth()
        }.frame(width: 400, height: 300)"##);
    assert_eq!(shown.shot().rgb(200., 124.), RED);
    let moved = shown.scroll(200., 150., -40.).at(1.).shot();
    assert_eq!(moved.rgb(200., 84.), RED);
    for (x, y) in [(200., 124.), (121., 62.)] {
        assert_ne!(moved.rgb(x, y), RED);
    }
}

#[test]
fn children_that_the_lens_cannot_bend_leave_the_glass_in_place() {
    for child in ["ZStack {}.frame(width: 70, height: 30).glass()", "Rect().fill(.green).frame(width: 80, height: 30).blend(.multiply)"] {
        let [plain, lensed] = [false, true].map(|lensing| shot(&format!(r#"
            ZStack {{
                ZStack {{
                    Rect().fill(.blue).frame(width: 160, height: 60)
                    {child}
                }}.frame(width: 140, height: 48).glass(radius: 24, contentLensing: {lensing})
            }}.fillWidth().fillHeight()"#)));
        assert_eq!(plain, lensed, "{child}");
    }
}

#[test]
fn flat_glass_never_bends_its_children() {
    let [plain, lensed] = [false, true].map(|lensing| {
        let mut shown = open(&format!("ZStack {{ Text(\"Foreground\") }}.frame(width: 200, height: 48).glass(radius: 24, contentLensing: {lensing})"));
        shown.surface.flat_glass = true;
        shown.at(0.5).shot()
    });
    assert_eq!(plain, lensed);
}
