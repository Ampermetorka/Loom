use super::super::test_page::{flag, int, list, num, open, table, text};
use super::{
    desktop_steps::drawn_words,
    desktop_text::{drawn_texts, family, monospaced},
};
use crate::desktop::media::tests::exclusive;

const SYSTEM: &str = ".SystemUIFont";

struct Page {
    id: u64,
}

impl Drop for Page {
    fn drop(&mut self) {
        loom_bridge::loom_bridge_free(self.id);
    }
}

impl Page {
    fn request(&self, command: &[Vec<u8>]) {
        let packet = [b"LPS1LPI1".to_vec(), list(command)].concat();
        let reply = loom_bridge::loom_page_advance(self.id, packet.as_ptr(), packet.len());
        assert_eq!((reply.state, reply.reason), (0, 0));
        assert!(loom_bridge::loom_bridge_free(reply.id));
    }

    fn wear(&self, fonts: Vec<u8>) {
        self.request(&[text("send"), vec![0], list(&[int(10), fonts]), flag(false)]);
    }

    fn frame(&self, time: f64) {
        let surface = list(&[
            int(300),
            int(200),
            num(time),
            int(1),
            int(1),
            int(4096 | 16),
            vec![0],
            int(1),
        ]);
        self.request(&[text("render"), surface, list(&[])]);
    }
}

fn shown(source: &str, fonts: Vec<u8>) -> Page {
    extern "C" fn measure(_: u64, kind: u32, request: u64, _: usize) {
        if matches!(kind, 0 | 22) {
            let packet = [b"LPI1".to_vec(), list(&[num(180.), num(30.)])].concat();
            assert!(loom_bridge::loom_page_answer(
                request,
                packet.as_ptr(),
                packet.len()
            ));
        }
    }
    let (id, _) = open(source, &[], fonts, measure);
    let page = Page { id };
    page.frame(0.5);
    page
}

#[test]
fn page_styles_follow_host_metrics_when_supplied() {
    let _guard = exclusive();
    let sizes = |page: &Page| {
        drawn_texts(page.id)
            .0
            .into_iter()
            .map(|(_, size, weight, _)| (size, weight))
            .collect::<Vec<_>>()
    };
    let source = r#"VStack { Text("a").font("largeTitle"); Text("b").font("custom") }"#;
    let page = shown(
        source,
        table(
            &[
                ("largeTitle", 18., 600., "", false, ""),
                ("custom", 18., 600., "", false, ""),
            ],
            &[],
            [[""; 9]; 2],
        ),
    );
    assert_eq!(sizes(&page), [(18., 600.); 2]);
    page.wear(vec![0]);
    page.frame(1.);
    assert_eq!(sizes(&page), [(26., 700.), (13., 400.)]);
    page.wear(table(&[("", 13., 400., "", false, "")], &[], [[""; 9]; 2]));
    page.frame(1.5);
    assert_eq!(sizes(&page), [(13., 400.); 2]);
    let run = r#"Text(spans: [["text": "a", "style": "body"], ["text": "b", "style": "title"]]).font(size: 18)"#;
    let page = shown(
        run,
        table(&[("", 13., 400., "", false, "")], &[], [[""; 9]; 2]),
    );
    assert_eq!(sizes(&page), [(18., 400.); 2]);
    page.wear(vec![0]);
    page.frame(1.);
    assert_eq!(sizes(&page), [(13., 400.), (20., 600.)]);
}

pub(crate) const WORDS: &str = r#"
        VStack {
            Text("plain")
            Text("semibold").font(weight: "semibold")
            Text("app").font(design: "app")
            Text("serif").font(design: "serif")
            Text("mono").monospaced()
            Text(spans: [["text": "one "], ["text": "two ", "weight": "semibold"], ["text": "own ", "name": "Own"], ["text": "code", "mono": true]])
        }
    "#;

pub(crate) fn named() -> Vec<u8> {
    let weights = [
        "Own-Regular",
        "Own-Regular",
        "Own-Regular",
        "Own-Regular",
        "Own-SemiBold",
        "Own-SemiBold",
        "Own-SemiBold",
        "Own-SemiBold",
        "Own-SemiBold",
    ];
    table(&[], &[], [weights, ["Host"; 9]])
}

#[test]
fn words_take_the_family_that_the_host_names_for_their_weight() {
    let _guard = exclusive();
    crate::desktop::text::tests::install_bundled();
    let serif = family(Some("serif"), 400.);
    let mono = monospaced();
    let read = |fonts| {
        let (faces, widths) = drawn_texts(shown(WORDS, fonts).id);
        (
            faces
                .into_iter()
                .map(|(family, ..)| family)
                .collect::<Vec<_>>(),
            widths,
        )
    };
    let (system, plain) = read(vec![0]);
    assert_eq!(
        system,
        [
            SYSTEM, SYSTEM, SYSTEM, serif, mono, SYSTEM, SYSTEM, "Own", mono
        ]
    );
    let expected = [
        "Own-Regular",
        "Own-SemiBold",
        "Host",
        serif,
        mono,
        "Own-Regular",
        "Own-SemiBold",
        "Own",
        mono,
    ];
    let (families, missing) = read(named());
    assert_eq!(families, expected);
    assert!(
        plain.len() == 6 && plain.iter().all(|width| *width > 10.),
        "{plain:?}"
    );
    assert_eq!(missing, plain);
}

pub(crate) const SLIDER: &str = r#"StepSlider(value: 1, steps: ["Small", "Medium", "Large"], markers: [11, 15]).frame(width: 200, height: 70)"#;

pub(crate) fn clock(minutes: u32) -> String {
    format!(
        r#"TimePicker(time: ["hours": 22, "minutes": {minutes}]).frame(width: 140, height: 30)"#
    )
}

#[test]
fn the_words_of_a_step_slider_have_the_font_of_the_page_and_a_clock_keeps_the_systems() {
    let _guard = exclusive();
    let both = format!("VStack {{ {SLIDER}; {} }}", clock(30));
    let (words, faces) = drawn_words(shown(&both, table(&[], &[], [["Own"; 9]; 2])).id);
    assert!(
        words.len() == 2 && words[0] == 5 && words[1] > 1,
        "{words:?}"
    );
    let (page, system): (Vec<_>, Vec<_>) =
        faces.into_iter().partition(|(family, _)| *family == "Own");
    assert_eq!(page, [("Own", 400.); 6]);
    assert!(!system.is_empty() && system.iter().all(|(family, _)| *family == SYSTEM));
}
