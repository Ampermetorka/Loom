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
fn fill_initial_resets_inherited_color() {
    assert_eq!(
        rect("svg{fill:red}rect{fill:initial}", "").fill,
        Color(0x0000_00ff)
    );
}

#[test]
fn stroke_initial_resets_inherited_color() {
    let svg = "<svg viewBox='0 0 10 10'><style>svg{stroke:red}rect{stroke:initial}</style><rect width='4' height='4'/></svg>";
    let compiled = compile(svg, &Limits::APP).unwrap();
    let node = compiled.vector.nodes.into_iter().find(|n| !n.group).unwrap();
    assert_eq!(node.stroke, loom_svg::vector::Paint::None);
    assert!(
        compiled.warnings.is_empty(),
        "unexpected warnings: {:?}",
        compiled.warnings
    );
}

#[test]
fn zero_width_space_is_part_of_property_name() {
    assert_eq!(
        rect("rect{fill\u{200b}:red}", "").fill,
        Color(0x0000_00ff)
    );
}

#[test]
fn attribute_selector_rejects_unescaped_colon() {
    assert_eq!(
        rect("[xml:lang]{fill:red}", "xml:lang='en'").fill,
        Color(0x0000_00ff)
    );
}

#[test]
fn only_screen_matches_screen() {
    assert_eq!(
        rect("@media only screen{rect{fill:red}}", "").fill,
        Color(0xff00_00ff)
    );
}

#[test]
fn initial_resets_inherited_stroke_geometry() {
    let read = |css: &str, parent: &str, attrs: &str| {
        let svg = format!(
            "<svg viewBox='0 0 10 10'><style>{css}</style><g fill='none' stroke='blue' {parent}><path d='M1 1L4 8L9 2' {attrs}/></g></svg>"
        );
        let out = compile(&svg, &Limits::APP).unwrap();
        assert!(out.warnings.is_empty(), "{svg}: {:?}", out.warnings);
        out.vector
    };
    let parent = "stroke-width='6' stroke-miterlimit='9' stroke-dasharray='3 2' stroke-dashoffset='1.5'";
    let explicit = "stroke-width='1' stroke-miterlimit='4' stroke-dasharray='none' stroke-dashoffset='0'";
    let initial = "stroke-width='initial' stroke-miterlimit='initial' stroke-dasharray='initial' stroke-dashoffset='initial'";
    let defaults = read("", parent, explicit);
    let node = defaults.nodes.iter().find(|n| !n.group).unwrap();
    assert_eq!((node.stroke_width, node.miter, node.dash_count, node.dash_offset), (1.0, 4.0, 0, 0.0));
    let mut wrong = Vec::new();
    for (css, ancestor, actual, equivalent) in [
        ("", parent, "stroke-width='initial'", "stroke-width='1'"),
        ("", parent, "stroke-miterlimit='initial'", "stroke-miterlimit='4'"),
        ("", parent, "stroke-dasharray='initial'", "stroke-dasharray='none'"),
        ("", parent, "stroke-dashoffset='initial'", "stroke-dashoffset='0'"),
        ("", parent, initial, explicit),
        (".reset{stroke-width:initial;stroke-miterlimit:initial;stroke-dasharray:initial;stroke-dashoffset:initial}", parent, "class='reset'", explicit),
        ("", parent, "style='stroke-width:INITIAL;stroke-miterlimit:initial;stroke-dasharray:initial;stroke-dashoffset:initial'", explicit),
        ("", parent, "pathLength='10' stroke-dashoffset='initial'", "pathLength='10' stroke-dashoffset='0'"),
        ("", "stroke-width='0'", "stroke-width='initial'", "stroke-width='1'"),
        ("", parent, "stroke-width='inherit' stroke-miterlimit='inherit' stroke-dasharray='inherit' stroke-dashoffset='inherit'", ""),
        ("", "", initial, ""),
    ] {
        if read(css, ancestor, actual).encoded() != read(css, ancestor, equivalent).encoded() {
            wrong.push(format!("{css} {ancestor} {actual}: differs from {equivalent}"));
        }
    }
    let inherited = read("", parent, "");
    let node = inherited.nodes.iter().find(|n| !n.group).unwrap();
    assert_eq!((node.stroke_width, node.miter, node.dash_count, node.dash_offset), (6.0, 9.0, 2, 1.5));
    assert_eq!(inherited.dashes, [3.0, 2.0]);
    let numeric = read("", parent, "stroke-width='2' stroke-miterlimit='2' stroke-dasharray='1 2' stroke-dashoffset='-.5'");
    let node = numeric.nodes.iter().find(|n| !n.group).unwrap();
    assert_eq!((node.stroke_width, node.miter, node.dash_count, node.dash_offset), (2.0, 2.0, 2, -0.5));
    assert_eq!(numeric.dashes, [1.0, 2.0]);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
