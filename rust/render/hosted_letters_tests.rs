use super::*;
use std::{mem, sync::Mutex, thread};

const DOCUMENT: &str = r#"
import text
state answers = []
on measure(words, font) {
    answers = [text.measure(words, font, 90), text.size(words, font, 90), text.drawingSize(words, font), text.containerSize(words, font, 90),
        text.clusters(words, font, 90), text.frames(words, font, 90), text.lines(words, font, 90), text.font(font), text.ink("W", font, 2)]
}
Rect()
"#;

static ASKED: Mutex<Vec<String>> = Mutex::new(Vec::new());

extern "C" fn changed() {}

extern "C" fn app(_: u64, kind: u32, request: u64, length: usize) {
    if kind == 2 {
        let mut question = vec![0; length];
        assert!(loom_bridge::loom_bridge_read(
            request,
            question.as_mut_ptr(),
            length
        ));
        ASKED.lock().unwrap().push(Reader(&question).text());
    }
}

fn record(fields: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let count = (fields.len() as u32).to_le_bytes();
    let fields = fields
        .iter()
        .map(|(name, value)| [&text(name)[1..], value].concat())
        .collect::<Vec<_>>();
    [&[7][..], &count, &fields.concat()].concat()
}

fn fonts(size: f64, family: &str) -> Vec<u8> {
    let names = |name: &str| {
        list(
            &[".SystemUIFont"; 7]
                .iter()
                .chain(&[name; 2])
                .map(|name| text(name))
                .collect::<Vec<_>>(),
        )
    };
    let of = |name, size, weight, is_monospaced| [num(size), num(weight), flag(is_monospaced), text(name)];
    let font = |size, weight, is_monospaced| of("", size, weight, is_monospaced);
    let own = |font: [Vec<u8>; 4], weights, other| list(&[&font[..], &[record(weights), other]].concat());
    let style = |size, weight, is_monospaced| own(font(size, weight, is_monospaced), &[], vec![0]);
    let weights = [
        ("bold", list(&font(28., 700., false))),
        ("light", list(&font(11., 300., true))),
    ];
    let story = [("bold", list(&of("DejaVu Sans Mono", 28., 700., false))), ("light", list(&font(11., 300., false)))];
    let styles = record(&[
        ("story", own(of("DejaVu Serif", 14., 400., false), &story, list(&font(13., 400., false)))),
        ("label", style(size, 700., false)),
        ("code", style(15., 400., true)),
        ("empty", style(0., 0., false)),
        ("body", own(font(16., 500., false), &[], list(&font(13., 400., false)))),
        ("probe", own(font(14., 400., false), &weights, list(&font(15., 600., false)))),
    ]);
    list(&[styles, names(family), names("Host")])
}

fn opened(document: &str, fonts: Vec<u8>) -> Page {
    crate::desktop::fonts::loom_host_on_fonts(changed);
    Page::hosted(document, SIZE, &[], fonts, app)
}

fn wear(page: &mut Page, fonts: Vec<u8>) {
    page.request(&[text("send"), vec![0], list(&[int(10), fonts]), flag(false)]);
}

fn answers(page: &mut Page, font: Vec<u8>) -> Vec<String> {
    page.send(&[
        int(1),
        text("measure"),
        list(&[text("Several words that need more than one line"), font]),
    ]);
    let slot = page
        .slots
        .iter()
        .position(|slot| slot == "answers")
        .unwrap();
    let packet = [
        b"LPS1LPI1".to_vec(),
        list(&[text("read"), int(slot as i64)]),
    ]
    .concat();
    let reply = read(loom_bridge::loom_page_advance(
        page.id,
        packet.as_ptr(),
        packet.len(),
    ));
    let (answers, asked) = (
        Reader(&reply[1..]).values(),
        mem::take(&mut *ASKED.lock().unwrap()),
    );
    assert!(asked.is_empty(), "{asked:?}");
    assert!(loom_bridge::asked_fonts(|_| ()).is_none());
    assert!(
        answers.len() == 9 && answers.iter().all(|answer| answer != "null"),
        "{answers:?}"
    );
    answers
}

#[test]
fn a_page_measures_its_text_on_any_thread_without_the_app() {
    let _guard = exclusive();
    let mut page = opened(DOCUMENT, fonts(21., "Own"));
    let here = answers(&mut page, int(13));
    let there = thread::spawn(move || answers(&mut page, int(13)))
        .join()
        .unwrap();
    assert_eq!(there, here);
}

#[test]
fn a_style_has_the_font_of_the_theme() {
    let _guard = exclusive();
    let mut page = opened(DOCUMENT, fonts(21., "Own"));
    let [label, other, bold, medium, middle] =
        ["label", "other", "bold", "medium", "middle"].map(text);
    let samples = [
        (
            vec![("style", label.clone())],
            vec![("size", num(21.)), ("weight", bold.clone())],
        ),
        (
            vec![("style", label.clone()), ("weight", medium.clone())],
            vec![("size", num(21.)), ("weight", medium.clone())],
        ),
        (
            vec![("style", label.clone()), ("size", int(17))],
            vec![("size", int(17)), ("weight", bold.clone())],
        ),
        (
            vec![
                ("style", label.clone()),
                ("truncation", middle.clone()),
                ("kern", int(2)),
            ],
            vec![
                ("size", num(21.)),
                ("weight", bold.clone()),
                ("truncation", middle),
                ("kern", int(2)),
            ],
        ),
        (
            vec![("style", other), ("weight", medium.clone())],
            vec![("size", int(13)), ("weight", medium.clone())],
        ),
        (
            vec![("style", text("empty"))],
            vec![("size", int(13)), ("weight", text("regular"))],
        ),
        (
            vec![("style", text("code"))],
            vec![
                ("size", int(15)),
                ("weight", text("regular")),
                ("monospaced", flag(true)),
            ],
        ),
        (
            vec![("style", text("code")), ("weight", medium.clone())],
            vec![
                ("size", int(15)),
                ("weight", medium),
                ("monospaced", flag(true)),
            ],
        ),
    ];
    for (styled, exact) in samples {
        assert_eq!(
            answers(&mut page, record(&styled)),
            answers(&mut page, record(&exact))
        );
    }
}

#[test]
fn a_weight_of_a_style_has_the_font_that_the_theme_gives_to_both() {
    let _guard = exclusive();
    let mut page = opened(DOCUMENT, fonts(21., "Own"));
    for (weight, size, (exact_size, exact_weight, is_monospaced)) in [
        (None, None, (14, "regular", false)),
        (Some("bold"), None, (28, "bold", false)),
        (Some("light"), None, (11, "light", true)),
        (Some("medium"), None, (14, "regular", false)),
        (Some("bold"), Some(28), (28, "bold", false)),
        (Some("bold"), Some(14), (14, "regular", false)),
        (Some("bold"), Some(17), (17, "bold", false)),
        (Some("light"), Some(17), (17, "light", false)),
        (None, Some(17), (17, "semibold", false)),
    ] {
        let mut styled = vec![("style", text("probe"))];
        styled.extend(weight.map(|name| ("weight", text(name))));
        styled.extend(size.map(|size| ("size", int(size))));
        let exact = [
            ("size", int(exact_size)),
            ("weight", text(exact_weight)),
            ("monospaced", flag(is_monospaced)),
        ];
        assert_eq!(
            answers(&mut page, record(&styled)),
            answers(&mut page, record(&exact)),
            "{weight:?} {size:?}"
        );
    }
    let plain = |size, weight| vec![("size", int(size)), ("weight", text(weight))];
    for look in [
        ("monospaced", flag(true)),
        ("digits", flag(true)),
        ("design", text("serif")),
        ("design", text("app")),
        ("features", text("tnum")),
        ("name", text("Menlo")),
    ] {
        for (weight, size, exact) in [
            (None, None, plain(15, "semibold")),
            (Some("bold"), None, plain(15, "bold")),
            (Some("bold"), Some(28), plain(28, "bold")),
            (Some("light"), Some(14), plain(14, "light")),
        ] {
            let mut styled = vec![("style", text("probe")), look.clone()];
            styled.extend(weight.map(|name| ("weight", text(name))));
            styled.extend(size.map(|size| ("size", int(size))));
            let exact = [exact, vec![look.clone()]].concat();
            assert_eq!(
                answers(&mut page, record(&styled)),
                answers(&mut page, record(&exact)),
                "{look:?} {weight:?} {size:?}"
            );
        }
    }
    for (style, exact) in [("body", plain(16, "medium")), ("unknown", plain(13, "regular"))] {
        assert_eq!(
            answers(&mut page, record(&[("style", text(style))])),
            answers(&mut page, record(&exact)),
            "{style}"
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
fn only_a_page_that_measured_a_letter_measures_again_when_it_arrives() {
    use crate::desktop::{fonts::tell, text::tests as engine};
    let _guard = exclusive();
    engine::install_bundled();
    let mut pages = ["Hello, жизнь", "Hello, Աա", "Hello"].map(|words| {
        let source = format!("import text\nRect().onChange(of: text.size(\"{words}\", 13)) {{ emit(\"size\") }}");
        let mut page = opened(&source, vec![0]);
        page.frame(0.5);
        page
    });
    let mut arrives = |letter: &str, now| {
        tell(&[letter.to_owned()]);
        pages.each_mut().map(|page| {
            let is_stale = page.observe(&[text("staleText"), list(&[])])[0] != 0;
            if is_stale {
                page.send(&[int(10)]);
            }
            page.frame(now);
            (is_stale, mem::take(&mut page.calls).len())
        })
    };
    assert_eq!(arrives("ก", 1.), [(false, 0); 3]);
    engine::install_with_system_fonts();
    assert_eq!(arrives("Ա", 1.5), [(false, 0), (true, 1), (false, 0)]);
    assert_eq!(arrives("ก", 2.), [(false, 0); 3]);
    let mut late = opened("import text\nText(str(text.size(\"Ա\", 13)))", vec![0]);
    assert_eq!(late.observe(&[text("staleText"), list(&[])])[0], 0);
}

#[test]
fn only_a_whole_letter_that_a_page_measured_makes_it_measure_again() {
    use crate::desktop::fonts::tell;
    let _guard = exclusive();
    let letter = "\u{915}\u{93f}";
    let mut pages = [
        "text.size(\"\u{915} \u{917}\u{93f}\", 13)",
        "text.size(\"\u{915}\u{93f}\", 13)",
        "text.size(\"\u{915}\u{93f}\u{902}\", 13)",
        "text.size([[\"text\": \"a\"], [\"text\": \"\u{915}\u{93f}\", \"weight\": \"bold\"]], 13)",
        "text.measure([[\"text\": \"\u{915}\"], [\"text\": \"\u{93f}\", \"weight\": \"bold\"]], 13)",
        "text.drawingSize([[\"text\": \"\u{915}\u{93f}\"]], 13)",
        "text.ink(\"\u{915}\u{93f}\", 13)",
        "text.font([\"size\": 13, \"name\": \"\u{915}\u{93f}\"])",
    ]
    .map(measuring);
    tell(&[letter.to_owned()]);
    let stale = pages.each_mut().map(is_stale);
    assert_eq!(stale, [false, true, false, true, true, true, true, false]);
    assert_eq!(pages.each_mut().map(is_stale), [false; 8]);
}

#[test]
fn many_letters_and_repeated_arrivals_keep_a_page_that_needs_a_letter_fresh() {
    use crate::desktop::fonts::tell;
    let _guard = exclusive();
    let letters = |first: u32, count: u32| {
        (first..first + count)
            .filter_map(char::from_u32)
            .map(String::from)
            .collect::<Vec<_>>()
    };
    let many = letters(0x4e00, 6000);
    let questions = many.chunks(500).map(|some| format!("text.size(\"{}\", 13)", some.concat()));
    let mut large = measuring(&format!("[{}]", questions.collect::<Vec<_>>().join(", ")));
    let [mut small, mut patient] = ["text.size(\"\u{531}\", 13)"; 2].map(measuring);
    let mut plain = measuring("text.size(\"Hello\", 13)");
    tell(&["\u{531}".to_owned()]);
    assert_eq!([&mut small, &mut patient, &mut plain].map(is_stale), [true, true, false]);
    for _ in 0..3 {
        for some in letters(0xac00, 6000).chunks(500) {
            tell(some);
            assert!(!is_stale(&mut small));
        }
    }
    assert!(is_stale(&mut patient), "it did not ask while its letter could be dropped");
    assert_eq!([&mut patient, &mut plain].map(is_stale), [false; 2]);
    is_stale(&mut large);
    for letter in [&many[0], &many[5999]] {
        tell(&[letter.clone()]);
        assert_eq!([&mut large, &mut small, &mut plain].map(is_stale), [true, false, false]);
    }
    for _ in 0..2 {
        tell(&["\u{531}".to_owned()]);
        assert_eq!([&mut small, &mut plain].map(is_stale), [true, false]);
    }
}

#[test]
fn a_refused_question_does_not_make_a_page_measure_again() {
    use crate::desktop::fonts::tell;
    let _guard = exclusive();
    let letter = "\u{531}";
    let spans = |count| format!("map(range({count}), i => [\"text\": \"{letter}\"])");
    let long = |count| letter.repeat(count);
    let mut pages = [
        (format!("text.lines({}, 13)", spans(513)), false),
        (format!("text.lines({}, 13)", spans(512)), true),
        (format!("text.clusters({}, 13)", spans(513)), false),
        (format!("text.frames({}, 13)", spans(513)), false),
        (format!("text.lines(\"{}\", 13)", long(16_385)), false),
        (format!("text.lines(\"{}\", 13)", long(16_384)), true),
        (format!("text.ink(\"{}\", 13)", long(1025)), false),
        (format!("text.ink(\"{letter}\", 13, 17)"), false),
        (format!("text.ink(\"{letter}\", 13, 16)"), true),
    ]
    .map(|(question, expected)| (measuring(&question), question, expected));
    tell(&[letter.to_owned()]);
    for (page, question, expected) in &mut pages {
        let question = question.chars().take(60).collect::<String>();
        assert_eq!(is_stale(page), *expected, "{question}");
    }
}

fn measuring(question: &str) -> Page {
    let source =
        format!("import text\nRect().onChange(of: {question}) {{ emit(\"size\") }}");
    let mut page = opened(&source, vec![0]);
    page.frame(0.5);
    page
}

fn is_stale(page: &mut Page) -> bool {
    page.observe(&[text("staleText"), list(&[])])[0] != 0
}

#[test]
fn a_page_without_a_theme_has_the_default_fonts() {
    let _guard = exclusive();
    let mut page = opened(DOCUMENT, vec![0]);
    let bold = [
        ("largeTitle", 26, "bold"),
        ("title", 20, "semibold"),
        ("title2", 17, "semibold"),
        ("headline", 15, "semibold"),
    ];
    let regular = [
        ("body", 13),
        ("callout", 12),
        ("subheadline", 12),
        ("caption", 11),
        ("footnote", 10),
    ]
    .map(|(style, size)| (style, size, "regular"));
    for (style, size, weight) in bold.into_iter().chain(regular) {
        assert_eq!(
            answers(&mut page, record(&[("style", text(style))])),
            answers(
                &mut page,
                record(&[("size", int(size)), ("weight", text(weight))])
            ),
            "{style}"
        );
    }
    for design in ["default", "app"] {
        assert_eq!(families(&mut page, "black", design), [".SystemUIFont"]);
    }
}

#[test]
fn rendered_spans_use_the_style_of_the_open_page_as_its_theme_changes() {
    let _guard = exclusive();
    let document = r#"
        import text
        state answers = []
        on measure(spans) {
            answers = [text.measure(spans, ["size": 13, "rendered": true]), text.drawingSize(spans, 13)]
        }
        Rect()
    "#;
    let mut page = opened(document, fonts(40., "Own"));
    let measure = |page: &mut Page, span| {
        page.send(&[int(1), text("measure"), list(&[list(&[span])])]);
        let reply = page.value("answers");
        let answers = Reader(&reply[1..]).values();
        assert_eq!(answers.len(), 2);
        assert!(answers.iter().all(|answer| answer != "null"));
        answers
    };
    let styled = || record(&[("text", text("mmmm")), ("style", text("label"))]);
    let exact = |size| {
        record(&[("text", text("mmmm")), ("size", int(size)), ("weight", text("bold"))])
    };
    let first = measure(&mut page, styled());
    assert_eq!(first, measure(&mut page, exact(40)));
    wear(&mut page, fonts(21., "Own"));
    let changed = measure(&mut page, styled());
    assert_eq!(changed, measure(&mut page, exact(21)));
    assert!(first.iter().zip(changed).all(|(a, b)| *a != b));
    for (name, weight, size, mono) in [
        ("probe", "bold", 28, false),
        ("code", "regular", 15, true),
        ("title", "semibold", 20, false),
        ("unknown", "regular", 13, false),
    ] {
        let span = record(&[
            ("text", text("mmmm")),
            ("style", text(name)),
            ("weight", text(weight)),
        ]);
        let explicit = record(&[
            ("text", text("mmmm")),
            ("size", int(size)),
            ("weight", text(weight)),
            ("mono", flag(mono)),
        ]);
        assert_eq!(measure(&mut page, span), measure(&mut page, explicit), "{name}");
    }
    assert!(ASKED.lock().unwrap().is_empty());
}

#[test]
fn an_open_page_measures_again_when_its_fonts_change() {
    let _guard = exclusive();
    let document = r#"
        import text
        Rect().onChange(of: text.size("Title", ["style": "label"])) { emit("size", newValue == text.size("Title", ["size": 40, "weight": "bold"])) }
    "#;
    let mut page = opened(document, fonts(21., "Own"));
    for (now, size, calls) in [
        (0.5, 21., &[][..]),
        (1., 40., &["size true"]),
        (1.5, 40., &[]),
        (2., 21., &["size false"]),
    ] {
        wear(&mut page, fonts(size, "Own"));
        page.frame(now);
        assert_eq!(mem::take(&mut page.calls), calls, "{now}");
    }
    assert!(ASKED.lock().unwrap().is_empty());
}

fn families(page: &mut Page, weight: &str, design: &str) -> Vec<String> {
    let clusters = answers(
        page,
        record(&[
            ("size", int(13)),
            ("weight", text(weight)),
            ("design", text(design)),
        ]),
    )
    .swap_remove(4);
    let mut found = clusters
        .split("font=")
        .skip(1)
        .map(|name| name.split(' ').next().unwrap().to_owned())
        .collect::<Vec<_>>();
    found.dedup();
    found
}

#[test]
fn a_text_has_the_family_of_its_page() {
    let _guard = exclusive();
    let mut page = opened(DOCUMENT, fonts(21., "Own"));
    for (weight, design, family) in [
        ("heavy", "default", "Own"),
        ("heavy", "app", "Host"),
        ("bold", "default", ".SystemUIFont"),
    ] {
        assert_eq!(families(&mut page, weight, design), [family]);
    }
    wear(&mut page, fonts(21., "New"));
    assert_eq!(families(&mut page, "black", "default"), ["New"]);
    wear(&mut page, vec![0]);
    assert_eq!(families(&mut page, "black", "default"), [".SystemUIFont"]);
}

#[cfg(target_os = "linux")]
#[test]
fn a_named_style_and_its_weights_are_measured_in_their_own_families() {
    let _guard = exclusive();
    let mut page = opened(DOCUMENT, fonts(21., "Own"));
    let plain = |size, weight| vec![("size", int(size)), ("weight", text(weight))];
    let with = |mut font: Vec<(&'static str, Vec<u8>)>, name, value| {
        font.push((name, value));
        font
    };
    let serif = |size, weight| with(plain(size, weight), "design", text("serif"));
    let code = |size, weight| with(plain(size, weight), "monospaced", flag(true));
    let story = || vec![("style", text("story"))];
    let weighted = |weight| with(story(), "weight", text(weight));
    for (styled, exact, default) in [
        (story(), serif(14, "regular"), plain(14, "regular")),
        (weighted("medium"), serif(14, "regular"), plain(14, "regular")),
        (weighted("bold"), code(28, "bold"), plain(28, "bold")),
        (weighted("light"), plain(11, "light"), serif(11, "light")),
        (with(story(), "size", int(17)), plain(17, "regular"), serif(17, "regular")),
        (with(story(), "monospaced", flag(true)), code(13, "regular"), serif(13, "regular")),
    ] {
        let measured = answers(&mut page, record(&styled));
        assert_eq!(measured, answers(&mut page, record(&exact)));
        assert_ne!(measured, answers(&mut page, record(&default)));
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_span_with_a_named_style_has_the_family_of_that_style() {
    let _guard = exclusive();
    let document = r#"
        import text
        state answers = []
        on measure(spans) { answers = [text.measure(spans, ["size": 14, "rendered": true])] }
        Rect()
    "#;
    let mut page = opened(document, fonts(21., "Own"));
    let mut measure = |fields: &[(&str, Vec<u8>)]| {
        let span = record(&[&[("text", text("Several"))], fields].concat());
        page.send(&[int(1), text("measure"), list(&[list(&[span])])]);
        Reader(&page.value("answers")[1..]).values().remove(0)
    };
    let story = ("style", text("story"));
    let regular = measure(&[story.clone()]);
    assert_eq!(regular, measure(&[("name", text("DejaVu Serif"))]));
    assert_ne!(regular, measure(&[("size", int(14))]));
    let bold = [("size", int(28)), ("weight", text("bold")), ("mono", flag(true))];
    assert_eq!(measure(&[story, ("weight", text("bold"))]), measure(&bold));
}

#[cfg(target_os = "linux")]
#[test]
fn a_bold_monospaced_style_of_the_app_keeps_its_own_size() {
    let _guard = exclusive();
    let font = |size, weight: f64| [num(size), num(weight), flag(false), text("")];
    let own = list(&[&font(14., 400.)[..], &[record(&[]), list(&font(14., 400.))]].concat());
    let table = list(&[record(&[("own", own)]), list(&[]), list(&[])]);
    let document = "import text\nstate answers = []\non measure(font) { answers = text.size(\"Title\", font) }\nRect()";
    let mut page = opened(document, table);
    let asked = [("style", text("own")), ("weight", text("bold")), ("monospaced", flag(true))];
    page.send(&[int(1), text("measure"), list(&[record(&asked)])]);
    let size = Reader(&page.value("answers")[1..]).values();
    assert_eq!(size[0], "42.1435546875");
}
