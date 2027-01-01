#![forbid(unsafe_code)]

use loom_svg::{Content, Limits, compile};

fn drawn(body: &str) -> Content {
    let source = format!("<svg viewBox='0 0 100 50'>{body}</svg>");
    compile(&source, &Limits::APP).unwrap().vector
}

#[test]
fn paint_only_values_do_not_erase_colors() {
    let rect = "<rect width='12' height='8' fill='currentColor'";
    let expected = drawn(&format!("{rect} color='red'/>"));
    let gradient = |style: &str| {
        drawn(&format!(
            "<linearGradient id='g'><stop stop-color='red' style='{style}'/><stop offset='1' stop-color='blue'/></linearGradient><rect width='12' height='8' fill='url(#g)'/>"
        ))
    };
    assert_ne!(expected, drawn(&format!("{rect}/>")));
    assert_ne!(gradient(""), gradient("stop-color:blue"));
    for value in ["none", "context-fill", "context-stroke", "url(#paint)"] {
        assert_eq!(
            drawn(&format!("{rect} style='color:red;color:{value}'/>")),
            expected
        );
        assert_eq!(
            drawn(&format!(
                "<style>rect{{color:{value}!important}}</style>{rect} color='red'/>"
            )),
            expected
        );
        assert_eq!(gradient(&format!("stop-color:{value}")), gradient(""));
    }
    assert_eq!(
        drawn(&format!("{rect} style='fill:none'/>")),
        drawn("<rect width='12' height='8' fill='none'/>")
    );
}

#[test]
fn css_transforms_match_their_2d_matrices() {
    for (css, equivalent) in [
        ("skew(45deg)", "skewX(45)"),
        ("skew(0deg,45deg)", "skewY(45)"),
        ("SkEw(45deg,-45deg)", "matrix(1,-1,1,1,0,0)"),
        ("scale(50%)", "scale(0.5)"),
        ("scale(50%,25%)", "scale(0.5,0.25)"),
        ("scaleX(-50%) scaleY(2)", "scale(-0.5,2)"),
        ("ROTATEZ(0.25turn)", "rotate(90)"),
        ("Translate3D(10px,20px,0)", "translate(10,20)"),
    ] {
        let expected = drawn(&format!(
            "<rect width='20' height='20' transform='{equivalent}'/>"
        ));
        assert_ne!(expected, drawn("<rect width='20' height='20'/>"));
        let svg = format!(
            "<svg viewBox='0 0 100 50'><rect width='20' height='20' style='transform:{css}'/></svg>"
        );
        let compiled = compile(&svg, &Limits::APP).unwrap();
        assert!(compiled.warnings.is_empty(), "{css}");
        assert_eq!(compiled.vector, expected, "{css}");
    }
}

#[test]
fn unsupported_3d_transforms_warn_instead_of_drawing_a_partial_transform() {
    for css in [
        "translate(3px) rotateX(45deg)",
        "translate3d(1px,2px,3px)",
        "PERSPECTIVE(80px)",
    ] {
        let svg = format!(
            "<svg viewBox='0 0 100 50'><rect width='20' height='20' style='transform:{css}'/></svg>"
        );
        let compiled = compile(&svg, &Limits::APP).unwrap();
        assert!(
            compiled.warnings.iter().any(|w| w.contains("3D transform")),
            "{css}"
        );
        assert_eq!(compiled.vector, drawn("<rect width='20' height='20'/>"));
    }
}

#[test]
fn sheets_position_and_size_shapes_like_inline_styles() {
    for (name, css, attributes) in [
        (
            "rect",
            "width:20px;height:10px;x:3px;y:4px;rx:2px",
            "width='20' height='10' x='3' y='4' rx='2'",
        ),
        ("circle", "r:5px;cx:10px;cy:10px", "r='5' cx='10' cy='10'"),
        (
            "ellipse",
            "rx:5px;ry:3px;cx:10px;cy:10px",
            "rx='5' ry='3' cx='10' cy='10'",
        ),
    ] {
        let expected = drawn(&format!("<{name} {attributes}/>"));
        assert!(!expected.nodes.is_empty());
        assert_eq!(drawn(&format!("<{name} style='{css}'/>")), expected);
        assert_eq!(
            drawn(&format!("<style>{name}{{{css}}}</style><{name}/>")),
            expected,
            "{name}"
        );
    }
    assert_eq!(
        drawn("<style>rect{width:9;height:-4px;x:0}</style><rect x='2' width='3' height='5'/>"),
        drawn("<rect width='3' height='5'/>"),
    );
    assert_eq!(
        drawn(
            "<style>rect{width:20%;height:8px!important;x:-3px}</style><rect width='4' style='height:9px;x:-2px'/>"
        ),
        drawn("<rect width='20' height='8' x='-2'/>"),
    );
    let gradient = "<radialGradient id='g' r='45%'><stop stop-color='red'/><stop offset='1' stop-color='blue'/></radialGradient><rect width='20' height='10' fill='url(#g)'/>";
    assert_eq!(
        drawn(&format!("<style>*{{r:5px}}</style>{gradient}")),
        drawn(gradient)
    );
}
