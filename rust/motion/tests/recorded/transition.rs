use crate::support::{Random, digest};
use loom_motion::{
    Curve, Rect,
    element_transition::{Context, Moving, Side, sides},
};

const NAMES: [&str; 23] = [
    "",
    "none",
    "fade",
    "opacity",
    "grow",
    "shrink",
    "springGrow",
    "springShrink",
    "softGrow",
    "softGrowHold",
    "softShrink",
    "nativeSoftGrow",
    "nativeSoftShrink",
    "slideRight",
    "slideLeftFade",
    "slideBottom",
    "slideTopFade",
    "slideLeading",
    "slide",
    "scale",
    "pop",
    "bounce",
    "unknown",
];
const SIGNS: [&str; 9] = [
    "",
    "+x4+y-7",
    "+blur40/0.25+below",
    "/0.5/linear+x3",
    "@0.9/0.4/spring+blur7",
    "//easeOutCirc+lift",
    "@0/0/linear",
    "+xinf+y-0",
    "+blurNaN",
];
const EDGES: [&str; 10] = [
    "-0",
    "0",
    "-0.5",
    "1.7976931348623157e308",
    "5e-324",
    "inf",
    "-inf",
    "nan",
    "-9223372036854775808",
    "9223372036854775807",
];

pub fn cases() -> Vec<String> {
    let mut random = Random::new(4044);
    let mut side = |sign: bool| {
        let name = NAMES[random.below(NAMES.len())];
        if sign { format!("{name}{}", SIGNS[random.below(SIGNS.len())]) } else { name.into() }
    };
    let mut texts = Vec::new();
    for (name, sign) in NAMES.iter().flat_map(|name| SIGNS.map(|sign| (name, sign))) {
        texts.push(format!("{name}{sign}|{}", side(true)));
    }
    for edge in EDGES {
        texts.push(format!("grow@{edge}|shrink"));
        texts.push(format!("fade/{edge}/linear|fade"));
        texts.push(format!("slideRight+x{edge}|slideLeft"));
        texts.push(format!("fade+blur{edge}/0.4|shrink+blur9"));
        texts.push(format!("softGrow|springShrink@{edge}"));
    }
    let pairs: Vec<_> = (0..512).map(|_| (side(false), side(true))).collect();
    for (enter, leave) in pairs {
        let (scale, seconds, x) = (random.share(), random.share(), random.below(260_001) as i64 - 130_000);
        texts.push(format!("{enter}@{scale}/{seconds}/linear+x{x}|{leave}"));
    }
    texts
}

pub fn poses(text: &str) -> String {
    let context = Context {
        frame: Rect::new(5., 7., 40., 30.),
        container_width: None,
        mirrored: false,
        own: Some(Curve::named("easeIn", 0.7, 0.1)),
        animation: 0.4,
        update_duration: 0.3,
        blur_limit: 16.,
    };
    let (enter, exit) = sides(text);
    let mut moving = Moving::entering(Side::read(enter, |v| v.parse().ok()), context, 0.);
    if !moving.moves(0.) {
        moving = Moving::default();
    }
    let mut shown = Vec::new();
    for (index, time) in [0., 0.0625, 0.125, 0.1875, 0.1875, 0.25, 0.5, 1.].into_iter().enumerate() {
        if index == 4
            && let Some(exit) = exit
            && !moving.leaving(Side::read(exit, |v| v.parse().ok()), context, time)
        {
            moving = Moving::default();
        }
        let pose = moving.pose(time);
        shown.extend([pose.opacity, pose.scale, pose.offset.x, pose.offset.y, pose.blur_own, pose.blur_radius]);
        shown.push(f64::from(u8::from(moving.moves(time))));
    }
    digest(&shown)
}
