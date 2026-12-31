use loom_motion::pages::{PageMetrics, StageGeometry};
use loom_motion::stack::{Change, Command, Departure, Outcome, Plan, Push, Release, Stack, Style};

const EMPTY: u64 = 1;

fn stack(depth: u64) -> Stack {
    let mut stack = Stack::new(EMPTY);
    for screen in 2..=depth {
        stack.apply(Command::Insert(screen, isize::MAX));
    }
    show(&mut stack, depth.max(1));
    stack
}

fn show(stack: &mut Stack, screen: u64) -> u64 {
    let turn = stack.begin(screen);
    stack.commit(turn);
    stack.unlock(turn);
    turn
}

fn push() -> Push {
    Push { animated: true, main: true, ..Push::default() }
}

fn pushed(depth: u64, push: Push) -> (Stack, Outcome) {
    let mut stack = stack(depth);
    let outcome = stack.apply(Command::Push(9, EMPTY, push));
    (stack, outcome)
}

#[test]
fn a_push_keeps_the_stack_unless_it_is_cleared_or_opens_a_primary_screen() {
    assert_eq!(pushed(3, push()).0.screens(), [1, 2, 3, 9]);
    assert_eq!(pushed(3, Push { clears: true, ..push() }).0.screens(), [1, 9]);
    assert_eq!(pushed(3, Push { primary: true, ..push() }).0.screens(), [1, 9]);
    let kept = pushed(2, Push { shows_default: true, immediate: true, ..push() });
    assert_eq!(kept.0.screens(), [1, 2, 9]);
}

#[test]
fn replacing_the_stack_slides_only_when_a_screen_is_left() {
    let style = |depth, push| pushed(depth, push).1.style;
    assert_eq!(style(3, push()), Style::Push);
    assert_eq!(style(3, Push { animated: false, ..push() }), Style::None);
    assert_eq!(style(2, push()), Style::Push);
    assert_eq!(style(2, Push { clears: true, ..push() }), Style::None);
    assert_eq!(style(2, Push { always: true, primary: true, ..push() }), Style::Push);
    assert_eq!(style(3, Push { clears: true, immediate: true, ..push() }), Style::None);
    assert_eq!(style(3, Push { clears: true, immediate: true, main: false, ..push() }), Style::Push);
    assert_eq!(style(3, Push { shows_default: true, ..push() }), Style::Push);
    let empty = Push { clears: true, shows_default: true, always: true, ..push() };
    assert_eq!(style(3, empty), Style::None);
    assert_eq!(style(3, Push { always: false, main: false, ..empty }), Style::Push);
}

#[test]
fn a_requested_style_wins() {
    let requested = |style, push| pushed(3, Push { requested: Some(style), ..push }).1;
    assert_eq!(requested(Style::Pop, Push { animated: false, ..push() }).style, Style::Pop);
    assert_eq!(requested(Style::None, push()).style, Style::None);
    let cleared = pushed(3, Push { requested: Some(Style::None), clears: true, ..push() });
    assert_eq!(cleared.0.screens(), [1, 9]);
}

#[test]
fn a_previous_screen_stays_only_beside_the_new_one() {
    let departed = |kept: bool, animated, left, previous| {
        let mut stack = stack(2);
        stack.apply(Command::Insert(9, isize::MAX));
        let turn = stack.begin(9);
        assert_eq!(stack.depart(turn, animated, left, previous), Departure::Stay);
        stack.commit(turn);
        if !kept {
            stack.apply(Command::Drop(2));
        }
        stack.depart(turn, animated, left, previous)
    };
    assert_eq!(departed(false, true, true, false), Departure::Release);
    assert_eq!(departed(true, true, false, false), Departure::Detach);
    assert_eq!(departed(true, false, true, false), Departure::Detach);
    assert_eq!(departed(true, true, true, true), Departure::Detach);
    assert_eq!(departed(true, true, true, false), Departure::Stay);
}

#[test]
fn the_shown_screen_is_released_after_its_replacement_is_drawn() {
    let release = |style| pushed(3, Push { requested: Some(style), clears: true, ..push() }).1.release;
    assert_eq!(release(Style::None), Release::AfterCommit);
    assert_eq!(release(Style::Push), Release::AfterTransition);
    assert_eq!(release(Style::Pop), Release::AfterTransition);
}

#[test]
fn removing_one_screen() {
    let remove = |depth, screen, up_next| {
        let mut stack = stack(depth);
        let outcome = stack.apply(Command::Remove { screen, empty: EMPTY, up_next });
        (outcome.show, outcome.drop_after, stack.screens().len())
    };
    assert_eq!(remove(3, 7, true), (0, 0, 3));
    assert_eq!(remove(3, EMPTY, true), (0, 0, 3));
    assert_eq!(remove(3, 3, true), (2, 3, 3));
    assert_eq!(remove(3, 3, false), (0, 3, 2));
    assert_eq!(remove(3, 2, true), (0, 2, 2));
    let alone = |up_next| {
        let mut stack = Stack::new(5);
        let outcome = stack.apply(Command::Remove { screen: 5, empty: EMPTY, up_next });
        (outcome.show, stack.screens().to_vec())
    };
    assert_eq!(alone(true), (EMPTY, vec![EMPTY]));
    assert_eq!(alone(false), (0, vec![]));
    let kept = |count| {
        let mut stack = stack(4);
        let outcome = stack.apply(Command::Keep(count));
        (outcome.show, stack.screens().len())
    };
    assert_eq!(kept(3), (3, 3));
    assert_eq!(kept(1), (1, 1));
}

#[test]
fn back_slides_unless_it_reaches_the_empty_screen() {
    let back = |depth, style, animated, main, always, forced| {
        let mut stack = stack(depth);
        let default_empty = EMPTY;
        stack.apply(Command::Back { style, animated, default_empty, main, always, forced }).style
    };
    assert_eq!(back(3, Style::Pop, true, true, false, false), Style::Pop);
    assert_eq!(back(3, Style::Pop, false, true, false, false), Style::None);
    assert_eq!(back(2, Style::Pop, true, true, false, false), Style::None);
    assert_eq!(back(2, Style::Pop, true, false, false, false), Style::Pop);
    assert_eq!(back(2, Style::Push, false, true, false, true), Style::Push);
    assert_eq!(back(2, Style::Pop, false, true, true, false), Style::Pop);
}

#[test]
fn an_older_turn_neither_arrives_nor_unlocks() {
    let mut stack = stack(2);
    let older = stack.begin(3);
    let newer = stack.begin(4);
    stack.commit(newer);
    assert!(!stack.is_current(older));
    stack.unlock(older);
    assert!(stack.locked());
    assert!(stack.is_current(newer));
    stack.unlock(newer);
    assert!(!stack.locked());
}

fn plan(
    width: f64,
    leading: f64,
    exit_x: f64,
    change: Change,
    incoming: PageMetrics,
    outgoing: PageMetrics,
) -> [f64; 4] {
    let stage = StageGeometry { leading, exit_x, ..StageGeometry::new(width) };
    let plan = Plan::new(stage, change, incoming, outgoing);
    [plan.incoming_from, plan.incoming_to, plan.outgoing_from, plan.outgoing_to]
}

#[test]
fn the_plan_of_a_transition_places_both_pages() {
    let push = Change {
        push: true,
        interactive: false,
        attached: true,
        base: 0.4,
        section: None,
        shift: None,
        from: 0.,
        finger: None,
    };
    let pop = Change { push: false, ..push };
    let page = PageMetrics::default();
    let kept = |keep_left| PageMetrics { keep_left, ..page };
    let whole = |change, incoming, outgoing| plan(800., 0., 800., change, incoming, outgoing);
    assert_eq!(whole(push, page, page), [800., 0., 0., -267.]);
    assert_eq!(whole(pop, PageMetrics { inset_left: 4., ..page }, page), [-267., 4., 0., 800.]);
    let swiped = Change { interactive: true, from: 320., finger: Some(-120.), ..pop };
    assert_eq!(whole(swiped, page, page), [-120., 0., 320., 800.]);
    assert_eq!(plan(800., 240., 800., push, page, page)[3], -187.);
    assert_eq!(whole(push, PageMetrics { full_slide: true, ..page }, page)[3], -800.);
    assert_eq!(whole(push, kept(300.), page), [800., 300., 0., 0.]);
    let leaving = Change { from: 300., ..push };
    assert_eq!(plan(800., 0., 1000., leaving, page, kept(300.))[3], 1000.);
    assert_eq!(whole(Change { from: 300., ..pop }, page, kept(300.))[0], 0.);
    assert_eq!(whole(push, kept(800.), page)[1], 0.);
    assert_eq!(whole(push, kept(800.), page)[3], -267.);
    assert_eq!(whole(Change { shift: Some(60.), ..push }, page, page)[3], -60.);
}

#[test]
fn a_section_sets_the_duration_and_inset_slots_scale_it() {
    let change = Change {
        push: true,
        interactive: false,
        attached: false,
        base: 0.4,
        section: None,
        shift: None,
        from: 0.,
        finger: None,
    };
    let stage = StageGeometry { leading: 240., ..StageGeometry::new(800.) };
    let page = PageMetrics::default();
    let scaled = Plan::new(stage, change, page, page);
    assert!((scaled.duration - 0.52).abs() < 1e-9);
    assert!(scaled.parks_first && scaled.fades_incoming);
    let section = Plan::new(stage, Change { section: Some(0.25), ..change }, page, page);
    assert_eq!(section.duration, 0.25);
}

#[test]
fn a_hundred_pages_shown_before_any_transition_ends_all_leave() {
    let mut stack = Stack::new(EMPTY);
    let turns: Vec<u64> = (2..=101)
        .map(|screen| {
            stack.apply(Command::Insert(screen, isize::MAX));
            let turn = stack.begin(screen);
            stack.commit(turn);
            turn
        })
        .collect();
    for &turn in &turns[..99] {
        assert_ne!(stack.depart(turn, true, false, false), Departure::Stay, "turn {turn}");
    }
}
