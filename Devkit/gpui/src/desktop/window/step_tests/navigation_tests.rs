use super::*;
use media::frame_pictures as frames;
use crate::desktop::stage::navigation::{self, LoomPageTrack};

thread_local! {
    static ARRIVING_PICTURE: u64 = frames::owner();
    static PAGES: Cell<[u64; 3]> = const { Cell::new([0; 3]) };
    static PUSH: Cell<bool> = const { Cell::new(true) };
    static DARK: Cell<bool> = const { Cell::new(false) };
    static PROGRESS: Cell<f32> = const { Cell::new(0.) };
    static GLASS: Cell<bool> = const { Cell::new(false) };
    static ANIMATED: Cell<bool> = const { Cell::new(false) };
    static CHANGED: Cell<bool> = const { Cell::new(false) };
}

fn page_slide(i: usize, time: f64) -> LoomPageTrack {
    let target = if PUSH.get() { [-40., 0.] } else { [0., 120.] };
    LoomPageTrack { view: i as u64 + 1, layer: i as u64, time, target: target[i], first: i, end: i+1,
        width: 120., height: 90., views: 2, tracks: 2, ..Default::default() }
}

extern "C" fn navigation_frame(_: f32, _: f32, scale: f32, time: f64) {
    STAGED.set(STAGED.get() + 1);
    let root = PAGES.get()[0];
    for i in 0..2 {
        let track = page_slide(i, time);
        let offset = [40., 120.][i] * if PUSH.get() { 1. } else { -1. };
        if !navigation::test_track(track, offset, 0., 1.) { break; }
    }
    if root == 0 {
        for i in 0..2 {
            navigation::mark(1 << i);
            page(i, 0., time);
        }
        return;
    }
    place_pages(scale, time);
}

fn place_pages(scale: f32, time: f64) {
    let [root, a, b] = PAGES.get();
    let tick = [b"LPI0".as_slice(), &time.to_le_bytes()].concat();
    for page in [root, a, b] {
        assert_eq!(loom_bridge::loom_page_advance(page, tick.as_ptr(), tick.len()).state, 0);
    }
    loom_host_page_begin();
    assert!(loom_host_page_child(c"one".into(), a, 0, false));
    assert!(loom_host_page_child(c"two".into(), b, 0, false));
    assert!(loom_host_page_place(root, 120., 90., scale, 0., 0., 1., 1., false, 0, c"".into(), 0., 0., 0, 0, 0, None));
}

fn page(i: usize, x: f32, time: f64) {
    let dark = DARK.get();
    let page = if dark { [0x182534ff, 0x243848ff] } else { [0xe2edfaff, 0xfff7efff] };
    for part in [
        Part::ClipOpen([x, 0., 120., 90.]),
        Part::Block([x, 0., 120., 90.], 0., page[i]),
        Part::Shadow([x+28., 18., 60., 42.], 0x30405060),
        Part::Block([x+28., 18., 60., 42.], 7., if i == 0 && CHANGED.get() { COLORS[0] } else { COLORS[2] }),
        Part::Text(i, [x+30., 40., 1.], 1., 0),
        Part::Frost([x+39., 32., 36., 16.], 5., 0.8),
    ] { show(&part, time); }
    if GLASS.get() { navigation::test_glass(x, dark, 1.); }
    if ANIMATED.get() && i == 0 { wheel(x+48., 70., time, EVERY, &COLORS); }
    loom_clip_pop();
}

fn advance(stand: &mut Stand, time: f64) {
    let before = TEST_TIME.replace(Some(time)).unwrap();
    stand.cx.advance_clock(Duration::from_secs_f64(time - before));
    stand.cx.run_until_parked();
    stand.tick(RequestFrameOptions { bypass_inactive_throttling: true, ..Default::default() });
}

fn open_pages(sources: [&str; 3]) {
    let pages = sources.map(|s| {
        use loom_compiler::{Options, Trust, libraries::Libraries};
        let options = Options { trust: Trust::App, prelude: None, libraries: &Libraries::standard(), resolver: None, source_id: None, lints: false, pixels: false };
        let bytes = loom_compiler::compile(s, &options).unwrap().document.encoded().unwrap();
        let config = tests::page_config(1., 0, &[]);
        let page = loom_bridge::loom_page_open(bytes.as_ptr(), bytes.len(), 2, config.as_ptr(), config.len());
        assert_eq!(page.state, 0, "{s}");
        page.id
    });
    PAGES.set(pages);
}

#[test]
fn a_slow_slide_presents_only_new_pixels_and_still_finishes() {
    let _guard = exclusive();
    extern "C" fn draw(w: f32, h: f32, _: f32, time: f64) {
        STAGED.set(STAGED.get() + 1);
        loom_quad(0., 0., w, h, 0., 0., 0., 0., 0x182534ff, 0., 0);
        if time < 11. {
            let slide = LoomPageTrack { time, first: 1, end: 2, property: 1, views: 2, tracks: 1,
                width: w.into(), height: h.into(), ..Default::default() };
            navigation::test_track(slide, 2., 0., 1.);
            navigation::mark(1);
        }
        loom_quad(24., 12., 70., 50., 0., 0., 0., 0., if CHANGED.get() { COLORS[2] } else { COLORS[0] }, 0., 0);
    }
    let mut stand = stand_for(draw, 2.);
    let start = stand.painted();
    let first = stand.pixels();
    advance(&mut stand, 10.05);
    assert_eq!(stand.painted(), start);
    CHANGED.set(true);
    loom_host_redraw();
    stand.cx.update_window(stand.window, |_, window, cx| settle(window, cx)).unwrap();
    advance(&mut stand, 10.1);
    let mut last = stand.pixels();
    assert!(first != last);
    let before = stand.painted();
    assert_eq!(before, (start.0 + 1, start.1 + 1));
    for tick in 3..=20 {
        advance(&mut stand, 10. + f64::from(tick) / 20.);
        let image = stand.pixels();
        assert_eq!(last != image, tick % 5 == 3);
        assert_eq!(stand.painted(), (before.0, before.1 + (tick + 2) / 5));
        last = image;
    }
    assert_eq!(retained(), (0, 0));
    advance(&mut stand, 11.05);
    assert_eq!(stand.painted().0, before.0 + 1);
    assert!(last == stand.pixels());
}

#[test]
fn a_fading_overlay_leaves_one_final_frame() {
    let _guard = exclusive();
    extern "C" fn draw(w: f32, h: f32, _: f32, time: f64) {
        STAGED.set(STAGED.get() + 1);
        block(0., 0., w, h, if DARK.get() { 0x172130ff } else { 0xf0f7ffff });
        if time < 10.25 {
            let fade = LoomPageTrack { time, first: 1, end: 2, property: 2, views: 2, tracks: 1,
                width: w.into(), height: h.into(), ..Default::default() };
            navigation::test_track(fade, 1., 0., 0.25);
            navigation::mark(1);
            block(26., 4., 84., 60., 0x3873aaff);
        } else if CHANGED.replace(false) {
            redraw_from_host(158);
            panes::loom_host_redraw_window(panes::current(), Default::default(), 140);
            redraw_from_host(140);
        }
    }
    for (dark, changed, removes) in [
        (false, false, false), (true, false, false), (false, true, false), (true, true, false),
        (false, false, true), (true, false, true),
    ] {
        DARK.set(dark);
        let mut stand = stand_for(draw, 2.);
        let before = stand.painted();
        assert_ne!(retained().0, 0);
        let mut image = stand.pixels();
        for tick in 1..=15 {
            advance(&mut stand, 10. + f64::from(tick) / 60.);
            let next = stand.pixels();
            assert!(next != image, "missing fade step {tick}");
            image = next;
        }
        assert_eq!(stand.painted(), (before.0, before.1 + 15));
        DARK.set(dark != changed);
        CHANGED.set(removes);
        for tick in 16..=18 { advance(&mut stand, 10. + f64::from(tick) / 60.); }
        assert_eq!(stand.painted(), (before.0 + 1, before.1 + 15 + u32::from(changed)));
        assert_eq!(retained(), (0, 0));
        let settled = stand.pixels();
        assert_eq!(image != settled, changed);
        stand.repaint();
        assert!(settled == stand.pixels());
    }
}

#[test]
fn a_hosted_fade_keeps_its_layers_until_the_last_frame_or_an_interruption() {
    let _guard = exclusive();
    extern "C" fn draw(_: f32, _: f32, scale: f32, time: f64) {
        STAGED.set(STAGED.get() + 1);
        place_pages(scale, time);
        navigation::test_glass(0., DARK.get(), 1.);
    }
    fn toggle(time: f64, showing: bool) {
        let int = |n: i64| [vec![3], n.to_le_bytes().to_vec()].concat();
        let list = |a: &[Vec<u8>]| [vec![6], (a.len() as u32).to_le_bytes().to_vec(), a.concat()].concat();
        let event = list(&[int(0), int(0), vec![1 + u8::from(showing)]]);
        let now = [vec![4], time.to_le_bytes().to_vec()].concat();
        let command = list(&[b"\x05\x04\0\0\0send".to_vec(), now, event, vec![1]]);
        let packet = [b"LPS1LPI1".to_vec(), command].concat();
        let reply = loom_bridge::loom_page_advance(PAGES.get()[0], packet.as_ptr(), packet.len());
        assert_eq!(reply.state, 0);
        loom_bridge::loom_bridge_free(reply.id);
    }
    let run = |reference: bool, close: u32, layer: &str, animation: &str| {
        let pane = r#"state showing = false
ZStack {
    Media("one").fillWidth().fillHeight()
    LAYER.fillWidth().fillHeight().opacity(showing ? 1 : 0)ANIMATION
}.fillWidth().fillHeight()"#.replace("LAYER", layer).replace("ANIMATION", animation);
        open_pages([&pane, r##"Rect().fill("#125388").fillWidth().fillHeight()"##,
            r##"VStack { for row in range(12) key row { Rect().fill("#f4b020").frame(width: 100, height: 5) } }.fillWidth().fillHeight()"##]);
        let mut stand = stand_for(draw, 1.);
        let mut shots = Vec::new();
        let mut callbacks = 0;
        for tick in 1..=close + 18 {
            let time = 10. + f64::from(tick) / 60.;
            let changes = tick == 20 || tick == close;
            if changes { toggle(time, tick == 20); }
            if changes || reference && tick > 20 {
                stand.cx.update_window(stand.window, |_, window, cx| { loom_host_redraw(); settle(window, cx); }).unwrap();
            }
            let old = stand.painted();
            advance(&mut stand, time);
            if tick >= 20 {
                callbacks += stand.painted().0 - old.0;
                shots.push(stand.pixels());
            }
            if !reference && tick > close + 16 { assert_eq!(stand.painted(), old); }
        }
        assert!(shots[0] != shots[5]);
        assert!(shots.first() == shots.last());
        drop(stand);
        for page in PAGES.take() { assert!(loom_bridge::loom_bridge_free(page)); }
        (shots, callbacks)
    };
    for dark in [false, true] {
        DARK.set(dark);
        let pane = r#"Media("two").playback(nil)"#;
        let stack = r#"VStack(spacing: 0) { Media("two").fillWidth().fillHeight() }"#;
        let ease = r#".animation(duration: 0.2, curve: "easeOut")"#;
        let keys = ".keyframes(opacity: showing ? [0,0.7,1] : [1,0.3,0], duration: 0.24)";
        for (close, layer, animation) in [(36, pane, ease), (36, stack, ease), (27, stack, keys)] {
            let (expected, full) = run(true, close, layer, animation);
            let (actual, calls) = run(false, close, layer, animation);
            assert!(calls < full / 2, "{calls} of {full} host frames");
            for (i, (a, b)) in actual.iter().zip(expected).enumerate() { assert!(a == &b, "frame {i} dark {dark} close {close}"); }
        }
    }
}

#[test]
fn navigation_keeps_hosted_pages() {
    let _guard = exclusive();
    open_pages([
        r##"ZStack(alignment: .topLeading) { for id in ["one", "two"] key id { ZStack { Media(id).frame(width: 120, height: 90) }.frame(width: 120, height: 90).clip() } }.fillWidth().fillHeight()"##,
        r##"ZStack { Rect().fill("#ff0000")
}.fillWidth().fillHeight()"##,
        r##"ZStack { Rect().fill("#007aff")
}.fillWidth().fillHeight()"##,
    ]);
    let mut stand = stand_for(navigation_frame, 1.);
    let before = stand.painted();
    let paints = painted_items();
    assert_eq!(retained().0, 2 * 120 * 90 * 4);
    for i in 1..=90 {
        advance(&mut stand, 10. + f64::from(i)/90.);
        assert_eq!(stand.painted(), (before.0, before.1+i));
        assert_eq!(painted_items(), paints);
        if i < 90 { assert_eq!(retained(), (2 * 120 * 90 * 4, 0)); }
    }
    assert_eq!(retained(), (0, 0));
    drop(stand);
    for page in PAGES.take() { assert!(loom_bridge::loom_bridge_free(page)); }
}

#[test]
fn navigation_slides_on_the_gpu() {
    let _guard = exclusive();
    for (glass, scale) in [(false, 1.), (false, 2.), (true, 2.)] {
        GLASS.set(glass);
        for dark in [false, true] {
            DARK.set(dark);
            for push in [true, false] {
                PUSH.set(push);
                let expected = [0., 0.25, 0.5, 0.75, 1.].map(|t| {
                    PROGRESS.set(if push { t } else { 1. - t });
                    stand_for(reference, scale).pixels()
                });
                let mut stand = stand_for(navigation_frame, scale);
                let before = stand.painted();
                assert_eq!(retained().0, 2 * (120. * 90. * 4. * scale * scale) as u64);
                for (i, pixels) in expected.into_iter().enumerate() {
                    if i > 0 { advance(&mut stand, 10. + i as f64 / 4.); }
                    let got = stand.pixels();
                    let wrong = got.chunks_exact(4).zip(pixels.chunks_exact(4)).filter(|(a, b)| a != b).count();
                    assert_eq!(wrong, 0, "{:?} {:?} {:?} push {push} night {dark} scale {scale} step {i}", &got[..4], &pixels[..4], retained());
                    assert_eq!(stand.painted().0, before.0);
                }
                assert_eq!(retained(), (0, 0));
            }
        }
    }
}

fn retained() -> (u64, usize) {
    SHOWN.with_borrow(|s| s.as_ref().unwrap().scene.layer_stats())
}

extern "C" fn reference(_: f32, _: f32, _: f32, time: f64) {
    let f = PROGRESS.get();
    page(0, -40.*f, time);
    page(1, 120.*(1.-f), time);
}

#[test]
fn a_stationary_column_over_sliding_pages_uses_just_its_painted_bounds() {
    fn column() {
        for i in 0..5 {
            block(4., 4. + i as f32 * 8., 16., 6., COLORS[i % COLORS.len()]);
        }
    }
    extern "C" fn slide(w: f32, h: f32, scale: f32, time: f64) {
        navigation_frame(w, h, scale, time);
        navigation::mark(0);
        column();
    }
    extern "C" fn full(w: f32, h: f32, scale: f32, time: f64) {
        navigation_frame(w, h, scale, time);
        navigation::mark(0);
        assert!(loom_group_begin(0., 0., w, h, true));
        column();
        assert!(loom_group_end(1, 1.));
    }
    let _guard = exclusive();
    for dark in [false, true] {
        DARK.set(dark);
        let mut original = stand_for(full, 2.);
        assert_eq!(retained().0, 3 * 120 * 90 * 4 * 4);
        let expected = [10.25, 10.5, 10.75].map(|time| {
            advance(&mut original, time);
            original.pixels()
        });
        drop(original);
        let mut stand = stand_for(slide, 2.);
        let bytes = (2 * 120 * 90 + 20 * 42) * 4 * 4;
        assert_eq!(retained().0, bytes);
        for (time, pixels) in [10.25, 10.5, 10.75].into_iter().zip(expected) {
            advance(&mut stand, time);
            assert_eq!(retained(), (bytes, 0));
            let got = stand.pixels();
            let wrong = got.chunks_exact(4).zip(pixels.chunks_exact(4)).filter(|(a, b)| a != b).count();
            assert_eq!(wrong, 0, "night {dark} time {time}");
        }
    }
}

#[test]
fn a_slide_between_pixel_boundaries_waits_for_the_next_visible_step() {
    let _guard = exclusive();
    for dark in [false, true] {
        DARK.set(dark);
        let mut stand = stand_for(navigation_frame, 1.);
        let first = stand.pixels();
        let before = stand.painted();
        for time in [10.001, 10.002] {
            advance(&mut stand, time);
            assert_eq!(stand.painted(), before);
            assert!(stand.pixels() == first);
        }
        advance(&mut stand, 10.01);
        assert_eq!(stand.painted(), (before.0, before.1 + 1));
        assert!(stand.pixels() != first);
        advance(&mut stand, 11.);
        assert_eq!(retained(), (0, 0));
    }
}

#[test]
fn a_message_replaces_just_its_layer_at_the_current_offset() {
    let _guard = exclusive();
    PROGRESS.set(0.25);
    CHANGED.set(true);
    let expected = stand_for(reference, 1.).pixels();
    CHANGED.set(false);
    let mut stand = stand_for(navigation_frame, 1.);
    let _ = stand.pixels();
    advance(&mut stand, 10.25);
    assert!(stand.pixels() != expected);
    CHANGED.set(true);
    stand.change(&[]);
    assert_eq!(retained().1, 1);
    assert!(stand.pixels() == expected);
    advance(&mut stand, 10.5);
    assert_eq!(retained().1, 0);
}

#[test]
fn a_playing_part_replaces_just_its_layer() {
    let _guard = exclusive();
    ANIMATED.set(true);
    let mut stand = stand_for(navigation_frame, 1.);
    let before = stand.painted();
    let _ = stand.pixels();
    advance(&mut stand, 10.25);
    assert_eq!(retained(), (3 * 120 * 90 * 4, 1));
    assert_eq!(stand.painted().0, before.0);
}

fn stand_for(draw: extern "C" fn(f32, f32, f32, f64), scale: f32) -> Stand {
    #[cfg(target_os = "macos")]
    return Stand::using(draw, scale, || Ok(Some(Box::new(gpui_renderer_wgpu::WgpuHeadlessRenderer::new()?))));
    #[cfg(not(target_os = "macos"))]
    Stand::of(draw, scale)
}

extern "C" fn layered(width: f32, height: f32, _: f32, time: f64) {
    STAGED.set(STAGED.get() + 1);
    let mut offered = true;
    for (i, first, end, fades, from, to, target) in [
        (0, 1, 2, true, 0., 0.5, 0.),
        (1, 0, 2, false, 120., 0., -120.),
        (2, 2, 3, false, 360., 0., 0.),
    ] {
        let spec = LoomPageTrack { view: i, layer: i, time, first, end, property: if fades { 2 } else { 0 }, target, views: 3, tracks: 3,
            width: width.into(), height: height.into(), ..Default::default() };
        if !navigation::test_track(spec, from, to, 1.) {
            offered = false;
            break;
        }
    }
    block(0., 0., width, height, 0xffffffff);
    for (i, mask) in [2, 3, 4].into_iter().enumerate() {
        if offered { navigation::mark(mask); }
        block(0., 0., width, height, [0x142235ff, 0x000000ff, 0xf6f7f8ff][i]);
        if i != 1 {
            for row in 0..12 {
                let y = row as f32 * 62.;
                show(&Part::Block([8., y+4., 48., 48.], 24., COLORS[row % COLORS.len()]), time);
                show(&Part::Text(row % 4, [64., y+12., 1.], 1., 0), time);
            }
        }
    }
}

#[test]
fn nested_pages_hold_only_moving_textures_and_let_go_at_the_end() {
    let _guard = exclusive();
    let mut stand = stand_for(layered, 3.);
    stand.cx.platform().window(stand.window).unwrap().simulate_resize(size(px(360.), px(800.)));
    stand.repaint();
    let before = stand.painted();
    let paints = painted_items();
    let peak = retained().0;
    assert_eq!(peak, 31_104_000);
    for tick in 1..=90 {
        advance(&mut stand, 10. + f64::from(tick) / 90.);
        assert_eq!(stand.painted(), (before.0, before.1 + tick));
        assert_eq!(painted_items(), paints);
        assert_eq!(retained(), (if tick == 90 { 0 } else { peak }, 0));
    }
    stand.cx.platform().window(stand.window).unwrap().simulate_resize(size(px(720.), px(1600.)));
    TEST_TIME.set(Some(10.));
    stand.repaint();
    assert_eq!(retained(), (0, 0));
    assert!(painted_items() > paints);
}

extern "C" fn dragging(_: f32, _: f32, _: f32, time: f64) {
    STAGED.set(STAGED.get() + 1);
    for i in 0..2 {
        let track = LoomPageTrack { extent: 120., active: i == 1, depth: 3., inverted: true, previous_x: -40.,
            target: [-40., 0.][i], ..page_slide(i, time) };
        assert!(navigation::offer(track));
        navigation::mark(1 << i);
        page(i, 0., time);
    }
}

#[test]
fn the_finger_drives_the_pages_until_lift_without_repainting() {
    let _guard = exclusive();
    for night in [false, true] {
        DARK.set(night);
        let mut stand = stand_for(dragging, 2.);
        let before = stand.painted();
        let paints = painted_items();
        let start = stand.pixels();
        let mut distance = 0.;
        for frame in 1..=90 {
            let delta = if frame <= 65 { 1. } else { -0.75 };
            distance += delta;
            TEST_TIME.set(Some(10. + f64::from(frame)/90.));
            frame_log::system::open(true);
            stand.cx.update_window(stand.window, |_, window, cx| {
                let event = ScrollEvent { position: gpui::point(px(42.), px(48.)), touch_phase: gpui::TouchPhase::Moved,
                    source: gpui::ScrollSource::Touch, delta: ScrollDelta::Pixels(gpui::point(px(delta), px(0.))), ..Default::default() };
                scroll_event(&event, window, cx);
            }).unwrap();
            stand.cx.run_until_parked();
            stand.tick(RequestFrameOptions { bypass_inactive_throttling: true, ..Default::default() });
            assert_eq!(frame_log::system::lines(), ["[S] m=0 a=0 r=0 e=0 p=0 d=0"]);
            frame_log::system::open(false);
            let sample = loom_host_scroll_modifiers();
            assert!(sample.tracked);
            assert_eq!(sample.distance, f64::from(distance));
            assert_eq!(stand.painted(), (before.0, before.1 + frame));
            assert_eq!(painted_items(), paints);
            assert_eq!(retained(), (2 * 240 * 180 * 4, 0));
            if frame == 60 { assert!((sample.velocity - 90.).abs() < 0.001); }
        }
        assert!((loom_host_scroll_modifiers().velocity + 67.5).abs() < 0.001);
        assert!(stand.pixels() != start);
        let stopped = stand.painted();
        for _ in 0..5 { stand.tick(RequestFrameOptions::default()); }
        assert_eq!(stand.painted(), stopped);
    }
}

#[path = "surface_tests.rs"]
mod surface_tests;

#[test]
fn page_updates_wait_for_the_slide_and_reach_the_destination() {
    let _guard = exclusive();
    extern "C" fn sliding(w: f32, h: f32, scale: f32, time: f64) {
        if time < 11. {
            navigation_frame(w, h, scale, time);
            redraw_from_host(73);
            redraw_from_host(108);
        } else {
            STAGED.set(STAGED.get() + 1);
            page(0, 0., time);
        }
    }
    PUSH.set(false);
    GLASS.set(true);
    for dark in [false, true] {
        DARK.set(dark);
        CHANGED.set(false);
        let expected = [0., 0.25, 0.5, 0.75, 1.].map(|t| {
            PROGRESS.set(1. - t);
            stand_for(reference, 2.).pixels()
        });
        CHANGED.set(true);
        let updated = stand_for(reference, 2.).pixels();
        CHANGED.set(false);
        let mut stand = stand_for(sliding, 2.);
        let before = stand.painted();
        let paints = painted_items();
        for (i, pixels) in expected.into_iter().enumerate() {
            if i > 0 {
                CHANGED.set(true);
                stand.cx.update_window(stand.window, |_, window, cx| {
                    for reason in [52, 59, 64, 71, 75, 107, 109] { redraw_from_host(reason); }
                    assert!(panes::loom_host_redraw_window(panes::current(), Default::default(), 58));
                    settle(window, cx);
                }).unwrap();
                advance(&mut stand, 10. + i as f64 / 4.);
            }
            assert_eq!(stand.painted(), (before.0, before.1 + i as u32));
            assert_eq!(painted_items(), paints);
            assert!(stand.pixels() == pixels, "step {i}, night {dark}");
        }
        assert_eq!(retained(), (0, 0));
        advance(&mut stand, 11.02);
        assert_eq!(stand.painted().0, before.0 + 1);
        assert!(stand.pixels() == updated);
    }
}

fn arriving_picture() -> u32 {
    ARRIVING_PICTURE.with(|&owner| {
        frames::begin(owner, true);
        let image = frames::show(owner, 1, "frames:arrive:still", 16, 16, true).0;
        frames::end(owner);
        image.id
    })
}

fn paint_arrival() {
    let id = arriving_picture();
    if id != 0 {
        assert!(loom_image_paint(id, 0., 4., 4., 16., 16., 4., 4., 16., 16., 0., 0., 0., 0., 0, 1., 1., None));
    }
}

#[test]
fn an_arriving_picture_reaches_the_page_when_the_slide_finishes() {
    let _guard = exclusive();
    extern "C" fn draw(w: f32, h: f32, scale: f32, time: f64) {
        if time < 11. {
            navigation_frame(w, h, scale, time);
        } else {
            STAGED.set(STAGED.get() + 1);
            page(1, 0., time);
        }
        paint_arrival();
    }
    PUSH.set(true);
    GLASS.set(true);
    assert_eq!(arriving_picture(), 0);
    frames::answer_frames(1, 30);
    let mut stand = stand_for(draw, 2.);
    let before = stand.painted();
    stand.cx.update_window(stand.window, |_, window, cx| {
        frames::answer_frames(1, 30);
        settle(window, cx);
    }).unwrap();
    assert_ne!(arriving_picture(), 0);
    for i in 1..=4 {
        advance(&mut stand, 10. + f64::from(i) / 4.);
        assert_eq!(stand.painted(), (before.0, before.1 + i));
    }
    let last = stand.pixels();
    advance(&mut stand, 11.02);
    assert_eq!(stand.painted().0, before.0 + 1);
    let arrived = stand.pixels();
    assert!(last != arrived);
    stand.repaint();
    assert!(arrived == stand.pixels());
    ARRIVING_PICTURE.with(|&owner| frames::close(owner));
}

#[test]
fn a_picture_delivery_waits_for_a_pause_in_the_page_drag() {
    let _guard = exclusive();
    extern "C" fn draw(w: f32, h: f32, scale: f32, time: f64) {
        dragging(w, h, scale, time);
        paint_arrival();
    }
    assert_eq!(arriving_picture(), 0);
    frames::answer_frames(1, 30);
    let mut stand = stand_for(draw, 2.);
    let before = stand.painted();
    for tick in 1..=4 {
        stand.cx.update_window(stand.window, |_, window, cx| {
            if tick == 2 {
                frames::answer_frames(1, 30);
                settle(window, cx);
            }
            assert!(drag_page(6., window, cx));
        }).unwrap();
        advance(&mut stand, 10. + f64::from(tick) / 120.);
        assert_eq!(stand.painted(), (before.0, before.1 + tick));
        assert_eq!(loom_host_scroll_modifiers().distance, 6. * f64::from(tick));
    }
    assert_ne!(arriving_picture(), 0);
    let old = stand.pixels();
    advance(&mut stand, 10.05);
    assert_eq!(stand.painted().0, before.0 + 1);
    assert_eq!(loom_host_scroll_modifiers().distance, 24.);
    let arrived = stand.pixels();
    assert!(old != arrived);
    stand.repaint();
    assert!(arrived == stand.pixels());
    ARRIVING_PICTURE.with(|&owner| frames::close(owner));
}

#[test]
fn a_swipe_carries_the_batch_to_the_first_pause() {
    let _guard = exclusive();
    let mut stand = stand_for(dragging, 2.);
    let before = stand.painted();
    let paints = painted_items();
    stand.cx.update_window(stand.window, |_, window, cx| {
        redraw_from_host(52);
        settle(window, cx);
    }).unwrap();
    for tick in 1..=4 {
        stand.cx.update_window(stand.window, |_, window, cx| {
            if tick == 2 {
                assert!(panes::loom_host_redraw_window(panes::current(), Default::default(), 58));
                settle(window, cx);
            }
            assert!(drag_page(4., window, cx));
        }).unwrap();
        advance(&mut stand, 10. + f64::from(tick) / 90.);
        assert_eq!(stand.painted(), (before.0, before.1 + tick));
        assert_eq!(painted_items(), paints);
        assert_eq!(loom_host_scroll_modifiers().distance, 4. * f64::from(tick));
    }
    advance(&mut stand, 10.1);
    assert_eq!(stand.painted().0, before.0 + 1);
    assert_eq!(loom_host_scroll_modifiers().distance, 16.);
    advance(&mut stand, 10.2);
    assert_eq!(stand.painted().0, before.0 + 1);
}

#[test]
fn a_redraw_interrupts_the_slide_even_if_page_updates_are_pending() {
    let _guard = exclusive();
    let mut stand = stand_for(navigation_frame, 1.);
    let before = stand.painted();
    stand.cx.update_window(stand.window, |_, window, cx| {
        redraw_from_host(52);
        settle(window, cx);
        redraw_alone();
        settle(window, cx);
        redraw_from_host(73);
        settle(window, cx);
    }).unwrap();
    advance(&mut stand, 10.25);
    assert_eq!(stand.painted().0, before.0 + 1);
}

#[test]
fn animations_on_a_moving_page_do_not_recapture_the_page() {
    let _guard = exclusive();
    thread_local! {
        static LATE_BORDER: Cell<bool> = const { Cell::new(false) };
        static LATE_FOOTER: Cell<bool> = const { Cell::new(false) };
    }
    extern "C" fn sheets(_: f32, _: f32, scale: f32, time: f64) {
        STAGED.set(STAGED.get() + 1);
        for i in 0..2 {
            if !navigation::test_track(page_slide(i, time), [40., 120.][i], 0., 1.) { break; }
        }
        loom_quad(0., 0., 120., 90., 0., 0., 0., 0., if DARK.get() { 0x122232ff } else { 0xe3edf7ff }, 0., 0);
        for row in 0..15 {
            block(6., 3. + row as f32 * 5., 92., 3., 0x446b8d63);
        }
        let footer = || block(6., 83., 100., 4., 0x446b8d63);
        let border = || loom_quad(0., 0., 120., 90., 0., 0., 0., 0., 0, 1., 0x4582ffff);
        if !LATE_BORDER.get() { border(); }
        if !LATE_FOOTER.get() { footer(); }
        for (i, id) in PAGES.get().into_iter().enumerate() {
            let tick = [b"LPI0".as_slice(), &time.to_le_bytes()].concat();
            assert_eq!(loom_bridge::loom_page_advance(id, tick.as_ptr(), tick.len()).state, 0);
            loom_host_page_begin();
            assert!(loom_host_page_place(id, 200., 100., scale, 4. + i as f32 * 23., 9., 1., 1., false, 0, c"".into(), 0., 0., 0, 0, 0, None));
        }
        if LATE_FOOTER.get() { footer(); }
        if LATE_BORDER.get() { border(); }
        navigation::first_page();
        navigation::test_glass(0., DARK.get(), 1.);
        navigation::mark(2);
        page(1, 0., time);
    }
    PUSH.set(true);
    for dark in [false, true] {
        DARK.set(dark);
        for scale in [2., 1.875] {
            let render = |border, footer| {
                LATE_BORDER.set(border);
                LATE_FOOTER.set(footer);
                PAGES.set([ARC, SMALL_DOTS, SMALL_DOTS].map(|d| (PAGE.open)(d, scale, 0)));
                let mut stand = stand_for(sheets, scale as f32);
                let mut pixels = vec![stand.pixels()];
                advance(&mut stand, 10.03125);
                pixels.push(stand.pixels());
                let before = stand.painted();
                let mut captures = 0;
                let paints = painted_items();
                for tick in 2..=20 {
                    advance(&mut stand, 10. + f64::from(tick) / 32.);
                    captures += SHOWN.with_borrow(|s| s.as_ref().unwrap().scene.captured_bytes());
                    pixels.push(stand.pixels());
                }
                assert_eq!(stand.painted(), (before.0, before.1 + 19));
                let painted = painted_items() - paints;
                drop(stand);
                for id in PAGES.take() { assert!(loom_bridge::loom_bridge_free(id)); }
                (pixels, captures, painted)
            };
            let (expected, full, all_items) = render(true, true);
            for late in [false, true] {
                let (actual, kept, live_items) = render(false, late);
                assert!(kept > 0 && kept * 2 <= full);
                assert!(live_items * 2 < all_items);
                for (tick, (a, b)) in expected.iter().zip(actual).enumerate() {
                    let wrong = a.chunks_exact(4).zip(b.chunks_exact(4)).filter(|(a, b)| a != b).count();
                    assert_eq!(wrong, 0, "night {dark}, scale {scale}, step {tick}");
                }
            }
        }
    }
}

#[test]
fn changing_a_gradient_on_one_page_keeps_the_other_layers() {
    let _guard = exclusive();
    thread_local! { static MIDDLE: Cell<Option<u32>> = const { Cell::new(None) }; }
    extern "C" fn draw(_: f32, _: f32, _: f32, time: f64) {
        STAGED.set(STAGED.get() + 1);
        for i in 0..2 {
            if !navigation::test_track(page_slide(i, time), [40., 120.][i], 0., 1.) { break; }
        }
        for i in 0..2 {
            navigation::mark(1 << i);
            block(0., 0., 120., 90., if DARK.get() { 0x102438ff } else { 0xf6fbffff });
            let mid = if i == 0 { MIDDLE.get() } else { Some(0x5adcd2ff) };
            show(&Part::Gradient([6., 8., 102., 67.], 90., 0xbf4622ff, 0x0055ffff, mid), time);
            navigation::test_glass(0., DARK.get(), 1.);
            show(&Part::Gradient([24., 38., 72., 12.], 0., 0xffffff77, 0x00000077, None), time);
        }
    }
    PUSH.set(true);
    for dark in [false, true] {
        DARK.set(dark);
        let changes = [Some(0x884499ff), Some(0xffee11ff), None];
        let expected = changes.into_iter().enumerate().map(|(i, mid)| {
            MIDDLE.set(mid);
            let mut fresh = stand_for(draw, 2.);
            let _ = fresh.pixels();
            advance(&mut fresh, 10.25 + i as f64 * 0.25);
            fresh.pixels()
        }).collect::<Vec<_>>();
        MIDDLE.set(None);
        let mut stand = stand_for(draw, 2.);
        let _ = stand.pixels();
        let (bytes, count) = retained();
        assert_eq!(count, 4);
        for (i, mid) in changes.into_iter().enumerate() {
            MIDDLE.set(mid);
            stand.cx.update_window(stand.window, |_, window, cx| {
                loom_host_redraw();
                settle(window, cx);
            }).unwrap();
            advance(&mut stand, 10.25 + i as f64 * 0.25);
            assert_eq!(retained(), (bytes, 1));
            let different = stand.pixels().chunks_exact(4).zip(expected[i].chunks_exact(4)).filter(|(a, b)| a != b).count();
            assert_eq!(different, 0, "gradient change {i} dark {dark}");
        }
    }
}

#[test]
fn a_frame_that_is_staged_again_keeps_the_pictures_of_growing_emoji() {
    let _guard = exclusive();
    extern "C" fn draw(_: f32, _: f32, _: f32, time: f64) {
        STAGED.set(STAGED.get() + 1);
        if PUSH.get() { navigation::test_track(page_slide(0, time), 40., 0., 1.); }
        show(&Part::Emoji(PROGRESS.get()), time);
    }
    let kept = [false, true].map(|is_refused| {
        PUSH.set(is_refused);
        PROGRESS.set(0.5);
        let mut stand = stand_for(draw, 1.);
        [0.6, 0.7, 0.8, 0.9].map(|scale| {
            PROGRESS.set(scale);
            let staged = STAGED.get();
            stand.change(&[]);
            assert_eq!(STAGED.get() - staged, 1 + u32::from(is_refused));
            text::kept_emoji()
        })
    });
    assert_eq!(kept, [[0, 14, 14, 14]; 2]);
}
