use super::order::{Member, Order};
use super::{
    Frame, LandingPlace, Point, Rect, Style, loom_modal_end, loom_modal_order, loom_modal_player, loom_modal_redirect,
};

#[test]
fn the_stack_is_read_and_marked_in_place() {
    let sheet = Member { here: true, shown: true, blocks: true, attached: true, alpha: 0.6, ..Member::default() };
    let mut members = [sheet, Member { blur: true, sets_blur: true, alpha: 0., ..sheet }, sheet];
    let answer = loom_modal_order(members.as_mut_ptr(), 3, 2, false);
    assert_eq!(answer, Order { top: 2, blur: 1, dimmed: 0 });
    assert_eq!(members.map(|member| member.sets_blur), [false, true, false]);
    assert_eq!(loom_modal_order(std::ptr::null_mut(), 3, 2, false), Order::NONE);
}

#[test]
fn only_the_animation_in_play_ends_an_opening_and_only_an_opening_is_retargeted() {
    let control = Rect::new(10., 20., 40., 30.);
    let modal = Rect::new(100., 50., 300., 400.);
    let next = Rect::new(110., 70., 280., 360.);
    let mut frames = [Frame::default(); 256];
    let open = |opening, modal: Rect, frames: &mut [Frame]| {
        let style = Style { radius: 18., control_radius: 8., border: 1., alpha: 1., shadow: 0.26, corners: 15, has_control: true };
        let landing =
            LandingPlace { frame: Rect::ZERO, viewport: Rect::ZERO, origin: Point::default(), unit: Point::default(), live: false };
        loom_modal_player(style, control, modal, opening, modal, false, modal.size, Point::default(), landing, false, true, 1.,
                          frames.as_mut_ptr(), frames.len())
    };
    let redirect = |id, to: Rect, frames: &mut [Frame]| {
        loom_modal_redirect(id, to, to.size, 0.1, 1., 0.26, frames.as_mut_ptr(), frames.len())
    };
    assert_ne!(open(true, Rect::ZERO, &mut frames).answer.state, 0);
    let closing = open(false, modal, &mut frames).answer;
    assert_eq!(closing.state, 0);
    assert_eq!(redirect(closing.id, next, &mut frames).count, 0);
    let opened = open(true, modal, &mut frames);
    let (player, first) = (opened.answer.id, opened.track);
    assert!(first.count > 2 && first.duration > 0.);
    assert_eq!((frames[0].rect, frames[first.count - 1].rect, frames[first.count].valid), (control, modal, false));
    let mut short = vec![Frame::default(); first.count - 1];
    let fitted = open(true, modal, &mut short);
    assert_eq!((fitted.track.count, fitted.track.duration), (first.count - 1, first.duration));
    assert_eq!((short[0].rect, short[first.count - 2].rect, short[first.count - 2].fraction), (control, modal, 1.));
    assert_eq!(redirect(player, modal, &mut frames).count, 0);
    let second = redirect(player, next, &mut frames);
    assert!(second.count > 0);
    assert_eq!((frames[0].valid, frames[second.count - 1].valid, frames[second.count].valid), (true, true, false));
    assert_eq!(frames[second.count - 1].rect, next);
    let stale = loom_modal_end(player, first.generation, false);
    assert!(stale.outdated && !stale.restore);
    let ended = loom_modal_end(player, second.generation, false);
    assert!(!ended.outdated && ended.restore && ended.show && ended.remove);
    assert_eq!(redirect(player, modal, &mut frames).count, 0);
    assert!(!loom_modal_end(player, 0, true).restore);
    for id in [closing.id, player, fitted.answer.id] {
        crate::loom_bridge_free(id);
    }
}
