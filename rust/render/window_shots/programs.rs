use super::*;

const BLANK: &str = "Rect().frame(width: 96, height: 96).fill(\"#FFFFFF\")";
const SHEET: &str = ".frame(width: 96, height: 96).background(\"#FFFFFF\")";
const RED: [u8; 3] = [255, 0, 0];
const BLUE: [u8; 3] = [0, 0, 255];

fn at_scale(source: &str, scale: f32) -> Shot {
    Shown::open(source, 96., 96., scale).shot()
}

fn shot(source: &str) -> Shot {
    at_scale(source, 1.)
}

fn placed(children: &str) -> Shot {
    shot(&format!("ZStack(alignment: .topLeading) {{ {BLANK}\n{children} }}"))
}

#[test]
fn quads_draw_tinted_bars_around_their_centers() {
    let bars = shot(&format!("MetalView(\"quad\", \"#34C759\", instances: [[\"x\": 26, \"y\": 56, \"width\": 16, \"height\": 32], [\"x\": 48, \"y\": 40, \"width\": 16, \"height\": 64], [\"x\": 70, \"y\": 48, \"width\": 16, \"height\": 48]]){SHEET}"));
    let bar = |x: u32, y: u32, height: u32| format!("Rect().frame(width: 16, height: {height}).fill(\"#34C759\").offset(x: {x}, y: {y})\n");
    assert_ne!(bars, shot(BLANK));
    assert_eq!(bars, placed(&(bar(18, 40, 32) + &bar(40, 8, 64) + &bar(62, 24, 48))));
}

#[test]
fn empty_passes_and_textures_leave_a_quad_alone() {
    let quad = |options: &str| shot(&format!("MetalView(\"quad\", \"red\", instances: [[\"x\": 48, \"y\": 40, \"width\": 16, \"height\": 64]]{options}){SHEET}"));
    let (plain, empty) = (quad(""), shot(BLANK));
    assert_ne!(plain, empty);
    assert_eq!(quad(", passes: [], textures: []"), plain);
    assert_eq!(quad(", passes: [[\"blur\": 2]]"), empty);
}

#[test]
fn quads_stay_inside_an_offset_view() {
    let quads = "MetalView(\"quad\", \"#34C759\", instances: [[\"x\": 2, \"y\": 38, \"width\": 12, \"height\": 16], [\"x\": 24, \"y\": 16, \"width\": 10, \"height\": 12, \"opacity\": 0]]).frame(width: 40, height: 40).offset(x: 24, y: 16)";
    assert_eq!(placed(quads), placed("Rect().frame(width: 8, height: 10).fill(\"#34C759\").offset(x: 24, y: 46)"));
}

#[test]
fn a_glyph_of_an_atlas_uses_the_baseline_and_the_tint_of_a_text() {
    let atlas = "MetalView(\"atlas\", \"#219949\", instances: [[\"glyph\": \"$\", \"x\": 32, \"y\": 64]], textures: [[\"glyphs\": \"$\", \"size\": 34, \"weight\": \"bold\", \"design\": \"rounded\", \"features\": [\"cv09\"]]]).frame(width: 96, height: 96)";
    for scale in [1., 2.] {
        let placed = |view: &str| at_scale(&format!("ZStack(alignment: .topLeading) {{ {BLANK}\n{view} }}"), scale);
        let symbol = at_scale(&format!("{atlas}.background(\"#FFFFFF\")"), scale);
        assert_ne!(symbol, at_scale(BLANK, scale), "{scale}");
        assert_eq!(symbol, placed(&format!("ZStack(alignment: .topLeading) {{ {atlas}.offset(x: -32, y: -32) }}.frame(width: 32, height: 32).offset(x: 32, y: 32)")), "{scale}");
        let text = "HStack(spacing: 0, alignment: .firstBaseline) { Rect().frame(width: 32, height: 64).fill(\"#FFFFFF\")\nText(\"$\").font(size: 34, weight: .bold, design: .rounded, features: [\"cv09\"]).color(\"#219949\") }";
        assert_eq!(symbol, placed(text), "{scale}");
    }
}

#[test]
fn glyphs_with_a_scale_or_a_sampler_of_their_own_are_skipped() {
    let glyph = |factor: u32, sampler: &str| shot(&format!("MetalView(\"atlas\", \"#219949\", instances: [[\"glyph\": \"$\", \"x\": 32, \"y\": 64, \"scale\": {factor}]], textures: [[\"glyphs\": \"$\", \"size\": 34, \"filter\": \"{sampler}\"]]){SHEET}"));
    let empty = shot(BLANK);
    assert_ne!(glyph(1, "linear"), empty);
    assert_eq!(glyph(2, "linear"), empty);
    assert_eq!(glyph(1, "trilinear"), empty);
}

#[test]
fn invalid_or_oversized_batches_do_not_draw_their_first_part() {
    let bar = "[\"x\": 48, \"y\": 40, \"width\": 16, \"height\": 64]";
    let batch = |bars: &str| {
        let mut stage = Shown::open(&format!("state bars = []\non fill() {{ bars = {bars} }}\nMetalView(\"quad\", \"#34C759\", instances: bars){SHEET}"), 96., 96., 1.);
        stage.send("fill", &[]).shot()
    };
    let empty = shot(BLANK);
    assert_ne!(batch(&format!("[{bar}]")), empty);
    assert_ne!(batch(&format!("map(range(16384), i => {bar})")), empty);
    for bars in [format!("[{bar}, [\"x\": \"bad\"]]"), "[[\"x\": 48, \"y\": 48, \"width\": 1000000, \"height\": 1, \"scale\": 1000000]]".to_owned(), format!("map(range(16385), i => {bar})")] {
        assert_eq!(batch(&bars), empty, "{bars}");
    }
}

fn moving(parameters: &str, speed: u32) -> Shown {
    let mut stage = Shown::open(&format!("state position = 12\non move(to) {{ position = to }}\nMetalView(\"quad\", \"red\", instances: [[\"x\": position, \"y\": 30, \"width\": 10, \"height\": 10]]).frame(width: 96, height: 96).animation({parameters}).speed({speed})"), 96., 96., 1.);
    assert!(!stage.moves(0.));
    stage.send_at(1., "move", &[StateInput::Int(48)]);
    stage
}

fn check(stage: &mut Shown, times: &[(f64, bool)]) {
    for &(now, moves) in times {
        assert_eq!(stage.moves(now), moves, "{now}");
    }
}

#[test]
fn new_places_of_instances_move_until_they_settle_or_motion_is_reduced() {
    let linear = "duration: 1, curve: \"linear\"";
    let mut stage = moving(linear, 1);
    check(&mut stage, &[(1., true), (1.5, true), (2.1, false)]);
    stage.send_at(3., "move", &[StateInput::Int(80)]);
    assert!(stage.moves(3.));
    stage.surface.reduces_motion = true;
    assert!(!stage.moves(3.1));
    check(&mut moving(linear, 0), &[(1., false), (1.5, false)]);
    check(&mut moving(linear, 2), &[(1., true), (1.25, true), (1.6, false)]);
}

#[test]
fn springs_of_instances_leave_out_their_delay_and_come_to_rest() {
    for damping in [0, 40] {
        check(&mut moving(&format!("mass: 1, stiffness: 400, damping: {damping}, delay: 1"), 1), &[(1., true), (2., true), (4.1, false)]);
    }
}

const PASSES: &str = r#"
    shader halves """
    LOOM_FILL(halves) { return position.x < u.size.x * 0.5 ? half4(1, 0, 0, 1) : half4(0, 0, 1, 1); }
    """
    shader swap """
    LOOM_COLOR_EFFECT(swap) { return half4(color.b, color.g, color.r, color.a) * half(loom_arg(u, 0, 1.0)); }
    """
    shader mirror """
    LOOM_LAYER_EFFECT(mirror) { return layer.sample(float2(u.size.x - position.x, position.y)); }
    """
    shader nothing """
    LOOM_FILL(nothing) { return half4(0); }
    """
    shader ember """
    LOOM_FILL(ember) { return half4(1, 0, 0, 1); }
    """
"#;

fn pass(view: &str) -> Shot {
    Shown::open(&format!("{PASSES}\n{view}"), 40., 20., 1.).shots(&[0., 0.2])
}

#[test]
fn passes_are_on_the_screen() {
    let halves = |passes: &str| pass(&format!("MetalView(\"halves\", passes: [{passes}]).frame(width: 40, height: 20)"));
    let colors = |shown: &Shot, places: [f64; 2]| places.map(|x| shown.rgb(x, 10.));
    let plain = halves("");
    assert_eq!((colors(&plain, [2., 19.]), plain.rgb(37., 10.)), ([RED, RED], BLUE));
    assert_eq!(colors(&halves("[\"shader\": \"swap\"]"), [2., 37.]), [BLUE, RED]);
    let blur = "[\"blur\": 3, \"edge\": \"extend\"]";
    for passes in [blur.to_owned(), format!("[\"shader\": \"mirror\"], {blur}, [\"shader\": \"mirror\"]")] {
        let soft = halves(&passes);
        assert_eq!(soft.rgb(2., 10.), RED, "{passes}");
        let [red, _, blue] = soft.rgb(19., 10.);
        assert!((110..=150).contains(&red) && (105..=145).contains(&blue), "{passes} {red} {blue}");
    }
    for (width, height) in [(1., 1.), (0.5, 20.), (40., 0.5)] {
        pass(&format!("MetalView(\"halves\", passes: [[\"blur\": 100], [\"shader\": \"mirror\", \"scale\": 0.125], [\"blur\": [0, 5]]]).frame(width: {width}, height: {height})"));
    }
}

#[test]
fn a_blended_view_keeps_its_passes_also_when_it_turns() {
    let ember = "MetalView(\"nothing\", passes: [[\"shader\": \"ember\"]]).fillWidth().fillHeight()";
    let below = "Rect().fill(\"#0000FF\").fillWidth().fillHeight()";
    let card = format!("ZStack {{ {below} ZStack {{ {ember} }}.fillWidth().fillHeight().blend(\"plusL\") }}.frame(width: 40, height: 20)");
    let leaf = format!("ZStack {{ {below} {ember}.blend(\"plusL\") }}.frame(width: 40, height: 20)");
    for view in [card.clone(), leaf, format!("{card}.rotation(20)")] {
        assert_eq!(pass(&view).rgb(20., 10.), [255, 0, 255], "{view}");
    }
}

fn untrusted(source: &str, width: f64, height: f64) -> Shown {
    Shown::trusted(source, [width, height], 2., 0., Trust::Untrusted)
}

#[test]
fn effects_of_a_document_read_and_move_the_content() {
    let halves = "HStack(spacing: 0) { Rect().fill(\"#FF0000\").frame(width: 20, height: 40) Rect().fill(\"#0000FF\").frame(width: 20, height: 40) }.frame(width: 40, height: 40)";
    let shown = untrusted(&format!("shader shove \"\"\"\nLOOM_DISTORTION_EFFECT(shove) {{ return position - float2(u.args[0].x, 0); }}\n\"\"\"\n{PASSES}\nHStack(spacing: 0) {{ {halves}.colorEffect(\"swap\")\n{halves}.distortionEffect(\"shove\", 10)\n{halves}.layerEffect(\"mirror\") }}.fillWidth().fillHeight()"), 120., 40.).shot();
    let colors = [10., 30., 55., 65., 75., 90., 110.].map(|x| shown.rgb(x, 20.));
    assert_eq!(colors, [BLUE, RED, RED, RED, BLUE, BLUE, RED]);
    assert!(![RED, BLUE].contains(&shown.rgb(44., 20.)));
}

const UNPACK: &str = "half4(half3(float3(floor(u.args[0].x / 65536.0), floor(fmod(u.args[0].x, 65536.0) / 256.0), fmod(u.args[0].x, 256.0)) / 255.0), 1.0h)";

#[test]
fn a_document_packs_a_color_into_one_argument() {
    let source = format!("shader packed \"\"\"\nLOOM_FILL(packed) {{ return {UNPACK}; }}\n\"\"\"\nshader painted \"\"\"\nLOOM_COLOR_EFFECT(painted) {{ return {UNPACK}; }}\n\"\"\"\nshader stamp \"\"\"\nLOOM_INSTANCE(stamp) {{ return {UNPACK}; }}\n\"\"\"\nHStack(spacing: 0) {{ MetalView(\"packed\", 16728128).frame(width: 40, height: 40)\nRect().fill(\"#0000FF\").frame(width: 40, height: 40).colorEffect(\"painted\", 16728128)\nMetalView(\"stamp\", 16728128, still: true, instances: [[\"x\": 20, \"y\": 20, \"width\": 40, \"height\": 40]]).frame(width: 40, height: 40) }}");
    let shown = Shown::open(&source, 120., 40., 1.).shot();
    assert_eq!([20., 60., 100.].map(|x| shown.rgb(x, 20.)), [[255, 64, 64]; 3]);
}

#[test]
fn a_block_replaces_the_built_in_shader_of_its_name_at_every_size() {
    for (name, side) in [("gradient", 60.), ("plain", 60.), ("plain", 200.)] {
        let source = format!("shader {name} \"\"\"\nLOOM_FILL({name}) {{ return half4(0.0h, 1.0h, 0.0h, 1.0h); }}\n\"\"\"\nMetalView(\"{name}\").frame(width: {side}, height: {side})");
        assert_eq!(untrusted(&source, side, side).shot().rgb(side / 2., side / 2.), [0, 255, 0], "{name} {side}");
    }
}

const PLAIN: &str = r#"
    shader plain """
    LOOM_FILL(plain) { return loom_color(u.args[0]); }
    """
    shader stamp """
    LOOM_INSTANCE(stamp) { return loom_color(u.args[0]); }
    """
    shader middle """
    LOOM_PLACE(middle) { return float4x4(float4(u.size * 0.5, u.size.x, 0), float4(1), float4(0), float4(1, 0, 0, 0)); }
    """
    shader cover """
    LOOM_COLOR_EFFECT(cover) { return loom_color(u.args[0]); }
    """
"#;

#[test]
fn a_translucent_color_is_multiplied_by_its_opacity_once() {
    let views = [
        "Rect().fill(RED)", "MetalView(\"plain\", RED)", "MetalView(\"stamp\", RED, instances: 1, place: \"middle\")",
        "Rect().fill(\"#0000FF\").colorEffect(\"cover\", RED)", "MetalView(\"plain\", RED).cornerRadius(8).clip()", "MetalView(\"plain\", RED).rotation(90)",
    ];
    let row: String = views.iter().map(|view| view.replace("RED", "\"#FF000080\"") + ".frame(width: 40, height: 40)\n").collect();
    let shown = untrusted(&format!("{PLAIN}\nHStack(spacing: 0) {{ {row} }}.fillWidth().fillHeight().background(\"#FFFFFF\")"), 240., 40.).shot();
    for (at, view) in views.iter().enumerate() {
        assert_eq!(shown.rgb(at as f64 * 40. + 20., 20.), [255, 127, 127], "{view}");
    }
}

#[test]
fn a_glow_only_mixes_its_color_with_the_picture_below() {
    let glow = |place: &str| format!("half4(half3(1.0, 0.902, 0.6), 1) * half(saturate(1 - length({place} - 0.5) * 2))");
    let shaders = format!("{PLAIN}\nshader glow \"\"\"\nLOOM_FILL(glow) {{ return {}; }}\n\"\"\"\nshader spark \"\"\"\nLOOM_INSTANCE(spark) {{ return {}; }}\n\"\"\"\n", glow("position / u.size"), glow("instance.uv"));
    let page = |view: &str| untrusted(&format!("{shaders}ZStack {{ Rect().gradient(colors: [\"#1030A0\", \"#E05010\"], angle: 0).fillWidth().fillHeight()\n{view} }}"), 60., 60.).shot();
    let below = page("");
    for view in ["MetalView(\"glow\")", "MetalView(\"spark\", instances: 1, place: \"middle\")"] {
        let shown = page(&format!("{view}.frame(width: 60, height: 60)"));
        let mut changed = 0;
        for (before, after) in below.picture.pixels().zip(shown.picture.pixels()) {
            for ((&under, &over), light) in before.0.iter().zip(&after.0).zip([255, 230, 153]) {
                changed += usize::from(under != over);
                assert!((under.min(light).saturating_sub(1)..=under.max(light).saturating_add(1)).contains(&over), "{view}");
            }
        }
        assert!(changed > 10_000, "{view}: {changed}");
    }
}

#[test]
fn only_an_animated_program_asks_for_frames() {
    for (animated, calm) in [(true, false), (true, true), (false, false)] {
        let mut stage = untrusted(&format!("shader wave \"\"\"\nLOOM_FILL(wave) {{ return half4(half(fract(u.time)), 0.0h, 0.0h, 1.0h); }}\n\"\"\"\nMetalView(\"wave\", animated: {animated}).frame(width: 40, height: 40)"), 40., 40.);
        stage.surface.reduces_motion = calm;
        assert_eq!([1., 1.1, 1.2].map(|now| stage.moves(now)), [animated && !calm; 3]);
    }
}

#[test]
fn instances_follow_the_pointer() {
    let page = |light: &str, look: &str| format!("shader spark \"\"\"\nLOOM_INSTANCE(spark) {{ return half4(half(0.5 + 0.5 * u.args[1].x), half(0.5 + 0.5 * u.args[1].y), half(u.args[1].z), 1.0h); }}\n\"\"\"\nZStack {{ MetalView(\"spark\", args: [0, {light}], instances: [[\"x\": 20, \"y\": 20, \"width\": 30, \"height\": 30]]).frame(width: 40, height: 40){look} }}.fillWidth().fillHeight().id(\"card\")");
    let still = |light: &str| Shown::open(&page(light, ""), 100., 100., 1.).shot();
    let (rest, lit) = (still("[0, 0, 0, 0]"), still("[0.5, -0.5, 1, 0]"));
    assert_ne!(rest, lit);
    let mut stage = Shown::open(&page("[9, 9, 9, 9]", ".pointerTransform(reference: \"card\", shaderArgument: 1)"), 100., 100., 1.);
    assert_eq!(stage.shot(), rest);
    let mut now = 0.;
    let mut aim = |x: f64, y: f64| {
        stage.hover(x, y);
        for _ in 0..30 {
            now += 0.1;
            stage.at(now).shot();
        }
        stage.shot()
    };
    assert_eq!(aim(75., 25.), lit);
    assert_eq!(aim(150., 50.), rest);
}
