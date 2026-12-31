use super::*;

const SIDE: &str = "fade/1/linear+blur8|fade/1/linear+blur8";

fn open(body: &str, on: bool) -> Shown {
    let source = format!("state on = {on}\non turn() {{ on = !on }}\nZStack(alignment: .topLeading) {{\n{body}\n}}.fillWidth().fillHeight().background(\"#ffffff\")");
    Shown::open(&source, 100., 100., 1.)
}

fn red(modifiers: &str) -> String {
    format!(r##"if on {{ Rect().fill("#ff0000").frame(width: 40, height: 40).padding(leading: 30, top: 30){modifiers} }}"##)
}

fn halfway(body: &str, on: bool) -> Shot {
    let mut shown = open(body, on);
    shown.at(0.).shot();
    shown.send_at(1., "turn", &[]).shot();
    shown.at(1.5).shot()
}

#[test]
fn a_blurred_side_shows_the_picture_of_a_still_blur() {
    let soft = open(&red(".blur(4).opacity(0.5)"), true).shot();
    assert!(soft != open(&red(".opacity(0.5)"), true).shot());
    for on in [false, true] {
        assert!(halfway(&red(&format!(".transition(\"{SIDE}\")")), on) == soft, "{on}");
    }
}

#[test]
fn a_lifted_view_shows_the_picture_of_a_still_view_over_its_block() {
    let rect = |color: &str, side: u32, modifiers: &str| format!(r#"Rect().fill("{color}").frame(width: {side}, height: {side}){modifiers}"#);
    let place = ".padding(leading: 30, top: 30)";
    let moving = format!(
        "if on {{ ZStack(alignment: .topLeading) {{ {}\n{} }}.transition(\"|fade/1/linear\") }}\n{}",
        rect("#ff0000", 40, &format!("{place}.transition(\"|fade/1/linear+blur8+lift\")")),
        rect("#00ff00", 60, ""),
        rect("#0000ff", 50, "")
    );
    let still = format!(
        "ZStack(alignment: .topLeading) {{ {} }}.opacity(0.5)\n{}\n{}",
        rect("#00ff00", 60, ""),
        rect("#0000ff", 50, ""),
        rect("#ff0000", 40, &format!("{place}.blur(4).opacity(0.5)"))
    );
    assert!(halfway(&moving, true) == open(&still, true).shot());
}
