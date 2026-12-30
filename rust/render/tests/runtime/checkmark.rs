use super::{Lines, drawing_document};
use loom_render::{
    geometry::Affine,
    list::Picture,
    page_images::{ImageAsset, PageImages},
};
use loom_runtime::{
    layout::box_model::Size,
    model::{SlotId, Trust},
    page::{Page, Scroll, Surface},
    session::{Event, Input},
};

const TOGGLE: &str = r#"state on = false
ZStack { Image("box").checkmark("tick").selected(on).frame(width: 20, height: 20) }"#;

fn stage(source: &str) -> impl FnMut(f64, &[Event<'_>], &[Scroll]) -> (Vec<Picture>, bool) {
    let surface = Surface { viewport: Size { width: 200., height: 100. }, renders_frames: true, ..Surface::default() };
    let mut page = Page::open_owned(&drawing_document(source), Trust::App, &[], &[], surface, &mut Lines).unwrap();
    page.set_scene_only(true);
    let mut images = PageImages::default();
    move |now, events, scrolls| {
        if !scrolls.is_empty() { page.reveal_focus_next(); }
        let snapshot = page.step(events, scrolls, Surface { now, ..surface }, &mut Lines).unwrap();
        images.prepare(&snapshot, Affine::IDENTITY, |request| {
            let frame = request.shape.frame;
            let size = Size { width: frame.width, height: frame.height };
            let handle = u32::from(request.name == "tick");
            Ok(Some(ImageAsset { handle, size, tint: None, time: 0., grows: 1., viewport: None }))
        }).unwrap();
        let marks = images.placed_pictures().flatten().filter(|p| p.handle == 1).copied().collect();
        (marks, page.motion_schedule() != (false, f64::INFINITY))
    }
}

fn selected(on: bool) -> Event<'static> {
    Event::Set(SlotId(0), Input::Bool(on))
}

#[test]
fn the_checkmark_grows_and_fades_around_the_center() {
    let mut paint = stage(TOGGLE);
    let (off, wakes) = paint(0., &[], &[]);
    assert!(off.is_empty() && !wakes);
    assert!(paint(1., &[selected(true)], &[]).0.is_empty());
    let (growing, grows) = paint(1.04, &[], &[]);
    let (late, fades) = paint(1.1, &[], &[]);
    let (on, wakes) = paint(1.31, &[], &[]);
    let (mark, wide) = (growing[0], late[0]);
    assert!(grows && fades);
    assert!(mark.opacity > 0.2 && mark.opacity < wide.opacity && wide.opacity < 1.);
    assert!(mark.image.width > 4. && mark.image.width < 20. && wide.image.width > 20.);
    assert!((mark.image.x + mark.image.width / 2. - 100.).abs() <= 1e-6);
    assert!((mark.image.y + mark.image.height / 2. - 50.).abs() <= 1e-6);
    assert!(!wakes);
    assert_eq!(on[0].opacity, 1.);
    assert!((on[0].image.width - 20.).abs() <= 1e-6);
    assert!((paint(2., &[selected(false)], &[]).0[0].image.width - 20.).abs() <= 1e-6);
    assert!(paint(2.1, &[], &[]).0[0].image.width < 10.);
    let (gone, wakes) = paint(2.21, &[], &[]);
    assert!(gone.is_empty() && !wakes);
}

#[test]
fn another_click_continues_from_the_shown_checkmark() {
    let mut paint = stage(TOGGLE);
    paint(0., &[], &[]);
    paint(1., &[selected(true)], &[]);
    let before = paint(1.05, &[], &[]).0[0];
    let after = paint(1.05, &[selected(false)], &[]).0[0];
    let later = paint(1.1, &[], &[]).0[0];
    assert!((after.opacity - before.opacity).abs() <= 1e-6);
    assert!((after.image.width - before.image.width).abs() <= 1e-6);
    assert!(later.opacity < before.opacity && later.image.width < before.image.width);
}

#[test]
fn a_checkmark_that_was_not_shown_does_not_animate() {
    let mut hidden = stage(r#"state on = false
state away = false
ZStack { Image("box").checkmark("tick").selected(on).hidden(away).frame(width: 20, height: 20) }"#);
    let away = |value| Event::Set(SlotId(1), Input::Bool(value));
    hidden(0., &[], &[]);
    assert!(!hidden(1., &[away(true), selected(true)], &[]).1);
    let (shown, wakes) = hidden(2., &[away(false)], &[]);
    assert_eq!(shown[0].opacity, 1.);
    assert!(!wakes);

    let mut first = stage(r#"ZStack { Image("box").checkmark("tick").selected(true).frame(width: 20, height: 20) }"#);
    let (on, wakes) = first(0., &[], &[]);
    assert_eq!(on[0].opacity, 1.);
    assert!(!wakes);

    let mut rows = stage(r#"ScrollView { List { for i in range(60) { HStack { Image("box").checkmark("tick").selected(i > 30).frame(width: 20, height: 20) }.frame(height: 20).fillWidth() } } }.fillWidth().fillHeight()"#);
    assert!(rows(0., &[], &[]).0.is_empty());
    let (scrolled, wakes) = rows(0.02, &[], &[Scroll { instance: 0, distance: 900. }]);
    assert!(!scrolled.is_empty());
    assert!(scrolled.iter().all(|mark| mark.opacity == 1.));
    assert!(!wakes);
}
