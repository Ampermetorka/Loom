use super::*;

const SHADERS: &str = r#"
shader shown """
LOOM_FILL(shown) { return half4(half(u.args[1].x * 0.5 + 0.5), half(u.args[1].y * 0.5 + 0.5), half(u.args[1].z * 0.5 + u.args[1].w), 1.0h); }
"""
shader grain """
LOOM_FILL(grain) {
    float v = 0;
    for (int i = 0; i < 1000; i++) { v += sin(float(i) * 0.01 + position.x); }
    return half4(half3(half(fract(v))), 1.0h);
}
"""
shader grainPass """
LOOM_COLOR_EFFECT(grainPass) {
    float v = 0;
    for (int i = 0; i < 1000; i++) { v += sin(float(i) * 0.01 + position.x); }
    return half4(half3(half(fract(v) + u.args[1].w)), 1.0h);
}
"""
shader lit """
LOOM_COLOR_EFFECT(lit) { return half4(half(u.args[1].x * 0.5 + 0.5), half(u.args[1].y * 0.5 + 0.5), half(u.args[1].z * 0.5 + u.args[1].w), 1.0h); }
"""
"#;
const OWN: &str = "[0.3, 0.3, 0.3, 0.3]";
const CORNER: &str = "[0.98, -0.96, 1, 0]";
const FOLLOWS: &str = ".pointerTransform(reference: \"card\", shaderArgument: 1)";
const EDGE: (f64, f64) = (99., 2.);
const AWAY: (f64, f64) = (150., 50.);

fn open(body: &str) -> Shown {
    Shown::open(&format!("{SHADERS}{body}.fillWidth().fillHeight().id(\"card\")"), 100., 100., 1.)
}

fn shot(body: &str) -> Shot {
    open(body).shot()
}

fn aimed(shown: &mut Shown, (x, y): (f64, f64), frames: usize) -> Shot {
    shown.hover(x, y);
    for _ in 0..frames {
        let now = shown.surface.now + 0.1;
        shown.at(now).shot();
    }
    shown.shot()
}

#[test]
fn fills_effects_and_passes_show_the_argument_of_the_pointer() {
    let views: [fn(&str) -> String; 5] = [
        |light| format!("MetalView(\"shown\", 0, {light}).frame(width: 40, height: 40)"),
        |light| format!("MetalView(\"blob\", \"#FF0000\", {light}).frame(width: 40, height: 40)"),
        |light| format!("MetalView(\"shown\", 0, {light}, passes: [[\"blur\": 2]]).frame(width: 40, height: 40)"),
        |light| format!("Rect().fill(\"#00FF00\").frame(width: 40, height: 40).colorEffect(\"lit\", 0, {light})"),
        |light| format!("MetalView(\"shown\", passes: [[\"shader\": \"lit\", \"args\": [0, {light}], \"pointer\": 1]]).frame(width: 40, height: 40)"),
    ];
    for (index, view) in views.into_iter().enumerate() {
        let [rest, corner] = ["[0, 0, 0, 0]", CORNER].map(|light| shot(&format!("ZStack {{ {} }}", view(light))));
        assert_ne!(rest, corner, "{index}");
        let mut follows = open(&format!("ZStack {{ {}{FOLLOWS} }}", view(OWN)));
        assert_eq!(follows.shot(), rest, "{index}");
        assert_eq!(aimed(&mut follows, EDGE, 40), corner, "{index}");
        assert_eq!(aimed(&mut follows, AWAY, 40), rest, "{index}");
    }
}

#[test]
fn a_costly_shader_has_the_pixels_of_a_moving_one_while_the_light_moves() {
    for view in ["MetalView(\"grain\")", "MetalView(\"shown\", passes: [[\"shader\": \"grainPass\", \"args\": [0, 0], \"pointer\": 1]])"] {
        let page = |modifier: &str| open(&format!("ZStack {{ {view}.frame(width: 40, height: 40).pointerTransform(reference: \"card\"{modifier}) }}"));
        let mut lit = page(", shaderArgument: 1");
        let rest = lit.shot();
        assert_ne!(aimed(&mut lit, EDGE, 1), rest, "{view}");
        assert_eq!(aimed(&mut lit, EDGE, 40), rest, "{view}");
        assert_eq!(aimed(&mut page(""), EDGE, 1), rest, "{view}");
    }
}

#[test]
fn instances_take_the_light_as_their_color() {
    for (name, instance, atlas) in [("quad", "\"width\": 30, \"height\": 30", ""), ("atlas", "\"glyph\": \"$\"", ", textures: [[\"glyphs\": \"$\", \"size\": 30]]")] {
        let page = |color: &str, modifier: &str| open(&format!("ZStack {{ MetalView(\"{name}\", {color}, instances: [[\"x\": 20, \"y\": 20, {instance}]]{atlas}).frame(width: 40, height: 40){modifier} }}"));
        let [rest, corner] = ["[0, 0, 0, 1]", "[0.98, 0.96, 1, 1]"].map(|color| page(color, "").shot());
        assert_ne!(rest, corner, "{name}");
        let mut follows = page("[0.3, 0.3, 0.3, 1]", ".pointerTransform(reference: \"card\", roll: 1, shaderArgument: 0)");
        assert_eq!(follows.shot(), rest, "{name}");
        assert_eq!(aimed(&mut follows, (99., 98.), 40), corner, "{name}");
    }
}

#[test]
fn only_the_view_with_the_argument_is_lit() {
    let page = |light: &str, first: &str, second: &str| open(&format!(
        "HStack(spacing: 0) {{ MetalView(\"shown\", 0, {light}){first}.frame(width: 40, height: 40) MetalView(\"shown\", 0, {OWN}){second}.frame(width: 40, height: 40) }}"
    ));
    let plain = ".pointerTransform(reference: \"card\")";
    assert_eq!(aimed(&mut page(OWN, FOLLOWS, plain), EDGE, 40), page(CORNER, "", "").shot());
    let beyond = ".pointerTransform(reference: \"card\", shaderArgument: 8)";
    assert_eq!(aimed(&mut page(OWN, plain, beyond), EDGE, 40), page(OWN, "", "").shot());
}
