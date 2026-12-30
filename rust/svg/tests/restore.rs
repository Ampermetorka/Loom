use loom_svg::{Limits, compile};

fn masked_group(size: &str) -> String {
    format!(
        r##"<svg viewBox="0 0 100 100"><defs><mask id="m" maskUnits="userSpaceOnUse" x="0" y="0" width="{size}" height="{size}"><rect width="100" height="100" fill="white"/></mask></defs><g mask="url(#m)"><rect width="90" height="90"/><g font-size="20"><rect width="10" height="10"/></g></g></svg>"##
    )
}

#[test]
fn the_font_size_of_a_group_does_not_reach_what_closes_its_parent() {
    let em = compile(&masked_group("5em"), &Limits::APP).unwrap().vector;
    let plain = compile(&masked_group("80"), &Limits::APP).unwrap().vector;
    assert_eq!(em, plain);
}

#[test]
fn a_masked_group_inside_a_masked_group_gives_the_outer_mask_back() {
    let source = r##"<svg viewBox="0 0 100 100"><defs><mask id="m"><rect width="100" height="100" fill="white"/></mask></defs><g id="o" mask="url(#m)"><g mask="url(#m)"><rect width="10" height="10"/></g><use href="#o"/></g></svg>"##;
    let done = compile(source, &Limits::APP).unwrap();
    assert_eq!(done.vector.nodes.len(), 5);
    assert_eq!(done.vector.clips.len(), 3);
}

#[test]
fn a_referenced_viewport_applies_its_transform_after_fitting() {
    let read = |kind: &str, transform: &str, usage: &str| {
        let source = format!(
            "<svg viewBox='0 0 100 100'><defs><{kind} id='tile' viewBox='0 0 10 10' {transform}><rect width='1' height='1'/></{kind}></defs><use href='#tile' {usage}/></svg>"
        );
        let out = compile(&source, &Limits::APP).unwrap();
        assert!(out.warnings.is_empty(), "{source}: {:?}", out.warnings);
        out.vector
    };
    let usage = "x='5' y='6' width='20' height='20'";
    let mut wrong = Vec::new();
    for kind in ["svg", "symbol"] {
        let expected = read(kind, "", "x='8' y='10' width='20' height='20'");
        assert_eq!(expected.transforms, [2.0, 0.0, 0.0, 2.0, 8.0, 10.0]);
        for transform in ["transform='translate(3 4)'", "style='transform:translate(3px,4px)'"] {
            let actual = read(kind, transform, usage);
            if actual != expected {
                wrong.push(format!("{kind} {transform}: {:?}", actual.transforms));
            }
        }
        let untransformed = read(kind, "", usage);
        assert_eq!(untransformed.transforms, [2.0, 0.0, 0.0, 2.0, 5.0, 6.0]);
        assert_eq!(read(kind, "", "x='5' y='6' width='20' height='20' transform='translate(3 4)'"), expected);
        let font = read(kind, "font-size='10'", "x='15' y='26' width='20' height='20'");
        for transform in ["font-size='10' transform='translate(1em 2em)'", "style='font-size:10px;transform:translate(1em,2em)'"] {
            let actual = read(kind, transform, usage);
            if actual != font {
                wrong.push(format!("{kind} {transform}: {:?}", actual.transforms));
            }
        }
    }
    let nested = read("svg", "x='2' y='3' transform='translate(3 4)'", usage);
    let expected = read("svg", "x='2' y='3'", "x='8' y='10' width='20' height='20'");
    if nested != expected {
        wrong.push(format!("nested referenced SVG: {:?}", nested.transforms));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_referenced_viewport_resolves_percentage_transform_origin_in_its_view_box() {
    let read = |kind: &str, origin: &str| {
        let source = format!(
            "<svg viewBox='0 0 100 100'><defs><{kind} id='tile' viewBox='0 0 10 10' transform='rotate(90)' transform-origin='{origin}'><rect width='1' height='1'/></{kind}></defs><use href='#tile' x='5' y='6' width='20' height='20'/></svg>"
        );
        let out = compile(&source, &Limits::APP).unwrap();
        assert!(out.warnings.is_empty(), "{source}: {:?}", out.warnings);
        out.vector
    };

    for kind in ["svg", "symbol"] {
        let percentage = read(kind, "100% 0%");
        let local = read(kind, "10 0");
        assert_eq!(percentage.transforms, local.transforms, "{kind}");
    }
}

#[test]
fn a_referenced_viewport_transform_does_not_move_its_use_clip_or_lose_style() {
    let read = |attrs: &str| {
        let source = format!(
            "<svg viewBox='0 0 100 100'><defs><clipPath id='clip'><rect width='12' height='12'/></clipPath><svg id='tile' viewBox='0 0 10 10' {attrs}><rect width='1' height='1'/></svg></defs><use href='#tile' x='5' y='6' width='20' height='20' clip-path='url(#clip)'/></svg>"
        );
        let out = compile(&source, &Limits::APP).unwrap();
        assert!(out.warnings.is_empty(), "{source}: {:?}", out.warnings);
        out.vector
    };
    for attrs in [
        "transform='translate(3 4)' style='fill:red;opacity:.5'",
        "style='fill:red;opacity:.5;transform:translate(3px,4px)'",
    ] {
        let vector = read(attrs);
        assert_eq!(vector.nodes.len(), 3);
        assert_eq!(vector.nodes[0].clip, 0);
        assert_eq!(vector.nodes[1].opacity, 0.5);
        assert_eq!(vector.nodes[2].fill, loom_svg::vector::Paint::Color(0xff00_00ff));
        assert_eq!(vector.transforms, [1.0, 0.0, 0.0, 1.0, 5.0, 6.0, 2.0, 0.0, 0.0, 2.0, 3.0, 4.0], "{attrs}");
    }
}

#[test]
fn a_radial_gradient_collapsed_to_a_point_uses_its_final_stop() {
    for (transform, collapsed) in [("translate(3 4) scale(0)", true), ("scale(0.5)", false)] {
        let source = format!(
            r#"<svg viewBox='0 0 8 8'><defs><radialGradient id='g' gradientTransform='{transform}'><stop stop-color='red'/><stop offset='1' stop-color='blue'/></radialGradient></defs><rect width='8' height='8' fill='url(#g)'/></svg>"#
        );
        let vector = loom_svg::compile(&source, &loom_svg::Limits::APP).unwrap().vector;
        if collapsed {
            assert_eq!(vector.nodes[0].fill, loom_svg::vector::Paint::Color(0x0000_ffff));
            assert!(vector.gradients.is_empty());
        } else {
            assert_eq!(vector.nodes[0].fill, loom_svg::vector::Paint::Gradient(0));
            assert!(vector.gradients[0].radial);
        }
    }
}

#[test]
fn a_zero_scale_linear_gradient_uses_its_final_stop() {
    let source = r#"<svg viewBox='0 0 8 8'><defs><linearGradient id='g' gradientTransform='scale(0)'><stop stop-color='red'/><stop offset='1' stop-color='blue'/></linearGradient></defs><rect width='8' height='8' fill='url(#g)'/><rect width='8' height='8' fill='blue'/></svg>"#;
    let vector = loom_svg::compile(source, &loom_svg::Limits::APP)
        .unwrap()
        .vector;
    assert_eq!(
        vector.nodes[0].fill,
        loom_svg::vector::Paint::Color(0x0000_ffff)
    );
}
