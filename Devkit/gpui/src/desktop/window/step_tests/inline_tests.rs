use super::*;
use gpui::{BgraImage, ImageFrame, RenderImage};
use std::sync::Arc;

thread_local! {
    static TINTS: Cell<[u8; 2]> = const { Cell::new([0, 0]) };
    static GROUP: Cell<bool> = const { Cell::new(false) };
    static OFFSET: Cell<f32> = const { Cell::new(0.) };
    static FRONT: Cell<Option<Part>> = const { Cell::new(None) };
}

fn image(tint: u8) -> Arc<RenderImage> {
    let pixels = [tint, 20, 50, 180].repeat(16);
    Arc::new(RenderImage::from_frames([ImageFrame {
        image: BgraImage::from_bgra(4, 4, pixels).unwrap(),
        delay: Duration::ZERO,
    }]))
}

extern "C" fn page(w: f32, h: f32, _: f32, _: f64) {
    loom_quad(0., 0., w, h, 0., 0., 0., 0., 0xeff3faff, 0., 0);
    if GROUP.get() {
        assert!(loom_group_begin(0., 0., w, h, true));
    }
    for i in 0..48 {
        block(
            (i % 8) as f32 * 15.,
            (i / 8) as f32 * 15.,
            14.,
            14.,
            0x3487a7aa,
        );
    }
    if GROUP.get() {
        assert!(loom_group_end(1, 0.8));
    }
    for (i, tint) in TINTS.get().into_iter().enumerate() {
        let bounds = rect(12.5 + 60. * i as f32, 32. - OFFSET.get(), 16., 16.);
        stage::inline(i as u64 + 1, media::Draw::whole(bounds, image(tint)));
    }
    if let Some(part) = FRONT.get() {
        show(&part, 0.);
    }
}

fn saved() -> bool {
    SHOWN.with_borrow(|s| s.as_ref().unwrap().scene.keeps_overlays())
}

fn reply(stand: &mut Stand, slot: usize, time: f64) {
    assert!(update_inline(slot as u64 + 1, image(TINTS.get()[slot])));
    stand
        .cx
        .update_window(stand.window, |_, window, cx| settle(window, cx))
        .unwrap();
    stand.pass(time);
}

#[test]
fn repeated_inline_replies_keep_the_page_until_a_still_slot_changes() {
    let _guard = exclusive();
    let cover = Part::Block([18., 36., 30., 30.], 6., 0x33225580);
    let frost = Part::Frost([90., 70., 20., 12.], 2., 1.);
    for (group, front) in [
        (true, None),
        (true, Some(cover)),
        (true, Some(frost)),
        (false, None),
    ] {
        GROUP.set(group);
        FRONT.set(front);
        TINTS.set([0, 0]);
        let mut stand = Stand::of(page, 2.);
        let mut pictures = Vec::new();
        for (i, slot) in [0, 0, 0, 0, 1, 0].into_iter().enumerate() {
            let mut tints = TINTS.get();
            tints[slot] = 20 * (i as u8 + 1);
            TINTS.set(tints);
            let painted = painted_items();
            reply(&mut stand, slot, 10. + (i + 1) as f64 / 30.);
            let kept = saved();
            if (2..4).contains(&i) && group && front.is_none() {
                assert_eq!(painted_items() - painted, 1);
            }
            assert_eq!(kept, group && front.is_none() && (1..4).contains(&i));
            pictures.push((tints, stand.pixels()));
        }
        let count = stand.painted();
        stand.pass(11.);
        assert_eq!(stand.painted(), count);
        drop(stand);
        for (tints, pixels) in pictures {
            TINTS.set(tints);
            assert!(
                Stand::of(page, 2.).pixels() == pixels,
                "colors {tints:?}, grouped {group}, foreground {}",
                front.is_some()
            );
        }
    }
    FRONT.set(None);
    GROUP.set(false);
}

#[test]
fn a_fling_after_inline_replies_moves_both_images_off_the_saved_page() {
    use loom_render::{
        motion::Edges,
        presentation::{FlingCurve, Motion},
    };
    let _guard = exclusive();
    GROUP.set(true);
    TINTS.set([0, 0]);
    let mut stand = Stand::of(page, 2.);
    for i in 1..=3 {
        TINTS.set([i * 20, 0]);
        reply(&mut stand, 0, 10. + f64::from(i) / 30.);
    }
    assert!(saved());
    let last = SHOWN.with_borrow(|s| s.as_ref().unwrap().scene.len() as usize);
    let edges = Edges {
        furthest: 100.,
        length: 90.,
        bounces_at_start: false,
        bounces_at_end: false,
    };
    let motion = Motion::fling(10.1, 0., 190., edges, 2., FlingCurve::Android).unwrap();
    assert!(release_scroll(ScrollBand {
        generation: 9,
        items: last - 2..last,
        viewport: rect(0., 0., 120., 90.),
        prepared: 0. ..=100.,
        origin: 0.,
        motion,
    }));
    TINTS.set([90, 0]);
    reply(&mut stand, 0, 10.14);
    assert!(!saved());
    let sample = motion.sample(10.14);
    assert_eq!(scroll_sample(9), Some(sample));
    let actual = stand.pixels();
    drop(stand);
    OFFSET.set(sample.position as f32);
    assert!(Stand::of(page, 2.).pixels() == actual);
    OFFSET.set(0.);
    GROUP.set(false);
}

#[test]
fn inline_replies_keep_a_finished_host_drawing_with_an_empty_start() {
    extern "C" fn show_once(_: u32, _: f64) -> f64 {
        block(96., 64., 16., 16., 0xff0000ff);
        f64::INFINITY
    }
    extern "C" fn with_host(w: f32, h: f32, scale: f32, time: f64) {
        page(w, h, scale, time);
        loom_part_begin();
        loom_part_end(0., show_once);
    }

    let _guard = exclusive();
    GROUP.set(true);
    FRONT.set(None);
    TINTS.set([0, 0]);
    let mut stand = Stand::of(with_host, 2.);
    let pixel = (144 * 240 + 208) * 4;
    let mut samples = [[0; 4]; 3];
    for (index, tint) in [20, 40, 60].into_iter().enumerate() {
        TINTS.set([tint, 0]);
        reply(&mut stand, 0, 10. + (index + 1) as f64 / 30.);
        samples[index].copy_from_slice(&stand.pixels()[pixel..pixel + 4]);
    }
    assert_eq!(samples, [[0, 0, 255, 255]; 3]);
    assert!(!saved());
    GROUP.set(false);
}

#[test]
fn coalesced_inline_replies_wait_for_a_shown_picture_before_saving() {
    let _guard = exclusive();
    GROUP.set(true);
    FRONT.set(None);
    TINTS.set([0, 0]);
    let mut stand = Stand::of(page, 2.);
    assert!(update_inline(1, image(20)));
    TINTS.set([40, 0]);
    reply(&mut stand, 0, 10.1);
    assert!(!saved());
    TINTS.set([60, 0]);
    reply(&mut stand, 0, 10.2);
    assert!(saved());
    let painted = stand.painted();
    for tick in 1..=60 {
        stand.pass(10.2 + f64::from(tick) / 60.);
    }
    assert_eq!(stand.painted(), painted);
    GROUP.set(false);
}
