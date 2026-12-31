use super::*;
use crate::runtime_render::desktop_page::{
    desktop_text::drawn_texts,
    font_tests::{SLIDER, WORDS, clock, named},
};

const SYSTEM: &str = ".SystemUIFont";
const MONOSPACED: &str = if cfg!(windows) {
    "Consolas"
} else {
    "DejaVu Sans Mono"
};
const SERIF: &str = if cfg!(windows) {
    "Georgia"
} else {
    "DejaVu Serif"
};
const DIGITS: u32 = 8;
const FEATURES: u32 = !0xffff;

extern "C" fn roomy(page: u64, kind: u32, request: u64, length: usize) {
    if !matches!(kind, 0 | 22) {
        return answer(page, kind, request, length);
    }
    let packet = [b"LPI1".to_vec(), list(&[num(180.), num(30.)])].concat();
    assert!(loom_bridge::loom_page_answer(
        request,
        packet.as_ptr(),
        packet.len()
    ));
}

fn shown(source: &str, fonts: Vec<u8>) -> Page {
    let mut page = Page::hosted(source, SIZE, &[], fonts, roomy);
    page.frame(0.5);
    page
}

fn theme() -> Vec<u8> {
    let plain = [
        ("body", 13., 400., "", false, ""),
        ("label", 21., 700., "", false, ""),
        ("probe", 15., 600., "", false, ""),
    ];
    let own = [
        ("body", 16., 500., "", false, ""),
        ("probe", 14., 400., "", false, ""),
        ("probe.bold", 28., 700., "", false, ""),
        ("probe.light", 11., 300., "monospaced", false, ""),
        ("address", 11.5, 400., "Menlo", true, ""),
        ("price", 18., 600., "serif", false, "tnum,zero"),
    ];
    table(
        &plain,
        &own,
        [["", "", "", "", "", "", "", "Own", "Own"], ["Host"; 9]],
    )
}

fn drawn_faces(page: u64) -> Vec<(String, f32, f32, u32)> {
    drawn_texts(page).0
}

fn faces(source: &str) -> Vec<(String, f32, f32, u32)> {
    drawn_faces(shown(source, theme()).id)
}

#[test]
fn missing_families_draw_the_same_letters_as_the_system() {
    let _guard = exclusive();
    crate::desktop::text::tests::install_bundled();
    let letters = |fonts| {
        let picture = pixels(&play(Page::hosted(WORDS, SIZE, &[], fonts, roomy), vec![rest()]).1);
        let ground = *picture.get_pixel(0, 0);
        let rows = picture.rows().map(|row| row.copied().collect::<Vec<_>>());
        rows.filter(|row| row.iter().any(|pixel| *pixel != ground))
            .collect::<Vec<_>>()
    };
    let system = letters(vec![0]);
    assert!(system.len() > 30, "{}", system.len());
    assert!(system == letters(named()));
}

#[test]
fn a_text_is_selected_in_the_font_that_the_theme_gives_to_its_style() {
    let _guard = exclusive();
    let words = |look: &str| {
        let mut page = super::texts::opened(&format!(r#"VStack(alignment: .leading) {{ Text("Keeps the rig calibrated"){look}.selectable() }}"#), theme());
        let [x, y, _, height] = super::texts::places(&page)[0];
        (0..260).map(|step| super::texts::clicked(&mut page, [x + f64::from(step) + 0.5, y + height / 2.], 2)).collect::<Vec<_>>()
    };
    let named = words(r#".font("body")"#);
    assert!(named.iter().any(|word| word == "calibrated"), "{named:?}");
    assert_eq!(named, words(r#".font(size: 16, weight: "medium")"#));
    assert_ne!(named, words(""));
}

#[test]
fn a_text_is_drawn_in_the_font_that_the_theme_gives_to_its_style_and_weight() {
    let _guard = exclusive();
    for (look, family, size, weight, flags) in [
        ("", SYSTEM, 13., 400., 0),
        (r#".font("body")"#, SYSTEM, 16., 500., 0),
        (r#".font("unknown")"#, SYSTEM, 13., 400., 0),
        (r#".font("probe")"#, SYSTEM, 14., 400., 0),
        (r#".font("probe", weight: "bold")"#, SYSTEM, 28., 700., 0),
        (
            r#".font("probe", weight: "light")"#,
            MONOSPACED,
            11.,
            300.,
            0,
        ),
        (r#".font("probe", weight: "medium")"#, SYSTEM, 14., 400., 0),
        (
            r#".font("probe", size: 28, weight: "bold")"#,
            SYSTEM,
            28.,
            700.,
            0,
        ),
        (
            r#".font("probe", size: 14, weight: "bold")"#,
            SYSTEM,
            14.,
            400.,
            0,
        ),
        (
            r#".font("probe", size: 17, weight: "bold")"#,
            SYSTEM,
            17.,
            700.,
            0,
        ),
        (r#".font("probe", size: 17)"#, SYSTEM, 17., 600., 0),
        (r#".font("probe").monospaced()"#, MONOSPACED, 15., 600., 0),
        (
            r#".font("probe").monospaced("digits")"#,
            SYSTEM,
            15.,
            600.,
            DIGITS,
        ),
        (r#".font("probe").counter()"#, SYSTEM, 15., 600., DIGITS),
        (
            r#".font("probe").monospaced().counter()"#,
            MONOSPACED,
            15.,
            600.,
            0,
        ),
        (r#".font("probe", design: "serif")"#, SERIF, 15., 600., 0),
        (r#".font("probe", design: "app")"#, "Host", 15., 600., 0),
        (
            r#".font("probe", design: "app").monospaced("digits")"#,
            SYSTEM,
            15.,
            600.,
            DIGITS,
        ),
        (
            r#".font("probe", design: "default", weight: "bold")"#,
            SYSTEM,
            28.,
            700.,
            0,
        ),
        (r#".font("label", weight: "heavy")"#, "Own", 21., 800., 0),
        (r#".font("address")"#, "Menlo", 11.5, 400., DIGITS),
    ] {
        assert_eq!(
            faces(&format!(r#"Text("0:12"){look}"#)),
            [(family.to_owned(), size, weight, flags)],
            "{look}"
        );
    }
    let [(family, size, weight, flags)] = &faces(r#"Text("0:12").font("price")"#)[..] else {
        panic!()
    };
    assert_eq!((&**family, *size, *weight), (SERIF, 18., 600.));
    assert_ne!(flags & FEATURES, 0);
    let named = faces(r#"Text("0:12").font("label", features: ["tnum", "zero"])"#);
    assert_eq!(named, [(SYSTEM.to_owned(), 21., 700., *flags)]);
}

#[test]
fn a_run_of_a_text_is_drawn_in_the_font_that_the_theme_gives_to_it() {
    let _guard = exclusive();
    let runs = [
        ("", SYSTEM, 14., 400.),
        (r#", "weight": "bold""#, SYSTEM, 28., 700.),
        (r#", "weight": "light""#, MONOSPACED, 11., 300.),
        (r#", "mono": true"#, MONOSPACED, 15., 600.),
        (r#", "code": true"#, SYSTEM, 13., 600.),
        (r#", "size": 20"#, SYSTEM, 20., 600.),
        (r#", "size": 14, "weight": "medium""#, SYSTEM, 14., 400.),
        (r#", "style": "label""#, SYSTEM, 21., 700.),
        (r#", "style": "label", "weight": "heavy""#, "Own", 21., 800.),
        (r#", "style": "body""#, SYSTEM, 16., 500.),
        (r#", "style": "price""#, SYSTEM, 14., 400.),
        (r#", "style": "unknown""#, SYSTEM, 14., 400.),
        (r#", "name": "Named", "weight": "bold""#, "Named", 28., 700.),
    ];
    let source = runs
        .iter()
        .map(|(look, ..)| format!(r#"["text": "a"{look}]"#))
        .collect::<Vec<_>>()
        .join(", ");
    let expected = runs.map(|(_, family, size, weight)| (family.to_owned(), size, weight, 0));
    assert_eq!(
        faces(&format!(r#"Text(spans: [{source}]).font("probe")"#)),
        expected
    );
}

#[test]
fn an_open_page_is_drawn_in_its_new_fonts_and_another_page_keeps_its_own() {
    let _guard = exclusive();
    crate::desktop::text::tests::install_bundled();
    let source = r#"VStack { Text("Words").font("probe", weight: "bold"); Text(spans: [["text": "a "], ["text": "run", "weight": "bold"]]).font("probe") }"#;
    let exact = |size: u32| {
        format!(
            r#"VStack {{ Text("Words").font(size: {size}, weight: "bold"); Text(spans: [["text": "a "], ["text": "run", "weight": "bold", "size": {size}]]).font(size: 14) }}"#
        )
    };
    let other = || {
        table(
            &[],
            &[
                ("probe", 14., 400., "", false, ""),
                ("probe.bold", 20., 700., "", false, ""),
            ],
            [[""; 9]; 2],
        )
    };
    let picture = |page, steps| pixels(&play(page, steps).1);
    let open = |source: &str, fonts| Page::hosted(source, SIZE, &[], fonts, roomy);
    let [big, small] = [28, 20].map(|size| picture(open(&exact(size), vec![0]), vec![rest()]));
    assert!(big != small);
    assert!(picture(open(source, theme()), vec![rest()]) == big);
    assert!(
        picture(
            open(source, theme()),
            vec![rest(), act(move |page| wear(page, other())), rest()]
        ) == small
    );
    let (first, mut second) = (shown(source, theme()), shown(source, other()));
    let sizes = |page: &Page| {
        drawn_faces(page.id)
            .into_iter()
            .map(|(_, size, ..)| size)
            .collect::<Vec<_>>()
    };
    for _ in 0..2 {
        assert_eq!(
            (sizes(&first), sizes(&second)),
            (vec![28., 14., 28.], vec![20., 14., 20.])
        );
    }
    wear(&mut second, theme());
    second.frame(1.);
    assert_eq!(
        (sizes(&first), sizes(&second)),
        (vec![28., 14., 28.], vec![28., 14., 28.])
    );
    assert!(loom_bridge::page_fonts(|_| ()).is_none());
}

#[test]
fn the_letters_of_a_shader_change_with_the_fonts_of_an_open_page() {
    let _guard = exclusive();
    crate::desktop::text::tests::install_bundled();
    let source = r##"
let atlas = ["glyphs": "AB", "font": "probe", "weight": "bold", "outline": true]
let items = [["glyph": "A", "x": 60, "y": 40, "width": 80, "height": 60, "opacity": 1, "args": [0, 0]]]
MetalView("letters", [1], instances: items, textures: [atlas]).frame(width: 160, height: 100)

shader letters """
LOOM_INSTANCE(letters) {
    float alpha = float(inputs.sample0(instance.cellRect.xy + instance.uv * instance.cellRect.zw).a);
    return half4(half(alpha * u.args[0].x), 0, 0, half(alpha));
}
"""
"##;
    let other = || {
        table(
            &[],
            &[
                ("probe", 14., 400., "", false, ""),
                ("probe.bold", 20., 700., "", false, ""),
            ],
            [[""; 9]; 2],
        )
    };
    let picture =
        |fonts, steps| pixels(&play(Page::hosted(source, SIZE, &[], fonts, roomy), steps).1);
    let [big, small] = [theme(), other()].map(|fonts| picture(fonts, vec![rest()]));
    assert!(big != small);
    assert!(picture(theme(), vec![rest(), rest()]) == big);
    assert!(
        picture(
            theme(),
            vec![rest(), act(move |page| wear(page, other())), rest()]
        ) == small
    );
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn registered() -> &'static str {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/fonts/IBMPlexSans-SemiBold.ttf"
    );
    crate::desktop::text::registered::loom_text_register(
        std::ffi::CString::new(file).unwrap().as_c_str().into(),
    );
    "IBMPlexSans-SmBld"
}

#[test]
#[cfg(any(target_os = "linux", target_os = "windows"))]
fn the_title_of_a_quote_has_the_font_that_the_page_has_for_its_weight() {
    let _guard = exclusive();
    let source = r#"Text(spans: [["text": "Words", "quote": ["id": "a", "header": "Title"]]])"#;
    let picture = |weight, family| {
        let mut families = [""; 9];
        families[weight] = family;
        let fonts = table(&[], &[], [families, [""; 9]]);
        pixels(&play(Page::hosted(source, SIZE, &[], fonts, roomy), vec![rest()]).1)
    };
    let (medium, bold, family) = (4, 6, registered());
    assert!(picture(medium, family) != picture(medium, ""));
    assert!(picture(bold, family) == picture(bold, ""));
}

#[test]
#[cfg(any(target_os = "linux", target_os = "windows"))]
fn changing_the_family_redraws_the_slider_but_not_the_clock() {
    let _guard = exclusive();
    let own = registered();
    let picture = |control: &str, regular| {
        let mut families = [""; 9];
        families[3] = regular;
        let fonts = table(&[], &[], [families; 2]);
        pixels(&play(Page::hosted(control, SIZE, &[], fonts, roomy), vec![rest()]).1)
    };
    assert!(picture(SLIDER, own) != picture(SLIDER, ""));
    let time = picture(&clock(30), "");
    assert!(picture(&clock(31), "") != time);
    assert!(picture(&clock(30), own) == time);
}
