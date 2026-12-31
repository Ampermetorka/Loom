use super::*;

const SQUARE: &str = "Rect().fill(\"#ff0000\").frame(width: 40, height: 40)";
const SWAP: &str = r##"
    if on { ZStack(alignment: .topLeading) { Rect().fill("#0000ff").frame(width: 80, height: 60).cornerRadius(20).matchedGeometry("m").animation("linear", duration: 1).id("new") }.margin(leading: 100, top: 40) }
    else { Rect().fill("#0000ff").frame(width: 40, height: 20).cornerRadius(4).margin(leading: 10, top: 20).matchedGeometry("m").animation("linear", duration: 1).id("old") }"##;

fn open(body: &str) -> Shown {
    Shown::open(&format!("state on = false\non change(shown) {{ on = shown }}\nZStack(alignment: .topLeading) {{ {body} }}.fillWidth().fillHeight().background(\"#ffffff\")"), 200., 160., 1.)
}

fn still(body: &str) -> Shot {
    open(body).shot()
}

fn changed(stage: &mut Shown, on: bool, now: f64) {
    stage.at(now).send("change", &[StateInput::Bool(on)]);
}

fn swapped(body: &str) -> Shown {
    let mut stage = open(body);
    stage.shot();
    changed(&mut stage, true, 1.);
    stage
}

#[test]
fn a_view_moves_grows_and_rounds_out_of_the_one_that_went() {
    let mut stage = open(SWAP);
    let old = stage.shot();
    assert!(!stage.moves(0.));
    changed(&mut stage, true, 1.);
    assert!(stage.moves(1.));
    assert_eq!(stage.shot(), old);
    assert!(stage.moves(1.5));
    let middle = stage.shot();
    let between = "Rect().fill(\"#0000ff\").frame(width: 60, height: 40).cornerRadius(12).margin(leading: 55, top: 30)";
    assert!(middle.differs(&still(between)) <= 2, "{}", middle.differs(&still(between)));
    assert!(!stage.moves(2.));
    let end = stage.shot();
    assert_eq!(end, still("Rect().fill(\"#0000ff\").frame(width: 80, height: 60).cornerRadius(20).margin(leading: 100, top: 40)"));
    assert!(!stage.moves(3.));
    assert_eq!(stage.shot(), end);
}

#[test]
fn the_old_view_is_not_drawn_twice_inside_a_block_that_fades_out() {
    let mut stage = swapped(&format!(
        "if on {{ {SQUARE}.margin(leading: 100).matchedGeometry(\"m\").animation(\"linear\", duration: 1) }}
        else {{ ZStack(alignment: .topLeading) {{ {SQUARE}.matchedGeometry(\"m\") }}.frame(width: 60, height: 60).transition(\"|fade/1/linear\") }}"
    ));
    assert_eq!(stage.shots(&[1., 1.5]), still(&format!("{SQUARE}.margin(leading: 50)")));
}

#[test]
fn a_view_that_moves_plays_no_transition_and_the_old_one_leaves_no_copy() {
    for side in ["fade/1/linear", "slideLeft/1/linear", "slideBottomFade@100/1/spring", "none/1/linear+x10"] {
        let plays = format!(".transition(\"{side}|{side}\")");
        let mut stage = swapped(&format!(
            "if on {{ {SQUARE}.margin(leading: 100).matchedGeometry(\"m\").animation(\"linear\", duration: 1){plays} }}
            else {{ {SQUARE}.matchedGeometry(\"m\"){plays} }}"
        ));
        assert_eq!(stage.shots(&[1., 1.5]), still(&format!("{SQUARE}.margin(leading: 50)")), "{side}");
        assert_eq!(stage.shots(&[2.]), still(&format!("{SQUARE}.margin(leading: 100)")), "{side}");
    }
}

#[test]
fn transitions_play_when_there_is_nothing_to_move_out_of_or_no_animation() {
    let fades = ".matchedGeometry(\"m\").transition(\"fade/1/linear|fade/1/linear\")";
    let faded = still(&format!("{SQUARE}.opacity(0.5)"));
    let mut alone = swapped(&format!("if on {{ {SQUARE}{fades}.animation(\"linear\", duration: 1) }}"));
    let near = |shown: Shot, expected: &Shot| assert!(shown.differs(expected) <= 1, "{}", shown.differs(expected));
    near(alone.shots(&[1., 1.5]), &faded);
    alone.shots(&[2.]);
    changed(&mut alone, false, 3.);
    near(alone.shots(&[3., 3.5]), &faded);
    let mut crossing = swapped(&format!("if on {{ {SQUARE}.margin(leading: 100){fades} }} else {{ {SQUARE}{fades} }}"));
    near(crossing.shots(&[1., 1.5]), &still(&format!("{SQUARE}.opacity(0.5)\n{SQUARE}.margin(leading: 100).opacity(0.5)")));
}

#[test]
fn a_move_out_of_a_block_scaled_to_nothing_or_turned_ends_in_its_place() {
    for (old, new) in [(".scale(0)", ""), ("", ".scale(0)"), (".rotation(37)", ".rotation(200)"), (".scale(0)", ".scale(0)"), (".opacity(0)", ".rotation(90)")] {
        let block = |fill: &str, matched: &str| format!("ZStack(alignment: .topLeading) {{ Rect(){fill}.frame(width: 60, height: 60){matched} }}.frame(width: 60, height: 60){new}.margin(leading: 100, top: 40)");
        let blue = ".fill(\"#0000ff\")";
        let mut stage = swapped(&format!(
            "if on {{ {} }} else {{ ZStack(alignment: .topLeading) {{ Rect().frame(width: 40, height: 20).matchedGeometry(\"m\") }}.frame(width: 60, height: 60){old} }}",
            block(blue, ".matchedGeometry(\"m\").animation(\"linear\", duration: 1)")
        ));
        for time in [1., 1.3, 1.7, 2.] {
            stage.shots(&[time]);
        }
        assert!(!stage.moves(2.5), "{old} {new}");
        assert_eq!(stage.shot(), still(&block(blue, "")), "{old} {new}");
    }
}
