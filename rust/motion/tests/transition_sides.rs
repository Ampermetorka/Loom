#![forbid(unsafe_code)]
#![allow(non_snake_case)]
use loom_motion::{
    Point, Preset, Timing,
    element_transition::{Side, entrance, sides},
};
fn side(text: &str) -> Side<'_> {
    Side::read(text, |v| v.parse().ok())
}
#[test]
fn testTheBarSplitsTheEnterAndExitSides() {
    assert_eq!(sides("grow|shrink"), ("grow", Some("shrink")));
    assert_eq!(sides("|fade"), ("", Some("fade")));
    assert_eq!(sides("fade|shrink|grow").1, Some("shrink|grow"));
}
#[test]
fn testATransitionWithoutExitTextHasNoExit() {
    for text in ["", "fade", "|", "fade|", "none/0.2", "none|"] {
        assert_eq!(sides(text).1, None);
    }
}
#[test]
fn testOnlyABareNoneIsImmediate() {
    assert_eq!(side(sides("none").0).name, "none");
    for text in ["none", "fade|none"] {
        assert!(side(sides(text).1.unwrap()).immediate);
    }
    for text in ["none/0.2", "none@1", "none+blur4", "None", "", "fade"] {
        assert!(!side(text).immediate);
    }
    assert_eq!(side("none/0.2+blur4").name, "none");
}
#[test]
fn testNoneOnAParentWithoutALayerStopsAnEntranceWithoutAName() {
    assert_eq!(entrance("", [("", false), ("none", true)]), None);
    assert_eq!(entrance("pop", [("none", true)]), Some("pop"));
    assert_eq!(entrance("", [("", true), ("none", true)]), Some(""));
    assert_eq!(entrance("none", [("none", true)]), None);
}
#[test]
fn testASideReadsAllItsPartsTogether() {
    let s = side("springShrink@0.5/0.3/easeOut+blur4/0.1+x-8+below+lift");
    assert_eq!(s.name, "springShrink");
    assert_eq!((s.scale, s.duration), (Some(0.5), Some(0.3)));
    assert_eq!(s.timing, Some(Timing::Preset(Preset::EaseOut)));
    assert_eq!((s.blur, s.blur_duration), (Some(4.), Some(0.1)));
    assert_eq!(s.offset, Some(Point { x: -8., y: 0. }));
    assert!(s.sinks && s.lifts);
    let s = side("né🙂@0.5/0.2/easeIn+blur4/0.3+below+x3");
    assert_eq!((s.name, s.scale, s.duration), ("né🙂", Some(0.5), Some(0.2)));
    assert_eq!(s.timing, Some(Timing::named("easeIn")));
}

#[test]
fn testTheNameEndsAtTheFirstSeparator() {
    for text in ["grow", "grow@0.5", "grow/0.2", "grow+x4", "grow@", "grow/", "grow+", "grow@0.5/0.2/spring+blur6+y4"] {
        assert_eq!(side(text).name, "grow");
    }
    for text in ["", "@0.5", "/0.2", "+x4"] {
        assert_eq!(side(text).name, "");
    }
    assert_eq!(side(" fade ").name, " fade ");
    assert_eq!(side("unknown").name, "unknown");
}

#[test]
fn testTheScale() {
    assert_eq!(side("grow@0.9/0.2/easeOut").scale, Some(0.9));
    assert_eq!(side("slideTop@-40").scale, Some(-40.));
    assert_eq!(side("grow@1e2").scale, Some(100.));
    assert_eq!(side("grow@inf").scale, Some(f64::INFINITY));
    for text in ["grow", "grow@", "grow@x", "grow@ 0.5", "grow@0.5@2", "grow/0.2@0.5", "grow+@0.5"] {
        assert_eq!(side(text).scale, None);
    }
}

#[test]
fn testTheDuration() {
    assert_eq!(side("fade/0.25").duration, Some(0.25));
    assert_eq!(side("fade/0.3/bogus").duration, Some(0.3));
    assert_eq!(side("fade/0.3/").duration, Some(0.3));
    assert_eq!(side("fade/0.4+blur6/0.15").duration, Some(0.4));
    assert_eq!(side("fade/-1").duration, Some(-1.));
    assert_eq!(side("fade/0").duration, Some(0.));
    assert_eq!(side("fade/inf").duration, Some(f64::INFINITY));
    for text in ["fade", "fade/", "fade/x", "fade//easeIn", "fade/ 0.2", "fade/0.2@3", "fade/easeIn", "fade+blur6/0.15"]
    {
        assert_eq!(side(text).duration, None);
    }
}

#[test]
fn testTheCurve() {
    for (name, timing) in [
        ("linear", Timing::LINEAR),
        ("easeIn", Timing::named("easeIn")),
        ("easeOut", Timing::named("easeOut")),
        ("easeOutCirc", Timing::Bezier([0., 0.55, 0.45, 1.])),
        ("easeInOut", Timing::named("easeInOut")),
    ] {
        assert_eq!(side(&format!("fade/0.3/{name}")).timing, Some(timing));
    }
    assert!(side("fade/0.3/spring").spring);
    assert!(side("fade/x/spring").spring);
    for text in ["fade/0.4/easeIn+blur6", "fade//easeIn"] {
        assert_eq!(side(text).timing, Some(Timing::named("easeIn")));
    }
    for text in [
        "fade",
        "fade/0.3",
        "fade/0.3/",
        "fade/0.3/bogus",
        "fade/0.3/Linear",
        "fade/0.3/easeIn/x",
        "fade/easeIn",
        "fade/0.4+blur6/0.15",
        "fade+x4/0.3/easeIn",
    ] {
        assert!(side(text).timing.is_none() && !side(text).spring);
    }
}

#[test]
fn testTheOffset() {
    assert_eq!(side("springGrow@0.01+x-120+y8").offset, Some(Point { x: -120., y: 8. }));
    assert_eq!(side("fade/0.2/easeOut+blur6+y-4").offset, Some(Point { x: 0., y: -4. }));
    assert_eq!(side("fade+x0").offset, Some(Point::default()));
    assert_eq!(side("fade+x4+x6").offset, Some(Point { x: 6., y: 0. }));
    assert_eq!(side("fade+x4+xbad+xinf+xnan").offset, Some(Point { x: 4., y: 0. }));
    assert_eq!(side("fade++x4+").offset, Some(Point { x: 4., y: 0. }));
    assert_eq!(side("fade+x1e9+y-1e9").offset, Some(Point { x: 100_000., y: -100_000. }));
    for text in
        ["fade", "fade+", "fade+x", "fade+x 4", "fade+X4", "fade+z4", "fade+4", "fade+blur6", "fade/x4", "fadex4"]
    {
        assert_eq!(side(text).offset, None);
    }
}

#[test]
fn testTheBlur() {
    assert_eq!(side("fade+blur6").blur, Some(6.));
    assert_eq!(side("fade+blur6").blur_duration, None);
    assert_eq!(side("fade+x4+blur6/0.15").blur, Some(6.));
    assert_eq!(side("fade+x4+blur6/0.15").blur_duration, Some(0.15));
    assert_eq!(side("fade+blur-6/-1").blur, Some(0.));
    assert_eq!(side("fade+blur-6/-1").blur_duration, Some(0.));
    assert_eq!(side("fade+blur6/x").blur, Some(6.));
    assert_eq!(side("fade+blur6/x").blur_duration, None);
    assert_eq!(side("fade+blur6/0.1/2").blur_duration, None);
    assert_eq!(side("fade+blur/0.2").blur, None);
    assert_eq!(side("fade+blur/0.2").blur_duration, Some(0.2));
    for text in ["fade", "blur6", "fade+blur", "fade+blurry", "fade+Blur6", "fade+ blur6"] {
        assert_eq!(side(text).blur, None);
        assert_eq!(side(text).blur_duration, None);
    }
}

#[test]
fn testTheLastBlurWinsAndKeepsAnEarlierDuration() {
    assert_eq!(side("fade+blur6/0.2+blur8").blur, Some(8.));
    assert_eq!(side("fade+blur6/0.2+blur8").blur_duration, Some(0.2));
    assert_eq!(side("fade+blur6+blurx").blur, None);
    assert_eq!(side("fade+blur6/0.2+blur8/x").blur_duration, None);
}

#[test]
fn testBelowSinksTheViewAndLiftLiftsIt() {
    assert!(side("fade/0.2/easeOut+below").sinks);
    assert!(side("fade+blur4++below+x2").sinks);
    for text in ["fade", "below", "fade/below", "fade+blur4", "fade+belowx", "fade+Below", "fade+ below"] {
        assert!(!side(text).sinks);
    }
    for text in ["fade+blur4+lift", "fade+lift+blur4", "fade+lifted"] {
        assert!(side(text).lifts);
    }
    for text in ["fade", "lift", "fade/lift", "fade+blur4", "fade+ lift", "fade+uplift"] {
        assert!(!side(text).lifts);
    }
}
