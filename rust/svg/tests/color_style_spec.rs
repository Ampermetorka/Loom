use loom_svg::{
    Limits, compile,
    vector::{Node, Paint::Color},
};

fn rect(css: &str, attrs: &str) -> Node {
    let svg = format!(
        "<svg viewBox='0 0 10 10'><style>{css}</style><rect width='4' height='4' {attrs}/></svg>"
    );
    compile(&svg, &Limits::APP)
        .unwrap()
        .vector
        .nodes
        .into_iter()
        .find(|n| !n.group)
        .unwrap()
}

#[test]
fn kelvin_sign_does_not_match_ascii_color_name() {
    assert_eq!(rect("rect{fill:pin\u{212a}}", "").fill, Color(0x0000_00ff));
}

#[test]
fn rgb_rejects_hexadecimal_numeric_components() {
    assert_eq!(
        rect("rect{fill:rgb(0xff 0 0)}", "").fill,
        Color(0x0000_00ff)
    );
}

#[test]
fn length_rejects_whitespace_before_unit() {
    assert_eq!(
        rect("rect{stroke:red;stroke-width:3 px}", "").stroke_width,
        1.0
    );
}

#[test]
fn stroke_linecap_initial_resets_inherited_round() {
    assert_eq!(
        rect(
            "svg{stroke:red;stroke-linecap:round}rect{stroke-linecap:initial}",
            ""
        )
        .cap,
        0
    );
}

#[test]
fn stroke_linejoin_initial_resets_inherited_round() {
    assert_eq!(
        rect(
            "svg{stroke:red;stroke-linejoin:round}rect{stroke-linejoin:initial}",
            ""
        )
        .join,
        0
    );
}

#[test]
fn gradient_stop_opacity_inherits_only_when_explicitly_requested() {
    let cases = [
        ("", "", "stop-opacity='.25'", "stop-opacity='inherit'", "red", 0xff00_0040),
        ("", "", "stop-opacity='.25'", "stop-opacity='.25'", "red", 0xff00_0040),
        ("", "stop-opacity='.25'", "stop-opacity='inherit'", "stop-opacity='inherit'", "red", 0xff00_0040),
        (".g{stop-opacity:.25}.s{stop-opacity:inherit}", "", "class='g'", "class='s'", "red", 0xff00_0040),
        (".g{stop-opacity:.25}", "", "class='g'", "style='stop-opacity:inherit'", "red", 0xff00_0040),
        ("", "", "stop-opacity='.25'", "stop-opacity='inherit'", "rgba(255,0,0,.5)", 0xff00_0020),
        ("", "", "stop-opacity='.25'", "stop-opacity='.25'", "rgba(255,0,0,.5)", 0xff00_0020),
        ("", "", "stop-opacity='.25'", "", "red", 0xff00_00ff),
        ("", "", "stop-opacity='.25'", "stop-opacity='1'", "red", 0xff00_00ff),
        ("", "stop-opacity='.25'", "", "stop-opacity='inherit'", "red", 0xff00_00ff),
    ];
    let mut wrong = Vec::new();
    for kind in ["linearGradient", "radialGradient"] {
        for (css, defs, gradient, stop, color, expected) in cases {
            let svg = format!(
                "<svg viewBox='0 0 10 10'><style>{css}</style><defs {defs}><{kind} id='g' {gradient}><stop stop-color='{color}' {stop}/><stop offset='1' stop-color='blue'/></{kind}></defs><rect width='10' height='10' fill='url(#g)'/></svg>"
            );
            let out = compile(&svg, &Limits::APP).unwrap();
            assert!(out.warnings.is_empty(), "{svg}: {:?}", out.warnings);
            let colors = &out.vector.gradients[0].colors;
            if colors != &[expected, 0x0000_ffff] {
                wrong.push(format!("{kind} {css} {defs} {gradient} {stop} {color}: {colors:08x?}, expected {expected:08x}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
