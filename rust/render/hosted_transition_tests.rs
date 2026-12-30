use super::*;
use std::collections::HashSet;

const SHEET: [f64; 2] = [480., 360.];
const STEPS: [&str; 19] =
    ["on", "0.04", "0.06", "0.1", "0.15", "0.5", "off", "0.04", "0.06", "0.1", "0.15", "0.5", "on", "0.08", "off", "0.06", "on", "0.08", "0.6"];

type Cell = (String, String);

fn kinds() -> Vec<Cell> {
    let names = [
        "fade", "opacity", "fade/0.3/easeIn", "fade/0.4/spring", "softGrow", "softGrowHold", "nativeSoftGrow", "grow", "grow@0.5/0.3/linear", "springGrow",
        "scale", "pop", "bounce", "slideLeading", "slide", "slideRight", "slideLeft@12", "slideTopFade", "slideBottomFade/0.4/spring", "fade+x10+y-6",
        "fade/0.3/linear+blur4", "grow+blur6/0.2", "none", "unknown", "|softShrink", "|nativeSoftShrink", "|shrink", "|shrink@0.5/0.3/linear",
        "|springShrink", "|fade+x-8+y4", "|fade/0.3+blur5", "|slideTop", "|slideRightFade", "|fade/0.4/easeOutCirc",
    ];
    let cell = |name: &str| (name.into(), format!(r##"if on {{ Rect().fill("#2060c0").frame(width: 30, height: 20).transition("{name}") }}"##));
    names.map(cell).into()
}

fn shapes() -> Vec<Cell> {
    let words = [
        ("FADE", r#".transition("fade/0.3/linear|fade/0.3/linear")"#),
        ("GROW", r#".transition("grow/0.3/linear|shrink/0.3/linear")"#),
        ("RED", r##"Rect().fill("#c02020").frame(width: 30, height: 20)"##),
        ("GREEN", r##"Rect().fill("#20a020").frame(width: 30, height: 20)"##),
        ("DARK", r##"Rect().fill("#202020").frame(width: 10, height: 30)"##),
        ("SWAP", "ZStack { if on { RED } else { GREEN } }"),
        ("BOX", r##"ZStack(alignment: .topLeading) { GREEN.offset(x: 10, y: 12)GROW }.frame(width: 50, height: 40).background("#f0d0d0")"##),
        ("HOST", "ZStack(alignment: .topLeading) { if on { REDFADE } }.frame(width: 40, height: 40)"),
    ];
    let shapes = [
        ("no name", "if on { RED }"),
        ("either", "if on { REDFADE } else { GREENFADE }"),
        ("either grow", "if on { REDGROW } else { GREENGROW }"),
        ("between", "RED if on { GREEN.offset(x: 8, y: 6)FADE } DARK"),
        ("depth", "RED.zIndex(2) if on { GREEN.offset(x: 8, y: 6).zIndex(1)FADE } DARK"),
        ("below", r#"RED.id("row-1") if on { GREEN.offset(x: 8, y: 6).id("row-2").transition("fade/0.3/linear|fade/0.3/linear+below") }"#),
        ("rows", r##"VStack(spacing: 2) { for k in on ? [1, 2, 3] : [1, 3] key k { Rect().fill("#20\(k + 10)80").frame(width: 30, height: 12)FADE } }"##),
        ("rows without", r##"VStack(spacing: 2) { for k in on ? [1, 2, 3] : [3, 1] key k { Rect().fill("#20\(k + 10)80").frame(width: 30, height: 12) } }"##),
        ("inside", "if on { ZStack(alignment: .topLeading) { REDFADE }.frame(width: 50, height: 40) }"),
        ("both", "if on { BOXFADE }"),
        ("lift", r#"if on { BOX.transition("fade/0.3/linear|fade/0.3/linear+lift") }"#),
        ("part clear", "if on { RED.opacity(0.5)FADE }"),
        ("turned", "if on { RED.rotation(30)GROW }"),
        ("scaled", "if on { RED.scale(0.7)GROW }"),
        ("shadow", r##"if on { RED.shadow(color: "#000000", radius: 4, y: 2)FADE }"##),
        ("shadow grow", r##"if on { RED.shadow(color: "#000000", radius: 4, y: 2)GROW }"##),
        ("border", r##"if on { RED.border("#000000", 2)FADE }"##),
        ("round", "if on { RED.cornerRadius(6)GROW }"),
        ("text", r#"if on { Text("Ab")FADE }"#),
        ("text grow", r#"if on { Text("Ab")GROW }"#),
        (
            "clip",
            r#"ZStack(alignment: .topLeading) { if on { RED.offset(x: 10, y: 10).transition("slideRight/0.3/linear|slideTop/0.3/linear") } }.frame(width: 34, height: 26).clip()"#,
        ),
        ("faded host", "ZStack(alignment: .topLeading) { if on { RED.offset(x: 10, y: 10)FADE } }.frame(width: 40, height: 40).opacity(0.5)"),
        ("host goes", "HOST.offset(x: on ? 0 : 14)"),
        ("host goes timed", "HOST.offset(x: on ? 0 : 14).animation(duration: 0.3)"),
        ("own curve", r#"if on { RED.transition("fade").animation("easeOut", duration: 0.4) }"#),
        ("fits", "ViewThatFits { if on { REDFADE } }"),
        ("group", "if on { Group { RED GREEN.offset(x: 14, y: 22) }FADE }"),
        ("swap fade", r#"SWAP.contentTransition("fade").animation(duration: 0.3)"#),
        ("swap push", r#"SWAP.contentTransition("pushFromRight").animation(duration: 0.3)"#),
        ("swap flip", r#"SWAP.contentTransition("flip").animation(duration: 0.3)"#),
        ("swap move", r#"SWAP.contentTransition("moveInFromTop").animation(duration: 0.3)"#),
        ("text swap", r#"Text(on ? "Two" : "One").contentTransition("push").animation(duration: 0.3)"#),
        ("text fade", r#"Text(on ? "Two" : "One").contentTransition("fade").animation(duration: 0.3)"#),
        ("number", r#"Text(on ? "25" : "17").contentTransition("numericText").animation(duration: 0.3)"#),
    ];
    let written = |shape: &str| words.iter().rev().fold(shape.to_owned(), |shape, (word, meaning)| shape.replace(word, meaning));
    shapes.map(|(name, shape)| (name.into(), written(shape))).into()
}

fn sheet(cells: &[Cell]) -> String {
    let place = |(at, (_, view)): (usize, &Cell)| {
        let [x, y] = [at % 8, at / 8].map(|n| n * 60 + 14);
        format!("ZStack(alignment: .topLeading) {{ {view} }}.frame(width: 60, height: 60).offset(x: {x}, y: {y})")
    };
    let views = cells.iter().enumerate().map(place).collect::<Vec<_>>().join("\n");
    format!(
        r##"
            state on = false
            on plain() {{ on = !on }}
            on timed() {{ withAnimation(0.4) {{ on = !on }} }}
            ZStack(alignment: .topLeading) {{ {views} }}.fillWidth().fillHeight().background("#ffffff")
        "##
    )
}

fn number(bytes: &[u8]) -> usize {
    bytes.iter().fold(0, |sum, &byte| sum << 8 | usize::from(byte))
}

struct Plist<'a> {
    bytes: &'a [u8],
    offsets: usize,
    offset: usize,
    reference: usize,
}

impl<'a> Plist<'a> {
    fn object(&self, id: usize) -> (usize, &'a [u8]) {
        let at = number(&self.bytes[self.offsets + id * self.offset..][..self.offset]);
        let (count, body) = (usize::from(self.bytes[at] & 15), &self.bytes[at + 1..]);
        if count < 15 { return (count, body) }
        let size = 1 << (body[0] & 15);
        (number(&body[1..=size]), &body[size + 1..])
    }

    fn data(&self, id: usize) -> &'a [u8] {
        let (count, body) = self.object(id);
        &body[..count]
    }

    fn items(&self, id: usize, sides: usize) -> Vec<usize> {
        let (count, body) = self.object(id);
        body.chunks(self.reference).take(count * sides).map(number).collect()
    }
}

fn known(name: &str) -> Vec<&'static [u8]> {
    #[cfg(target_os = "linux")]
    let bytes = include_bytes!("../../Devkit/desktop/fixtures/swift-transitions.plist");
    #[cfg(target_os = "windows")]
    let bytes = include_bytes!("../../Devkit/desktop/fixtures/windows/swift-transitions.plist");
    let tail = &bytes[bytes.len() - 32..];
    let list = Plist { bytes, offsets: number(&tail[24..]), offset: tail[6].into(), reference: tail[7].into() };
    let tests = list.items(number(&tail[16..24]), 2);
    let (names, pictures) = tests.split_at(tests.len() / 2);
    let at = names.iter().position(|&id| list.data(id) == name.as_bytes()).unwrap();
    list.items(pictures[at], 1).into_iter().map(|id| list.data(id)).collect()
}

fn compare(name: &str, cells: &[Cell], timed: bool, scale: u32, flags: i64) {
    compare_placed(name, cells, timed, scale, flags, false);
}

fn compare_placed(name: &str, cells: &[Cell], timed: bool, scale: u32, flags: i64, inside: bool) {
    let changes = ["swap fade", "swap push", "swap move", "text swap", "text fade"];
    let checks = |name: &str| !inside || changes.contains(&name);
    let _guard = exclusive();
    let known = known(name);
    assert_eq!(known.len(), STEPS.len() + 1);
    let side = 60 * scale;
    let cell = |picture: &image::RgbaImage, at: u32| {
        let column = if flags & RIGHT_TO_LEFT != 0 { 7 - at % 8 } else { at % 8 };
        image::imageops::crop_imm(picture, column * side, at / 8 * side, side, side).to_image().into_raw()
    };
    let mut seen = vec![HashSet::new(); cells.len()];
    for (count, known) in known.into_iter().enumerate() {
        let mut page = Page::open(&sheet(cells), SHEET);
        (page.scale, page.flags, page.next) = (scale.into(), SHARP | flags, 1.);
        if inside {
            let mut around = Page::open(r#"Media("screen:sheet").fillWidth().fillHeight()"#, SHEET);
            (around.scale, around.flags, around.next) = (page.scale, page.flags, page.next);
            page.around = Some((around.into(), "screen:sheet"));
        }
        let steps = STEPS[..count].iter().map(|step| {
            Box::new(move |page: &mut Page| {
                page.next = page.now + step.parse().unwrap_or(0.001);
                if step.starts_with('o') { page.send(&[int(1), text(if timed { "timed" } else { "plain" }), list(&[])]) }
            }) as Step
        });
        let [shown, known] = [&play(page, steps.collect()).1, known].map(pixels);
        for (at, (name, _)) in cells.iter().enumerate().filter(|(_, (name, _))| checks(name)) {
            let [shown, known] = [&shown, &known].map(|picture| cell(picture, at as u32));
            let apart = shown.iter().zip(&known).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            let most = match name.as_str() {
                "swap flip" if timed && count == 16 => 2,
                "fade/0.3/linear+blur4" if [2, 14].contains(&count) => 2,
                "|fade/0.3+blur5" if [16, 18].contains(&count) => 2,
                "both" | "lift" | "grow+blur6/0.2" => 25,
                "inside" if timed => 55,
                _ => 1,
            };
            assert!(apart <= most, "{name}, step {count}: {apart}");
            seen[at].insert(known);
        }
    }
    for ((name, _), seen) in cells.iter().zip(seen).filter(|((name, _), _)| checks(name)) {
        let is_still = name == "none" || !timed && ["no name", "rows without"].contains(&name.as_str());
        assert!(is_still || seen.len() > 2, "{name} does not move");
    }
}

fn flip() -> String {
    shapes().into_iter().find(|(name, _)| name == "swap flip").unwrap().1
}

#[test]
fn a_flip_without_drawing_on_the_container() {
    compare("testFlipWithoutDrawingOnTheContainer", &[("swap flip".into(), flip())], true, 1, 0);
}

#[test]
fn a_flip_with_drawing_on_the_container() {
    let card = flip().replace(".contentTransition", r##".background("#203040").contentTransition"##);
    compare("testFlipWithDrawingOnTheContainer", &[("painted flip".into(), card)], true, 1, 0);
}

#[test]
fn views_come_and_go_as_recorded() {
    compare("testViewsComeAndGoAsInSwift", &kinds(), false, 1, 0);
}

#[test]
fn views_come_and_go_in_a_timed_change_as_recorded() {
    compare("testViewsComeAndGoInATimedChangeAsInSwift", &kinds(), true, 1, 0);
}

#[test]
fn views_come_and_go_in_a_mirrored_page_as_recorded() {
    compare("testViewsComeAndGoInAMirroredPageAsInSwift", &kinds(), true, 2, RIGHT_TO_LEFT);
}

#[test]
fn views_in_containers_come_and_go_as_recorded() {
    compare("testViewsInContainersComeAndGoAsInSwift", &shapes(), false, 1, 0);
}

#[test]
fn views_in_containers_come_and_go_in_a_timed_change_as_recorded() {
    compare("testViewsInContainersComeAndGoInATimedChangeAsInSwift", &shapes(), true, 1, 0);
}

#[test]
fn a_page_inside_another_page_changes_its_content_as_recorded() {
    compare_placed("testViewsInContainersComeAndGoAsInSwift", &shapes(), false, 1, 0, true);
    compare_placed("testViewsInContainersComeAndGoInATimedChangeAsInSwift", &shapes(), true, 1, 0, true);
}
