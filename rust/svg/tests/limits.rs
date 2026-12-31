use loom_svg::{Limits, compile, compile_counting};

fn small() -> Limits {
    Limits {
        max_nodes: 4,
        max_points: 16,
        max_stops: 2,
        max_depth: 4,
        max_gradients: 1,
        max_clips: 1,
        max_dash: 2,
        max_source_bytes: 4096,
        max_use_depth: 1,
    }
}

fn outcome(body: &str) -> String {
    let source = format!(r#"<svg viewBox="0 0 9 9">{body}</svg>"#);
    match compile(&source, &small()) {
        Ok(done) => done.warnings.join("\n"),
        Err(error) => error.message,
    }
}

const SQUARE: &str = r#"<rect width="1" height="1"/>"#;

#[test]
fn drawn_elements() {
    assert_eq!(outcome(&SQUARE.repeat(4)), "");
    assert_eq!(outcome(&SQUARE.repeat(5)), "more than 4 drawn elements");
}

#[test]
fn elements_of_the_document() {
    assert_eq!(outcome(&"<title/>".repeat(79)), "");
    assert_eq!(outcome(&"<title/>".repeat(80)), "more than 80 elements");
}

#[test]
fn depth_of_the_document() {
    let nested = |n: usize| outcome(&format!("{}{}", "<g>".repeat(n), "</g>".repeat(n)));
    assert_eq!(nested(18), "");
    assert_eq!(nested(19), "elements nested deeper than 20");
}

#[test]
fn depth_of_the_drawing() {
    let body = format!(
        "{}{SQUARE}{}",
        r#"<g opacity=".5">"#.repeat(5),
        "</g>".repeat(5)
    );
    let mut limits = small();
    limits.max_nodes = 20;
    let source = format!(r#"<svg viewBox="0 0 9 9">{body}</svg>"#);
    assert_eq!(
        compile(&source, &limits).err().unwrap().message,
        "drawing nested too deeply"
    );
}

#[test]
fn source_bytes() {
    assert_eq!(
        outcome(&" ".repeat(4096)),
        "document is larger than 4096 bytes"
    );
}

#[test]
fn entity_bytes() {
    let value = "x".repeat(2000);
    let source =
        format!(r#"<!DOCTYPE svg [<!ENTITY a "{value}">]><svg viewBox="0 0 9 9">&a;&a;&a;</svg>"#);
    assert_eq!(
        compile(&source, &small()).err().unwrap().message,
        "entities expand to more than 4096 bytes or nest deeper than 16"
    );
}

#[test]
fn points() {
    let line = format!(r#"<path d="M0 0{}"/>"#, "l1 1".repeat(20));
    assert_eq!(outcome(&line), "path data has an error; drawn up to it");
}

#[test]
fn stops() {
    let stops = r#"<stop offset="0"/>"#.repeat(3);
    let body = format!(
        r#"<linearGradient id="a">{stops}</linearGradient><rect width="1" height="1" fill="url(#a)"/>"#
    );
    let mut limits = small();
    limits.max_nodes = 10;
    let source = format!(r#"<svg viewBox="0 0 9 9">{body}</svg>"#);
    assert_eq!(
        compile(&source, &limits).err().unwrap().message,
        "a gradient has more than 2 stops"
    );
}

#[test]
fn gradients() {
    let gradient = |id| {
        format!(
            r#"<linearGradient id="{id}"><stop offset="0"/><stop offset="1" stop-color="red"/></linearGradient><rect width="1" height="1" fill="url(#{id})"/>"#
        )
    };
    let source = format!(
        r#"<svg viewBox="0 0 9 9">{}{}</svg>"#,
        gradient("a"),
        gradient("b")
    );
    let mut limits = small();
    limits.max_nodes = 20;
    assert_eq!(
        compile(&source, &limits).err().unwrap().message,
        "more than 1 gradients"
    );
}

#[test]
fn clips() {
    let clipped = |id| {
        format!(
            r#"<clipPath id="{id}">{SQUARE}</clipPath><rect width="1" height="1" clip-path="url(#{id})"/>"#
        )
    };
    let source = format!(
        r#"<svg viewBox="0 0 9 9">{}{}</svg>"#,
        clipped("a"),
        clipped("b")
    );
    let mut limits = small();
    limits.max_nodes = 20;
    assert_eq!(
        compile(&source, &limits).err().unwrap().message,
        "more than 1 clip paths"
    );
}

fn chain(count: usize, on_shape: bool) -> String {
    let clip = |i: usize| {
        let next = if i + 1 < count {
            format!(r##"clip-path="url(#c{})""##, i + 1)
        } else {
            String::new()
        };
        let (outer, inner) = if on_shape { ("", &*next) } else { (&*next, "") };
        format!(r#"<clipPath id="c{i}" {outer}><rect width="9" height="9" {inner}/></clipPath>"#)
    };
    let clips: String = (0..count).map(clip).collect();
    format!(
        r##"<svg viewBox="0 0 9 9">{clips}<rect width="9" height="9" clip-path="url(#c0)"/></svg>"##
    )
}

#[test]
fn chains_of_clips() {
    for (limits, most) in [
        (Limits::APP, 8),
        (Limits::UNTRUSTED, 4),
        (Limits::SKIN_ICON, 2),
    ] {
        for on_shape in [false, true] {
            let picture = compile(&chain(most, on_shape), &limits).unwrap().vector;
            let clips: Vec<_> = picture.nodes.iter().map(|node| node.clip).collect();
            assert_eq!(clips, (0..most as i32).collect::<Vec<_>>());
            assert_eq!(
                compile(&chain(most + 1, on_shape), &limits)
                    .err()
                    .unwrap()
                    .message,
                format!("clip paths nested deeper than {most}")
            );
        }
    }
    assert!(compile(&chain(50_000, false), &Limits::APP).is_err());
}

#[test]
fn clips_that_double_at_each_level() {
    for (limits, levels) in [
        (Limits::APP, 24),
        (Limits::UNTRUSTED, 12),
        (Limits::SKIN_ICON, 8),
    ] {
        let clip = |i: usize| {
            let next = if i == 0 {
                String::new()
            } else {
                format!(r##"clip-path="url(#c{})""##, i - 1)
            };
            format!(
                r##"<clipPath id="c{i}" {next}><rect width="9" height="9" {next}/></clipPath><rect width="9" height="9" clip-path="url(#c{i})"/>"##
            )
        };
        let body: String = (0..levels).map(clip).collect();
        let source = format!(r#"<svg viewBox="0 0 9 9">{body}</svg>"#);
        assert_eq!(
            compile(&source, &limits).err().unwrap().message,
            format!("more than {} clip paths", limits.max_clips)
        );
    }
}

#[test]
fn dashes() {
    let line = r#"<path d="M0 0H9" stroke="red" stroke-dasharray="1 2 3"/>"#;
    assert_eq!(outcome(line), "stroke-dasharray longer than 2 is cut");
}

#[test]
fn nested_use() {
    let body = r##"<defs><g id="a"><use href="#b"/></g><rect id="b" width="1" height="1"/></defs><use href="#a"/>"##;
    let source = format!(r#"<svg viewBox="0 0 9 9">{body}</svg>"#);
    let mut limits = small();
    limits.max_nodes = 20;
    assert_eq!(
        compile(&source, &limits).err().unwrap().message,
        "<use> nested deeper than 1"
    );
}

#[test]
fn style_sheet_steps() {
    let rules = "g g g g g rect{fill:red}".repeat(2000);
    let body = format!(
        "<style>{rules}</style>{}{}{}",
        "<g>".repeat(9),
        r#"<rect width="1" height="1"/>"#.repeat(300),
        "</g>".repeat(9)
    );
    let source = format!(r#"<svg viewBox="0 0 9 9">{body}</svg>"#);
    let error = compile(&source, &Limits::APP).err().unwrap().message;
    assert!(error.starts_with("style sheets need more than "), "{error}");
}

#[test]
fn long_selectors_count_as_matching_steps() {
    let shapes = r#"<rect width="1" height="1"/>"#.repeat(1000);
    let classes: String = (0..12_000).map(|i| format!("c{i} ")).collect();
    for (selector, attributes) in [
        (".a".repeat(50_000), format!(r#"class="{classes}a""#)),
        ("#a".repeat(50_000), r#"id="a""#.to_string()),
        ("[id]".repeat(30_000), r#"id="a""#.to_string()),
    ] {
        let source = format!(
            r#"<svg viewBox="0 0 9 9"><style>{selector} rect{{fill:red}}</style><g {attributes}>{shapes}</g></svg>"#
        );
        let error = compile(&source, &Limits::UNTRUSTED).err().unwrap().message;
        assert_eq!(error, "style sheets need more than 128000 matching steps");
    }
}

#[test]
fn unsupported_selectors_give_few_warnings() {
    let selectors: String = (0..200).map(|i| format!("rect:x{i},")).collect();
    let source =
        format!(r#"<svg viewBox="0 0 9 9"><style>{selectors}{{fill:red}}</style>{SQUARE}</svg>"#);
    let warnings = compile(&source, &Limits::UNTRUSTED).unwrap().warnings;
    let first: Vec<_> = (0..32).map(|i| format!("the style selector rect:x{i} is not supported and is ignored")).collect();
    assert_eq!(warnings, first);
}

#[test]
fn a_drawing_without_a_view_box_is_measured() {
    assert_eq!(
        compile(r#"<svg><path d="M20 0H1000"/></svg>"#, &Limits::APP)
            .unwrap()
            .warnings,
        ["without a viewBox the size is 300 x 150, and the drawing reaches outside"]
    );
}

#[test]
fn a_drawing_of_almost_the_largest_source_stays_under_the_limit_of_a_page() {
    let size = Limits::APP.max_source_bytes - 100_000;
    let text = "a".repeat(size);
    let group = format!("<g fill='red' data-x='{}'/>", &text[..9000]);
    for source in [
        format!("<svg data-x='{text}'/>"),
        format!("<svg><g data-x='{text}'/></svg>"),
        format!("<svg>{}</svg>", group.repeat(size / 9100)),
    ] {
        let mut steps = source.len() >> 2;
        compile_counting(&source, &Limits::APP, &mut steps).unwrap();
        assert!(steps < 10_000_000, "{steps}");
    }
}

#[test]
fn an_empty_last_figure_with_many_attributes_is_accepted() {
    let attributes: Vec<_> = (0..200).map(|n| format!("a{n}=''")).collect();
    compile(&format!("<svg viewBox='0 0 9 9'><g {}/></svg>", attributes.join(" ")), &Limits::APP).unwrap();
}

#[test]
fn declarations_of_a_style_do_not_use_the_limit_of_the_matching() {
    let sheet = "rect{fill:red}".repeat(65);
    let source = format!("<svg viewBox='0 0 9 9'><style>{sheet}</style>{}</svg>", "<rect/>".repeat(1200));
    compile(&source, &Limits::UNTRUSTED).unwrap();
}
