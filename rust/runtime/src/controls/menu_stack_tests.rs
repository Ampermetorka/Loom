use super::*;
use crate::controls::menu::AsciiMenuText;

fn row(title: &str, flags: u8) -> Row {
    Row {
        title: title.into(),
        searchable: title.into(),
        flags,
        ..Default::default()
    }
}

fn open(levels: &[(Vec<Row>, Option<usize>)]) -> MenuStack {
    let mut stack = MenuStack::new(true);
    for (i, (rows, parent)) in levels.iter().enumerate() {
        stack.rows(i, rows.clone(), *parent, None, false);
    }
    stack
}

fn two() -> MenuStack {
    open(&[
        (
            vec![row("Move", ENABLED | SUBMENU), row("Copy", ENABLED)],
            None,
        ),
        (vec![row("Work", ENABLED)], Some(0)),
    ])
}

#[test]
fn a_hover_timer_is_set_for_a_hovering_row_and_cancelled_for_another() {
    let mut stack = open(&[(
        vec![row("Disabled", 0), row("Hover", ENABLED | HOVERS)],
        None,
    )]);
    assert_eq!(stack.arm(0, Some(1), true), Some(Arm::Schedule(1)));
    assert_eq!(stack.arm(0, Some(1), true), None);
    assert_eq!(stack.arm(0, Some(0), true), Some(Arm::Cancel));
}

#[test]
fn a_row_is_lit_once_and_revealed_only_when_there_is_one() {
    let mut stack = two();
    assert_eq!(stack.select(0, Some(1), true).selected, Some(Some(1)));
    assert_eq!(stack.select(0, Some(1), true), Change::default());
    let none = stack.select(0, None, true);
    assert_eq!((none.selected, none.reveal), (Some(None), false));
    assert!(stack.select(0, Some(1), true).reveal);
}

#[test]
fn an_open_submenu_stays_another_row_replaces_it_once() {
    let mut stack = two();
    stack.select(0, Some(0), true);
    let same = stack.child(0, 0, false, false);
    assert!(!same.wanted && !same.open && same.change.dismiss.is_none());
    let other = stack.child(0, 1, false, false);
    assert!(other.wanted && other.open);
    assert_eq!(other.change.dismiss, Some(1));
    assert!(other.change.parent_cleared);
    assert_eq!((stack.count(), stack.selected(0)), (1, None));
    assert!(!stack.child(0, 2, false, false).wanted);
    assert!(!stack.child(1, 0, false, false).wanted);
}

#[test]
fn a_submenu_is_asked_for_once_per_row() {
    let mut stack = open(&[(
        vec![
            row("Move", ENABLED | SUBMENU),
            row("Mute", ENABLED | SUBMENU),
        ],
        None,
    )]);
    let first = stack.child(0, 0, true, true);
    assert!(first.wanted && !first.open);
    assert!(first.load.is_some());
    assert_eq!(stack.child(0, 0, true, true).load, None);
    let other = stack.child(0, 1, true, true).load;
    assert!(other.is_some() && other != first.load);
    assert_eq!(stack.child(0, 1, true, false).load, None);
    let inline = stack.child(0, 1, false, true);
    assert!(inline.open && inline.load.is_none());
}

#[test]
fn a_replacement_in_the_same_row_can_load_its_own_submenu() {
    let mut stack = open(&[(vec![row("Folders", ENABLED | SUBMENU)], None)]);
    let first = stack.child(0, 0, true, true).load.unwrap();
    stack.rows(0, vec![row("Teams", ENABLED | SUBMENU)], None, None, false);
    let next = stack.child(0, 0, true, true).load;
    assert!(next.is_some() && next != Some(first));
    let reply = |request| Loaded {
        request,
        nonempty: true,
        same_source: true,
        under: Some(0),
        ..Default::default()
    };
    assert_eq!(stack.loaded(0, 0, reply(first)), None);
    assert_eq!(stack.loaded(0, 0, reply(next.unwrap())), Some(Some(Focus::Pointer)));
}

#[test]
fn loaded_rows_open_the_submenu_only_for_the_last_request() {
    let mut stack = open(&[(vec![row("Move", ENABLED | SUBMENU)], None)]);
    stack.select(0, Some(0), true);
    let request = stack.child(0, 0, true, true).load.unwrap();
    let came = Loaded {
        request,
        nonempty: true,
        same_source: true,
        under: Some(0),
        ..Default::default()
    };
    let stale = Loaded {
        request: request - 1,
        ..came
    };
    assert_eq!(stack.loaded(0, 0, stale), None);
    assert_eq!(stack.loaded(0, 0, came), Some(Some(Focus::Pointer)));
    assert_eq!(stack.loaded(0, 0, came), None);
}

#[test]
fn rows_that_come_after_the_pointer_left_are_kept_and_open_nothing() {
    let mut stack = open(&[(vec![row("Move", ENABLED | SUBMENU)], None)]);
    let request = stack.child(0, 0, true, true).load.unwrap();
    let came = Loaded {
        request,
        nonempty: true,
        same_source: true,
        ..Default::default()
    };
    assert_eq!(stack.loaded(0, 0, came), Some(None));
}

#[test]
fn a_left_submenu_closes_unless_keys_were_pressed_or_the_pointer_came_back() {
    let mut stack = two();
    let revision = stack.keyboard_revision();
    assert_eq!(stack.cancel_due(1, revision + 1, false, Some(1)), Change::default());
    assert_eq!(stack.cancel_due(1, revision, false, Some(0)), Change::default());
    assert_eq!(stack.cancel_due(1, revision, true, None), Change::default());
    assert_eq!(stack.cancel_due(0, revision, false, Some(1)), Change::default());
    assert_eq!(stack.cancel_due(1, revision, false, Some(1)).dismiss, Some(1));
    assert_eq!(stack.count(), 1);
}

fn press(stack: &mut MenuStack, name: &str, characters: &str, now: f64) -> KeyChange {
    let key = MenuKey {
        name,
        characters,
        ..Default::default()
    };
    stack.key(&AsciiMenuText, key, false, now)
}

#[test]
fn escape_closes_one_level_at_a_time() {
    let mut stack = two();
    stack.select(0, Some(0), true);
    let back = press(&mut stack, "escape", "", 1.);
    assert_eq!(back.action, KeyAction::Back);
    assert!(back.quiet);
    assert_eq!(back.change.dismiss, Some(1));
    assert_eq!((stack.count(), stack.selected(0)), (1, Some(0)));
    assert_eq!(press(&mut stack, "escape", "", 2.).action, KeyAction::Close);
}

#[test]
fn letters_add_up_until_the_search_rests() {
    let mut stack = open(&[(
        vec![
            row("Copy", ENABLED),
            row("Clear", ENABLED),
            row("Leave", ENABLED),
        ],
        None,
    )]);
    press(&mut stack, "", "c", 10.);
    press(&mut stack, "", "l", 10.2);
    assert_eq!(stack.selected(0), Some(1));
    press(&mut stack, "", "l", 10.6);
    assert_eq!(stack.selected(0), Some(2));
}

#[test]
fn a_submenu_asked_for_with_the_keyboard_starts_at_its_first_row() {
    let mut stack = open(&[
        (vec![row("Move", ENABLED | SUBMENU)], None),
        (
            vec![row("", SEPARATOR | ENABLED), row("Work", ENABLED)],
            Some(0),
        ),
    ]);
    assert_eq!(stack.focus(1, true), Change::default());
    assert_eq!(stack.focus(0, false), Change::default());
    assert_eq!(stack.focus(0, true).selected, Some(Some(1)));
}

#[test]
fn new_rows_move_the_selection_with_its_row_and_close_a_lost_submenu() {
    let branch = |title: &str, id| Row {
        id,
        ..row(title, ENABLED | SUBMENU)
    };
    let mut stack = open(&[
        (vec![branch("a", 1), branch("b", 2)], None),
        (vec![row("Leaf", ENABLED)], Some(1)),
    ]);
    stack.select(0, Some(1), true);
    let moved = stack.rows(
        0,
        vec![branch("c", 3), branch("a", 1), branch("b", 2)],
        None,
        None,
        false,
    );
    assert_eq!(moved.child_parent, Some(2));
    assert_eq!(moved.change.selected, Some(Some(2)));
    assert_eq!(moved.change.dismiss, None);
    let gone = stack.rows(0, vec![branch("a", 1)], None, None, false);
    assert_eq!(gone.change.dismiss, Some(1));
    assert_eq!((stack.count(), stack.selected(0)), (1, None));
}

#[test]
fn a_pointer_on_its_way_keeps_the_parent_row_lit() {
    let mut stack = open(&[(vec![row("Move", ENABLED | SUBMENU), row("Copy", ENABLED)], None)]);
    stack.rows(1, vec![row("Work", ENABLED)], Some(0), Some(Point { x: 0., y: 10. }), false);
    let event = Pointer {
        rows: Rows {
            hovered: Some(1),
            highlighted: Some(1),
        },
        at: Point { x: 40., y: 14. },
        submenu: Frame {
            x: 80.,
            y: 0.,
            width: 80.,
            height: 100.,
        },
        ..Default::default()
    };
    stack.select(0, Some(1), true);
    let held = stack.pointer(0, event);
    assert!(held.rest && held.stop_submenu && !held.cancel_child);
    assert_eq!(stack.selected(0), Some(0));
    assert_eq!(stack.hovered(0), Some(0));
    let rested = stack.pointer(
        0,
        Pointer {
            rested: true,
            ..event
        },
    );
    assert!(rested.cancel_child && rested.stop_submenu);
    assert_eq!(stack.hovered(0), Some(1));
}
