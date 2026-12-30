use super::{Panels, Presenter, deliver, ignore};
use crate::page::motion_tests::test_document;
use loom_runtime::{
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::{SlotId, Trust},
    page::{Page, Surface},
    session::{Event, Input},
};

struct Host(f64);
impl loom_runtime::access::AccessHost for Host {}
impl TextHost for Host {
    fn text(&mut self, item: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer {
            size: Size {
                width: item.text.encode_utf16().count() as f64 * self.0,
                height: 16.,
            },
            reusable: true,
        }
    }
    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

fn frames(source: &str, check: impl FnOnce(&mut dyn FnMut(&[Event<'_>], u64) -> usize)) {
    let document = test_document(source);
    let mut surface = Surface {
        viewport: Size {
            width: 400.,
            height: 400.,
        },
        ..Surface::default()
    };
    let mut page =
        Page::open_bytes(&document, Trust::App, &[], &[], surface, &mut Host(8.)).unwrap();
    let mut panels = Panels::default();
    let mut rasters = 0;
    check(&mut |events, resources| {
        surface.resources = resources;
        page.step(
            events,
            &[],
            surface,
            &mut Host(if resources < 3 { 8. } else { 9. }),
        )
        .unwrap();
        let card = page.named_instance("card").unwrap();
        let s = page.snapshot().unwrap();
        panels.begin(s.resources);
        panels.texture(&s, card as usize, 1.).unwrap();
        panels.submit(0, ignore);
        assert_eq!(panels.items.len(), 1, "after {rasters} rasters");
        let panel = panels.items.values().next().unwrap();
        if let Some(id) = panel.request {
            let [w, h, _] = panel.at;
            let (w, h) = (w as usize, h as usize);
            let bytes = 4 * w * h;
            assert!(bytes > 0 && bytes <= 64 << 20);
            assert!(deliver(id, w, h, &vec![255; bytes]));
            rasters += 1;
        } else {
            assert!(panel.latest.is_some());
        }
        rasters
    });
}

#[test]
fn still_panels_stop_redrawing_after_their_change_and_redraw_when_contents_arrive() {
    frames(
        r#"
state n = 0
Scene3D(camera: .perspective(fov: 45, position: [0, 2, 8], target: [0, 1, 0])) {
    Panel3D(.texture, width: 3) { Text("count \(n)").padding(8) }.id("card")
}.frame(width: 400, height: 300)
"#,
        |frame| {
            let first = frame(&[], 0);
            assert_eq!(first, 1);
            assert_eq!(frame(&[Event::Set(SlotId(0), Input::Int(1))], 0), first + 1);
            assert_eq!(frame(&[], 0), first + 1);
            assert_eq!(frame(&[], 0), first + 1);
            assert_eq!(frame(&[], 1), first + 2);
            assert_eq!(frame(&[], 1), first + 2);
            assert_eq!(frame(&[], 3), first + 3);
            assert_eq!(frame(&[], 4), first + 3);
            assert_eq!(frame(&[], 4), first + 3);
        },
    );
}

#[test]
fn texture_panels_redraw_only_when_their_views_change() {
    frames(
        r##"
state on = false
state taps = 0
state near = false
Scene3D(camera: .perspective(fov: 45, position: [0, 2, 8], target: [0, 1, 0]), background: "#1d2433") {
    Light(.ambient, intensity: 0.5)
    Mesh(.plane).size([20, 1, 20]).color("#3a4660")
    Mesh(.box).size([1, 1, 1]).position([2.5, 0.5, -1]).id("cube")
    if near { Mesh(.box).size([4, 4, 0.2]).position([-0.5, 1, 3]).id("wall") }
    Panel3D(.texture, width: 3) {
        VStack(spacing: 10) {
            Toggle(isOn: $on).id("switch")
            Button("Tap") { taps += 1 }.id("button")
        }.padding(16).frame(width: 240).background("#ffffff").cornerRadius(14)
    }.position([-0.5, 1.2, 0]).rotation([0, 25, 0]).id("card")
}.frame(width: 400, height: 400)
Text("outside \(taps)")
"##,
        |frame| {
            assert_eq!(frame(&[], 0), 1);
            assert_eq!(frame(&[], 0), 1);
            assert_eq!(frame(&[Event::Set(SlotId(1), Input::Int(5))], 0), 1);
            assert_eq!(frame(&[Event::Set(SlotId(0), Input::Bool(true))], 0), 2);
        },
    );
}

#[test]
fn scenes_without_panels_and_physics_without_bodies_do_no_panel_work() {
    for source in [
        r#"Scene3D(camera: .ortho(size: 8)) { Mesh(.box) }.frame(height: 200)"#,
        "import p2d\nPhysics { Button(\"Go\") { p2d.confetti() } }.frame(width: 300, height: 300)",
        r#"VStack { Text("plain") }"#,
    ] {
        let document = test_document(source);
        let surface = Surface {
            viewport: Size {
                width: 400.,
                height: 400.,
            },
            ..Surface::default()
        };
        let page =
            Page::open_bytes(&document, Trust::App, &[], &[], surface, &mut Host(8.)).unwrap();
        let mut presenter = Presenter::default();
        presenter.files.enabled = true;
        presenter
            .collect(page.snapshot().unwrap(), 1., &mut None)
            .unwrap();
        assert!(presenter.panels.items.is_empty());
        assert_eq!(presenter.panels.pixels, 0);
    }
}
