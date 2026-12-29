use crate::{
    desktop_input::{Screen, near},
    picture::Picture,
    pointer::surface,
};
use loom_runtime::{model::Value, page::Surface};

fn shot(parts: &str) -> Picture {
    let source = format!("ZStack(alignment: .topLeading) {{ {parts} }}.frame(width: 120, height: 20).margin(10)");
    Screen::open(&source, surface(140., 40.)).picture()
}

fn track(color: &str, width: i32) -> String {
    format!("Rect().background({color}).cornerRadius(2).frame(width: {width}, height: 4).offset(x: 0, y: 8)")
}

#[test]
fn a_plain_slider_has_a_round_knob_as_tall_as_the_view() {
    let knob = "Circle().background(\"#ffffff\").frame(width: 20, height: 20).shadow(color: \"#000000\", opacity: 0.25, radius: 2, x: 0, y: 1).offset(x: 50, y: 0)";
    let drawn = shot(&format!("{}; {}; {knob}", track(".blue", 120), track(".red", 60)));
    let slider = |value: &str| shot(&format!("Slider({value}).background(.blue).frame(width: 120, height: 20)"));
    assert_eq!(slider("0.5).tint(.red"), drawn);
    assert_eq!(slider("0.5).foreground(.red"), drawn);
    assert_ne!(slider("0.6).tint(.red"), drawn);
}

#[test]
fn a_track_slider_has_a_flat_knob_with_a_ring() {
    let knob = "Circle().background(.black).frame(width: 20, height: 20).offset(x: 50, y: 0); Circle().background(.green).frame(width: 18, height: 18).offset(x: 51, y: 1)";
    let slider = "Slider(0.5, lineWidth: 4).tint(.red).background(.blue).foreground(.green).borderColor(.black).frame(width: 120, height: 20)";
    let filled = "ZStack(alignment: .topLeading) { Rect().background(.red).cornerRadius(2).frame(width: 60, height: 4) }.frame(width: 120, height: 4).cornerRadius(2).clip().offset(x: 0, y: 8)";
    assert_eq!(shot(slider), shot(&format!("{}; {filled}; {knob}", track(".blue", 120))));
}

#[test]
fn a_click_on_a_padded_slider_follows_its_track() {
    for (option, track) in [("", 200.), (", knob: 20", 180.), (", lineWidth: 3", 200.)] {
        for right_to_left in [false, true] {
            let (padding, inset) = if right_to_left { ("h: 25", 25.) } else { ("leading: 40, trailing: 10", 40.) };
            let source = format!("state v = 50.0\nSlider(value: $v, min: 0, max: 100{option}).padding({padding}).frame(width: 250, height: 22)");
            let mut screen = Screen::open(&source, Surface { right_to_left, ..surface(250., 22.) });
            let start = inset + (200. - track) / 2. + track / 4.;
            screen.click(if right_to_left { 250. - start } else { start }, 11.);
            let Value::Double(value) = screen.value("v") else { panic!("{:?}", screen.value("v")) };
            assert!(near(value, 25., 0.5), "{option} {right_to_left}: {value}");
        }
    }
}
