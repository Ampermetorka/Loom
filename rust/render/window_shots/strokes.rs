use super::*;

fn drawn(svg: &str, frames: &str, now: f64) -> Shot {
    let source = format!("VStack {{ Svg(\"\"\"{svg}\"\"\").stroke(start: 0, end: 1).frame(width: 100, height: 100).keyframes({frames}, duration: 1, curve: \"linear\") }}.fillWidth().fillHeight().background(\"#ffffff\")");
    Shown::open(&source, 120., 120., 1.).shots(&[0., now])
}

#[test]
fn keyframes_of_a_stroke_move_the_paths_of_a_picture() {
    let line = r##"<svg viewBox="0 0 100 100"><path d="M10 80 L40 20 L60 70 L90 20" fill="none" stroke="#000000" stroke-width="6"/></svg>"##;
    let dashes = r##"<svg viewBox="0 0 100 100"><path d="M10 50 L90 50" fill="none" stroke="#000000" stroke-width="6" stroke-dasharray="16 10"/></svg>"##;
    assert_eq!(distinct(&[0.25, 0.5, 0.75].map(|now| drawn(line, "strokeEnd: [0, 1]", now))), 3);
    assert_eq!(distinct(&[0.25, 0.75].map(|now| drawn(dashes, "lineDashPhase: [0, 26]", now))), 2);
    assert_eq!(distinct(&[0.25, 0.75].map(|now| drawn(line, "lineWidth: [2, 14]", now))), 2);
}

#[test]
fn a_picture_shows_the_middle_of_a_changed_shape() {
    for (view, side) in [
        (r##"Path(on ? "M0 0 H100 V90 H0 Z" : "M0 0 H100 V10 H0 Z").contentMode("original").fill("#ff0000")"##, 100),
        (r##"Path("M0 50 H100").contentMode("original").border("#ff0000", 8).stroke(end: on ? 1 : 0)"##, 100),
        (r##"Svg("""<svg viewBox="0 0 100 100"><g opacity="0.5"><path d="M0 50 H100" stroke="#ff0000" stroke-width="8"/><path d="M50 0 V100" stroke="#ff0000" stroke-width="8"/></g></svg>""").stroke(end: on ? 1 : 0)"##, 100),
        (r##"Svg("""<svg viewBox="0 0 100 100"><path d="M0 50 H100" stroke="#ff0000" stroke-width="8"/></svg>""").stroke(end: on ? 1 : 0)"##, 100),
        (r##"Rect().fill("#0000ff").border("#ff0000", top: on ? 80 : 10)"##, 100),
        (r##"Rect().fill("#0000ff").shadow(color: "#ff0000", radius: on ? 24 : 2, y: 0, opacity: 1)"##, 60),
        (r##"Text("Glow").shadow(color: "#ff0000", radius: 2, y: on ? 24 : 2, opacity: 1, path: false)"##, 60),
        (r##"Text("Glow").shadowStyle(on ? null : ["color": "#ff0000", "radius": 2, "y": 24, "opacity": 1, "path": false])"##, 60),
        (r##"Path("M0 60 L30 0 L60 60 Z").fill("#0000ff").shadow(color: "#ff0000", radius: on ? 24 : 2, y: 0, opacity: 1)"##, 60),
    ] {
        let play = |animation: &str| {
            let mut shown = Shown::open(&format!("state on = false\non go() {{ on = true }}\nZStack {{ {view}.frame(width: {side}, height: {side}){animation} }}"), 100., 100., 1.);
            [shown.shot(), shown.send("go", &[]).at(5.).shot(), shown.at(11.).shot()]
        };
        let [old, middle, new] = play(".animation(duration: 10, curve: \"linear\")");
        let [before, _, after] = play("");
        assert_eq!(old, before, "{view}");
        assert_eq!(new, after, "{view}");
        assert_eq!(distinct(&[old, middle, new]), 3, "{view}");
    }
}

#[test]
fn the_padding_of_a_picture_moves_with_the_animation() {
    let pictures = Pictures::new().bitmap("face", [10, 6], 1., |_, _| [255, 0, 0, 255]);
    pictures.show();
    let mut shown = Shown::open(r##"
        state on = false
        on go() { on = true }
        ZStack(alignment: .topLeading) { Image("face").contentMode("stretch").frame(width: 100, height: 60).padding(on ? 20 : 0).animation(duration: 1, curve: "linear") }.fillWidth().fillHeight().background("#ffffff")
    "##, 200., 200., 1.);
    let red = |shot: &Shot| {
        let places = || shot.picture.enumerate_pixels().filter(|(_, _, pixel)| pixel.0 == [255, 0, 0, 255]);
        [places().map(|p| p.0).min(), places().map(|p| p.1).min(), places().map(|p| p.0 + 1).max(), places().map(|p| p.1 + 1).max()].map(Option::unwrap)
    };
    shown.shot();
    assert_eq!(red(&shown.send_at(1., "go", &[]).shot()), [0, 0, 100, 60]);
    assert_eq!(red(&shown.at(1.5).shot()), [10, 10, 90, 50]);
    assert_eq!(red(&shown.at(2.).shot()), [20, 20, 80, 40]);
    assert_eq!(shown.wake(), None);
}

#[test]
fn a_turned_picture_does_not_jump_when_its_padding_starts_to_change() {
    let pictures = Pictures::new().bitmap("face", [10, 6], 1., |_, _| [255, 0, 0, 255]);
    pictures.show();
    let mut shown = Shown::open(r##"
        state on = false
        on go() { on = true }
        ZStack(alignment: .topLeading) { Image("face").contentMode("stretch").frame(width: 100, height: 60).padding(leading: on ? 40 : 0).rotation(180).animation(duration: 1, curve: "linear") }.fillWidth().fillHeight().background("#ffffff")
    "##, 200., 200., 1.);
    let red = |shot: &Shot| {
        let columns: Vec<_> = (0..200).filter(|&x| shot.picture.get_pixel(x, 30).0 == [255, 0, 0, 255]).collect();
        [columns[0], columns[columns.len() - 1] + 1]
    };
    assert_eq!(red(&shown.shot()), [0, 100]);
    assert_eq!(red(&shown.send_at(1., "go", &[]).shot()), [0, 100]);
    for (now, left) in [(1.5, 20), (2., 40)] {
        assert_eq!(red(&shown.at(now).shot()), [left, 100], "{now}");
    }
}
