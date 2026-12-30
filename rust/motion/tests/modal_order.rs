use loom_motion::modal::order::{Choice, Member, Order, Overlay, Request, order, overlay};

const SHEET: Member = Member {
    here: true,
    shown: true,
    closing: false,
    blocks: true,
    attached: true,
    full: false,
    blur: false,
    sets_blur: false,
    alpha: 0.6,
};
const ELSEWHERE: Member = Member { here: false, shown: false, ..SHEET };
const BLUR: Member = Member { blur: true, attached: false, alpha: 0., ..SHEET };

fn asked<const N: usize>(mut members: [Member; N]) -> Order {
    order(&mut members, -1, false)
}

fn dimmed<const N: usize>(mut members: [Member; N], changing: isize, closing: bool) -> isize {
    order(&mut members, changing, closing).dimmed
}

fn blurs<const N: usize>(mut members: [Member; N], changing: isize, closing: bool) -> Vec<(usize, bool)> {
    let last = order(&mut members, changing, closing).blur;
    let set = members.iter().enumerate().filter(|(_, member)| member.sets_blur);
    set.map(|(index, _)| (index, index as isize == last)).collect()
}

#[test]
fn keys_go_to_the_last_blocking_modal_of_the_window() {
    let passive = Member { blocks: false, ..SHEET };
    let closing = Member { closing: true, ..SHEET };
    assert_eq!(asked([SHEET, SHEET, ELSEWHERE]).keys, 1);
    assert_eq!(asked([SHEET, passive, ELSEWHERE]).keys, 0);
    assert_eq!(asked([SHEET, closing, ELSEWHERE]).keys, 0);
    assert_eq!(asked([ELSEWHERE, passive, closing]).keys, -1);
    assert_eq!(asked([]), Order::NONE);
}

#[test]
fn a_modal_in_an_overlay_is_on_top_of_the_window_it_covers_without_its_keys() {
    let covering = Member { here: false, ..SHEET };
    let answer = asked([SHEET, covering]);
    assert_eq!((answer.keys, answer.top), (0, 1));
    let passive = Member { blocks: false, ..covering };
    let closing = Member { closing: true, ..covering };
    assert_eq!(asked([SHEET, passive]).top, 0);
    assert_eq!(asked([passive, closing, ELSEWHERE]).top, -1);
}

#[test]
fn only_the_last_blur_of_the_window_is_shown() {
    let elsewhere = Member { here: false, ..BLUR };
    assert_eq!(blurs([BLUR, elsewhere, BLUR], 2, false), [(0, false), (2, true)]);
    assert_eq!(blurs([BLUR, elsewhere, BLUR], 2, true), [(0, true)]);
    assert_eq!(blurs([SHEET, BLUR, SHEET, BLUR], 2, false), [(1, false), (3, true)]);
    assert_eq!(blurs([SHEET, BLUR, BLUR, SHEET], 3, true), [(1, false), (2, true)]);
    assert_eq!(blurs([BLUR], -1, true), [(0, true)]);
    assert_eq!(dimmed([BLUR, BLUR], 1, true), -1);
}

#[test]
fn the_next_dimmed_modal_of_the_window_takes_the_dim_over() {
    let clear = Member { alpha: 0., ..SHEET };
    let solid = Member { alpha: 1., ..SHEET };
    for closing in [false, true] {
        assert_eq!(dimmed([SHEET, ELSEWHERE, SHEET], 2, closing), 0);
        assert_eq!(dimmed([SHEET, SHEET, SHEET], 2, closing), 1);
        assert_eq!(dimmed([SHEET, SHEET], 0, closing), -1);
        assert_eq!(dimmed([SHEET, SHEET], -1, closing), -1);
        assert_eq!(dimmed([ELSEWHERE, SHEET], 1, closing), -1);
        assert_eq!(dimmed([SHEET, BLUR, SHEET, BLUR], 2, closing), 0);
        assert_eq!(dimmed([SHEET, solid, clear, SHEET], 3, closing), 0);
        for upper in [clear, solid, Member { full: true, ..SHEET }, Member { blur: true, ..SHEET }] {
            assert_eq!(dimmed([SHEET, upper], 1, closing), -1);
        }
    }
}

#[test]
fn a_modal_that_is_detached_full_or_closing_keeps_its_dim() {
    let detached = Member { attached: false, ..SHEET };
    let full = Member { full: true, ..SHEET };
    let closing = Member { closing: true, ..SHEET };
    for below in [detached, full, closing] {
        assert_eq!(dimmed([below, SHEET], 1, false), -1);
        assert_eq!(dimmed([SHEET, below, SHEET], 2, true), 0);
    }
    assert_eq!(dimmed([SHEET, closing], 1, true), 0);
}

const MAIN: u64 = 1;
const A: u64 = 2;
const B: u64 = 3;
const OVER_A: Overlay = Overlay { window: 12, main: MAIN, source: A };
const OVER_B: Overlay = Overlay { window: 13, main: MAIN, source: B };
const CREATES: Choice = Choice { existing: -1, creates: true };

fn existing(index: isize) -> Choice {
    Choice { existing: index, creates: false }
}

fn child(window: u64, visible: bool) -> Request {
    Request { window, parent: MAIN, visible, ..Request::default() }
}

fn main_window(key: u64, key_parent: u64, visible: bool) -> Request {
    Request { window: MAIN, key, key_parent, visible, ..Request::default() }
}

#[test]
fn an_overlay_and_a_child_come_before_the_key_window() {
    assert_eq!(overlay(&[], child(A, true)), CREATES);
    assert_eq!(overlay(&[OVER_A], child(A, false)), existing(0));
    assert_eq!(overlay(&[OVER_A], main_window(0, 0, false)), existing(0));
    assert_eq!(overlay(&[OVER_A], Request { window: 12, ..Request::default() }), existing(0));
}

#[test]
fn only_a_visible_key_child_starts_an_overlay_from_the_main_window() {
    assert_eq!(overlay(&[], main_window(0, 0, false)), Choice::NONE);
    assert_eq!(overlay(&[], main_window(A, 9, true)), Choice::NONE);
    assert_eq!(overlay(&[], main_window(A, 0, true)), Choice::NONE);
    assert_eq!(overlay(&[], main_window(A, MAIN, false)), Choice::NONE);
    assert_eq!(overlay(&[], main_window(A, MAIN, true)), CREATES);
    assert_eq!(overlay(&[OVER_A], main_window(B, 9, true)), existing(0));
}

#[test]
fn the_first_overlay_of_the_main_window_is_used_until_another_child_asks() {
    assert_eq!(overlay(&[OVER_A], child(B, true)), CREATES);
    let both = [OVER_A, OVER_B];
    assert_eq!(overlay(&both, main_window(0, 0, false)), existing(0));
    assert_eq!(overlay(&both, main_window(B, MAIN, false)), Choice::NONE);
    assert_eq!(overlay(&both, Request { window: 13, ..Request::default() }), existing(1));
}

#[test]
fn every_child_window_keeps_its_own_overlay() {
    let both = [OVER_A, OVER_B];
    assert_eq!(overlay(&both, child(A, true)), existing(0));
    assert_eq!(overlay(&both, child(B, true)), existing(1));
    assert_eq!(overlay(&both, main_window(B, MAIN, true)), existing(1));
    let released = [Overlay { source: 0, ..OVER_A }, OVER_B];
    assert_eq!(overlay(&released, child(A, true)), CREATES);
}
