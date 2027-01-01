use loom_motion::modal::order::{Member, Order, order};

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
fn the_last_blocking_modal_of_the_window_is_on_top() {
    let passive = Member { blocks: false, ..SHEET };
    let closing = Member { closing: true, ..SHEET };
    assert_eq!(asked([SHEET, SHEET, ELSEWHERE]).top, 1);
    assert_eq!(asked([SHEET, passive, ELSEWHERE]).top, 0);
    assert_eq!(asked([SHEET, closing, ELSEWHERE]).top, 0);
    assert_eq!(asked([ELSEWHERE, passive, closing]).top, -1);
    assert_eq!(asked([]), Order::NONE);
}

#[test]
fn a_modal_in_an_overlay_is_on_top_of_the_window_it_covers() {
    let covering = Member { here: false, ..SHEET };
    assert_eq!(asked([SHEET, covering]).top, 1);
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

#[test]
fn the_stack_is_read_and_marked_in_place() {
    let sheet = Member { here: true, shown: true, blocks: true, attached: true, alpha: 0.6, ..Member::default() };
    let mut members = [sheet, Member { blur: true, sets_blur: true, alpha: 0., ..sheet }, sheet];
    let answer = order(&mut members, 2, false);
    assert_eq!(answer, Order { top: 2, blur: 1, dimmed: 0 });
    assert_eq!(members.map(|member| member.sets_blur), [false, true, false]);
    assert_eq!(order(&mut [], 2, false), Order::NONE);
}
