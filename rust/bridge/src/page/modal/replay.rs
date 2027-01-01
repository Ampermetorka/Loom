use super::super::{motion_tests::compiled, stage::Stage};
use super::*;
use Input::Double;

const LAYOUT: &str = include_str!("../../../../compiler/plans/ModalLayout.loom");

fn open() -> Stage {
    Stage::ready(LAYOUT)
}

fn ask<T>(page: &Stage, args: &[Input<'_>], read: impl FnOnce(Input<'_>) -> T) -> T {
    let answer = page.ask(&[&[Text("modal")][..], args].concat());
    let bytes = [b"LPI1".as_slice(), &answer].concat();
    loom_runtime::session::packet::page(&bytes, read).unwrap()
}

fn field<'a>(input: Input<'a>, name: &str) -> Input<'a> {
    let Record(fields) = input else { panic!("{input:?}") };
    fields.iter().find(|f| f.0 == name).map_or(Null, |f| f.1)
}

fn send(page: &Stage, args: &[Input<'_>]) {
    ask(page, args, |_| ());
}

const ROOT: [Input<'static>; 4] = [
    List(&[Int(0), Int(0), Int(420), Int(310)]),
    Int(5),
    Bool(false),
    List(&[Int(0), Int(0), Int(80), Int(60)]),
];
const POLICY: [Input<'static>; 4] = [Bool(true), Bool(false), Bool(false), Bool(false)];
const NORMAL: [Input<'static>; 6] =
    [Bool(true), Bool(true), Bool(false), Bool(false), Bool(true), Bool(false)];
const PRESENT: [Input<'static>; 11] = [
    Text("bottom"),
    Bool(false),
    Bool(false),
    Bool(false),
    Bool(false),
    Bool(false),
    Null,
    Bool(false),
    Bool(false),
    Bool(false),
    Bool(false),
];
const DISMISS: [Input<'static>; 8] =
    [Bool(true), Bool(false), Bool(false), Bool(false), Bool(false), Null, Bool(false), Bool(false)];

fn register(page: &Stage, id: Input<'_>, parent: i64) {
    bind(page, id, parent, &[], 3, &NORMAL);
}

fn bind(
    page: &Stage,
    id: Input<'_>,
    parent: i64,
    windows: &[Input<'_>],
    priority: i64,
    traits: &[Input<'_>],
) {
    let args = [
        Text("open"),
        id,
        Int(parent),
        List(windows),
        Int(priority),
        List(traits),
        List(&POLICY),
        List(&ROOT),
        Bool(false),
        Double(0.3),
    ];
    ask(page, &args, |result| {
        let rect = list(field(result, "rect")).unwrap();
        assert_eq!(number(rect[2]), Some(410.));
    });
}

const A: Input<'static> = List(&[Int(11), Int(7), Int(2)]);
const B: Input<'static> = List(&[Int(11), Int(20), Int(1)]);

fn dismiss(page: &Stage, id: Input<'_>) {
    send(page, &[Text("close"), id, Bool(true), List(&DISMISS), List(&[])]);
}

#[test]
fn modal_return_follows_the_latest_binding() {
    let page = open();
    register(&page, A, 0);
    dismiss(&page, A);
    send(&page, &[Text("handBack"), A, Bool(true)]);
    register(&page, B, 0);
    let enter = |id, action, guard, consume| {
        ask(&page, &[Text("key"), Int(11), Text("enter"), Bool(false)], |result| {
            assert_eq!(target(field(result, "recipient")), target(id));
            assert!(matches!(field(result, "action"), Text(a) if a == action));
            assert_eq!(target(field(result, "fallback")), target(guard));
            assert!(matches!(field(result, "consume"), Bool(b) if b == consume));
        })
    };
    enter(B, "askReturn", A, true);
    send(&page, &[Text("policy"), B, Bool(true), Bool(false), Bool(false), Bool(true)]);
    enter(B, "ignore", Null, true);
    send(&page, &[Text("handBack"), A, Bool(true)]);
    enter(A, "ignore", Null, true);
    send(&page, &[Text("gone"), A, Bool(true)]);
    send(&page, &[Text("policy"), B, Bool(true), Bool(false), Bool(false), Bool(false)]);
    enter(B, "askReturn", Null, false);
}

#[test]
fn modal_overlay_is_shown_in_its_host_and_main_windows() {
    let page = open();
    register(&page, A, 0);
    let child = List(&[Int(13), Int(2), Int(1)]);
    bind(&page, child, 0, &[Int(12), Int(11)], 3, &NORMAL);
    for window in [11, 12, 13] {
        ask(&page, &[Text("state"), Int(window), Int(0)], |r| {
            assert_eq!(target(field(r, "top")), target(child));
            assert_eq!(list(field(r, "active")).unwrap().len(), usize::from(window != 12));
        });
    }
    dismiss(&page, child);
    ask(&page, &[Text("state"), Int(11), Int(0)], |r| assert_eq!(target(field(r, "top")), target(A)));
}

#[test]
fn modal_passcode_overlay_precedes_a_later_alert() {
    let page = open();
    let mut overlay = NORMAL;
    overlay[3] = Bool(true);
    bind(&page, A, 0, &[], 4, &overlay);
    send(&page, &[Text("ready"), A, List(&PRESENT), Null, Bool(true)]);
    register(&page, B, 0);
    send(&page, &[Text("ready"), B, List(&PRESENT), Null, Bool(true)]);
    ask(&page, &[Text("state"), Int(11), Int(0)], |r| assert_eq!(layers(field(r, "layers")), "207"));
    for event in ["escape", "enter", "any"] {
        ask(&page, &[Text("key"), Int(11), Text(event), Bool(false)], |r| {
            assert_eq!(target(field(r, "recipient")), target(A));
        });
    }
}

#[test]
fn modal_disappearance_during_growth_unregisters_without_restoring() {
    let page = open();
    send(&page, &[Text("focus"), B, Null]);
    register(&page, A, 0);
    let mut show = PRESENT;
    show[1] = Bool(true);
    show[7] = Bool(true);
    send(&page, &[Text("ready"), A, List(&show), Int(5), Bool(true)]);
    send(&page, &[Text("chrome"), A, Bool(false), Bool(true), Double(0.3)]);
    ask(&page, &[Text("started"), A, Bool(true), Bool(false)], |r| {
        assert!(matches!(field(r, "hide"), Int(5)));
    });
    ask(&page, &[Text("gone"), A, Bool(true)], |r| {
        assert!(matches!(field(r, "release"), Int(5)));
        assert!(matches!(field(r, "restore"), Null));
    });
    assert_eq!(snapshot(&page, 11), "-/-/-/-/-/N/-");
    ask(&page, &[Text("key"), Int(11), Text("escape"), Bool(false)], |r| {
        assert!(matches!(field(r, "recipient"), Null));
    });
}

#[test]
fn modal_ready_reads_live_focus_but_keeps_the_bound_preview() {
    for (preview, focus, expected) in [(false, Null, B), (false, Bool(false), Null), (true, Bool(true), B)] {
        let page = open();
        send(&page, &[Text("focus"), B, Null]);
        let mut traits = NORMAL;
        if preview {
            traits[1] = Bool(false);
            traits[4] = Null;
        }
        bind(&page, A, 0, &[], 3, &traits);
        send(&page, &[Text("ready"), A, List(&PRESENT), Null, focus]);
        ask(&page, &[Text("state"), Int(11), Int(0)], |r| {
            assert_eq!(target(field(r, "focus")), target(expected));
        });
    }
}

#[test]
fn modal_hand_back_skips_invalid_focus() {
    let page = open();
    for reason in ["lostField", "closedWindow", "movedFocus"] {
        send(&page, &[Text("focus"), B, Null]);
        register(&page, A, 0);
        send(&page, &[Text("ready"), A, List(&PRESENT), Null, Bool(true)]);
        dismiss(&page, A);
        match reason {
            "lostField" => send(&page, &[Text("forget"), B]),
            "movedFocus" => send(&page, &[Text("focus"), B, Null]),
            _ => (),
        }
        for step in ["handBack", "gone"] {
            ask(&page, &[Text(step), A, Bool(reason != "closedWindow")], |reply| {
                assert!(matches!(field(reply, "restore"), Null), "{reason} {step}");
            });
        }
    }
}

#[test]
fn modal_closing_presses_follow_rebinding_order() {
    let page = open();
    register(&page, A, 0);
    register(&page, B, 0);
    dismiss(&page, B);
    dismiss(&page, A);
    let presses = |order| {
        ask(&page, &[Text("key"), Int(11), Text("pointer"), Bool(false)], |result| {
            let finished = list(field(result, "finish")).unwrap();
            assert_eq!(finished.iter().copied().map(target).collect::<Vec<_>>(), order);
        })
    };
    presses([target(A), target(B)]);
    send(&page, &[Text("handBack"), B, Bool(true)]);
    presses([target(B), target(A)]);
}

#[test]
fn modal_refused_growth_keeps_the_button_visible() {
    use loom_motion::{Rect, Size, modal::ModalMorphRun};

    let page = open();
    register(&page, A, 0);
    let mut show = PRESENT;
    show[1] = Bool(true);
    show[7] = Bool(true);
    ask(&page, &[Text("ready"), A, List(&show), Int(5), Bool(true)], |r| {
        assert!(matches!(field(r, "motion"), Text("grow")));
        assert!(matches!(field(r, "hide"), Null));
    });
    let button = Rect::new(1., 1., 20., 20.);
    let sheet = Rect::new(0., 0., 80., 60.);
    let content = ModalMorphRun::moves_content(Size { width: 0.5, height: 60. });
    let started = ModalMorphRun::can_start(false, content, button, sheet);
    assert!(!started);
    ask(&page, &[Text("started"), A, Bool(started), Bool(false)], |r| {
        assert!(matches!(field(r, "hide"), Null));
    });
    send(&page, &[Text("appeared"), A, Bool(false), Bool(false)]);
    ask(&page, &[Text("held"), Int(5)], |r| assert!(matches!(field(r, "count"), Int(0))));
}

#[test]
fn modal_region_and_snapshot_keep_their_own_source_behavior() {
    let page = open();
    let mut show = PRESENT;
    show[1] = Bool(true);
    for (region, callback, motion) in
        [(true, true, "region"), (true, false, "region"), (false, false, "snapshot")]
    {
        let id = A;
        register(&page, id, 0);
        show[8] = Bool(region);
        ask(&page, &[Text("ready"), id, List(&show), Null, Bool(true)], |r| {
            assert_eq!(answered(r).1, motion)
        });
        ask(&page, &[Text("started"), id, Bool(true), Bool(callback)], |r| {
            assert!(matches!(field(r, "hide"), Null));
            assert_eq!(matches!(field(r, "regionHold"), Bool(true)), callback);
        });
        ask(&page, &[Text("close"), id, Bool(true), List(&DISMISS), List(&[])], |r| {
            assert!(matches!(field(r, "release"), Null));
            assert_eq!(matches!(field(r, "regionHold"), Bool(false)), callback);
        });
        send(&page, &[Text("gone"), id, Bool(true)]);
    }
}

#[test]
fn modal_handoff_uses_current_chrome() {
    let page = open();
    register(&page, A, 0);
    send(&page, &[Text("ready"), A, List(&PRESENT), Null, Bool(true)]);
    for (full, blur, alpha, dim) in [
        (false, false, 0., false),
        (true, false, 0.3, false),
        (false, true, 0.3, false),
        (false, false, 0.3, true),
    ] {
        send(&page, &[Text("chrome"), A, Bool(full), Bool(blur), Double(alpha)]);
        ask(&page, &[Text("state"), Int(11), Int(0)], |r| {
            assert_eq!(target(field(r, "blur")), blur.then(|| target(A).unwrap()));
        });
        register(&page, B, 0);
        ask(&page, &[Text("ready"), B, List(&PRESENT), Null, Bool(true)], |r| {
            assert_eq!(target(field(r, "dimmed")), dim.then(|| target(A).unwrap()));
        });
        dismiss(&page, B);
        send(&page, &[Text("gone"), B, Bool(true)]);
    }
}

#[test]
fn modal_focus_and_completions_are_scoped_to_the_owner_generation() {
    let page = open();
    let sheet = [Int(11), Int(7), Int(2)];
    let field_id = [Int(11), Int(9), Int(3)];
    let previous = [Int(11), Int(9), Int(2)];
    send(&page, &[Text("focus"), List(&field_id), Null]);
    let show = |id, parent| {
        register(&page, id, parent);
        send(&page, &[Text("ready"), id, List(&PRESENT), Null, Bool(true)]);
    };
    send(&page, &[Text("floating"), Int(11), Int(42), Int(6), Bool(true)]);
    show(List(&sheet), 42);
    send(&page, &[Text("appeared"), List(&sheet), Bool(true), Bool(false)]);
    ask(&page, &[Text("state"), Int(11), Int(0)], |result| {
        assert!(matches!(field(result, "cover"), Null));
        assert!(matches!(field(result, "accessible"), Null));
        assert!(list(field(result, "layers")).unwrap().is_empty());
    });
    ask(&page, &[Text("state"), Int(11), Int(42)], |result| {
        assert_eq!(target(field(result, "cover")), target(List(&sheet)));
        assert_eq!(layers(field(result, "layers")), "7P");
    });
    send(&page, &[Text("floating"), Int(11), Int(42), Int(6), Bool(false)]);
    let inner = [Int(11), Int(19), Int(4)];
    let upper = [Int(11), Int(20), Int(1)];
    send(&page, &[Text("focus"), List(&inner), List(&sheet)]);
    show(List(&upper), 0);
    send(&page, &[Text("policy"), List(&upper), Bool(true), Bool(false), Bool(false), Bool(true)]);
    ask(&page, &[Text("key"), Int(11), Text("enter"), Bool(false)], |result| {
        assert!(matches!(field(result, "consume"), Bool(true)));
        assert!(matches!(field(result, "action"), Text("ignore")));
    });
    send(&page, &[Text("focus"), List(&[Int(11), Int(21), Int(1)]), List(&upper)]);
    ask(&page, &[Text("close"), List(&upper), Bool(true), List(&DISMISS), List(&[])], |result| {
        assert_eq!(target(field(result, "restore")), target(List(&inner)));
    });
    send(&page, &[Text("gone"), List(&upper), Bool(true)]);
    send(&page, &[Text("forget"), List(&previous)]);
    send(&page, &[Text("close"), List(&sheet), Bool(true), List(&DISMISS), List(&[])]);
    send(&page, &[Text("gone"), List(&[Int(11), Int(7), Int(1)]), Bool(true)]);
    ask(&page, &[Text("state"), Int(11), Int(0)], |result| {
        assert_eq!(target(field(result, "focus")), target(List(&inner)));
        assert!(matches!(field(result, "accessible"), Null));
    });
    ask(&page, &[Text("handBack"), List(&sheet), Bool(true)], |result| {
        assert_eq!(target(field(result, "restore")), target(List(&field_id)));
    });
    ask(&page, &[Text("key"), Int(11), Text("enter"), Bool(false)], |result| {
        assert!(matches!(field(result, "consume"), Bool(true)));
    });
    ask(&page, &[Text("gone"), List(&sheet), Bool(true)], |result| {
        assert!(matches!(field(result, "restore"), Null));
    });
}

fn name(id: Option<Target>) -> String {
    id.map_or_else(|| "-".into(), |id| id.owner.to_string())
}

fn layers(value: Input<'_>) -> String {
    let Some(items) = list(value) else { return "-".into() };
    let mut result = String::new();
    for &item in items {
        let &[Text(kind), Int(id), _] = list(item).unwrap() else { panic!("{item:?}") };
        match kind {
            "root" => result += &id.to_string(),
            "content" => result += &format!("C{id}"),
            "floating" => result.push('P'),
            _ => panic!("{kind}"),
        }
    }
    if result.is_empty() { "-".into() } else { result }
}

fn snapshot(page: &Stage, window: u64) -> String {
    ask(page, &[Text("state"), Int(window as i64), Int(0)], |result| {
        let active = list(field(result, "active")).unwrap();
        let order: String = active.iter().map(|&id| name(target(id))).collect();
        let who = |key| name(target(field(result, key)));
        let cover = if matches!(field(result, "cover"), Null) { "N" } else { "Y" };
        let order = if order.is_empty() { "-" } else { &order };
        format!(
            "{order}/{}/{}/{}/{}/{cover}/{}",
            who("top"),
            who("blur"),
            layers(field(result, "layers")),
            layers(field(result, "accessible")),
            who("focus")
        )
    })
}

fn answered(reply: Input<'_>) -> (String, String) {
    let dim = name(target(field(reply, "dimmed")));
    let motion = match field(reply, "motion") {
        Text(value) => value.to_owned(),
        _ => panic!("{reply:?}"),
    };
    if motion == "land" {
        assert!(matches!(field(reply, "landing"), Text("shape")));
    }
    (dim, motion)
}

fn replay(page: &Stage, commands: &[&str], expected: &[&str], case: &str) {
    let mut hosts = [0; 4];
    let mut generations = [0; 4];
    let mut kinds = [0; 4];
    let mut opening = [false; 4];
    let mut source = true;
    let mut key = [true; 3];
    for window in [1, 2] {
        send(page, &[Text("focus"), List(&[Int(window), Int(8), Int(1)]), Null]);
    }
    for (index, token) in commands.iter().enumerate() {
        let (command, at) = token.split_once(':').unwrap();
        let [op, digit] = *command.as_bytes() else { panic!("{command}") };
        let i = (digit - b'0') as usize;
        let window = Int(i as i64);
        let mut dim = "-".to_owned();
        let mut moving = "-".to_owned();
        let mut heard = String::new();
        let opens = b"nbljoyvsuim".contains(&op);
        if opens && kinds[i] == 0 {
            kinds[i] = op;
            generations[i] += 1;
            hosts[i] = if matches!(op, b'j' | b'y') { 2 } else { 1 };
        }
        let kind = kinds[i];
        let id = [Int(hosts[i]), Int(i as i64), Int(generations[i])];
        let grows = matches!(kind, b's' | b'u');
        let appeared = || send(page, &[Text("appeared"), List(&id), Bool(kind == b'v'), Bool(false)]);
        let check_restore = |reply: Input<'_>, step: &str| {
            if matches!(case, "lostField" | "closedWindow" | "movedFocus") {
                assert!(matches!(field(reply, "restore"), Null), "{case} {step}");
            }
        };
        let gone = |id: Input<'_>| {
            ask(page, &[Text("gone"), id, Bool(key[hosts[i] as usize])], |reply| {
                check_restore(reply, "gone");
                if case == "one" {
                    assert_eq!(
                        target(field(reply, "restore")),
                        Some(Target { window: 1, owner: 8, generation: 1 })
                    );
                }
                if case == "shared" {
                    assert_eq!(matches!(field(reply, "release"), Int(5)), index + 1 == commands.len());
                }
            });
        };
        match op {
            _ if opens => {
                let mut bind = NORMAL;
                if kind == b'l' {
                    bind[1] = Bool(false);
                }
                if kind == b'o' {
                    bind[2] = Bool(true);
                    bind[3] = Bool(true);
                }
                if matches!(kind, b'l' | b'o') {
                    bind[4] = Null;
                }
                bind[5] = Bool(kind == b'm');
                let mut policy = POLICY;
                if kind == b'i' {
                    policy[0] = Bool(false);
                    policy[3] = Bool(true);
                }
                let also = if kind == b'j' { List(&[Int(1)]) } else { List(&[]) };
                send(
                    page,
                    &[
                        Text("open"),
                        List(&id),
                        Int(0),
                        also,
                        Int(3),
                        List(&bind),
                        List(&policy),
                        List(&ROOT),
                        Bool(kind == b'b'),
                        Double(0.3),
                    ],
                );
            }
            b'r' => {
                let mut show = PRESENT;
                if grows {
                    show[0] = Text("rect");
                }
                show[1] = Bool(grows);
                show[2] = Bool(kind == b'u');
                show[4] = Bool(kind == b'm');
                show[5] = Bool(kind == b'o');
                show[7] = Bool(grows);
                let from = if source && grows { Int(5) } else { Null };
                let focus = if matches!(kind, b'l' | b'o') { Null } else { Bool(true) };
                let (d, motion) = ask(page, &[Text("ready"), List(&id), List(&show), from, focus], answered);
                dim = d;
                if motion != "none" {
                    opening[i] = true;
                    moving = format!("{motion}{i}");
                    ask(page, &[Text("started"), List(&id), Bool(true), Bool(false)], |reply| {
                        if case == "shared" {
                            assert_eq!(matches!(field(reply, "hide"), Int(5)), i == 1);
                        }
                    });
                } else {
                    appeared();
                }
            }
            b'c' => {
                if kind == b's' {
                    let phase = if opening[i] { Phase::Opening } else { Phase::Presented };
                    page.page(|p| {
                        let stack = p.modal_stack.as_ref().unwrap();
                        assert!(stack.sheet(target(List(&id)).unwrap()).unwrap().phase == phase, "{case}");
                    });
                    opening[i] = false;
                }
                let mut leave = DISMISS;
                leave[1] = Bool(grows);
                leave[2] = Bool(kind == b'u');
                leave[4] = Bool(kind == b'm');
                leave[6] = Bool(grows);
                let destination = [Bool(source), Bool(false), Bool(false), Bool(grows), Bool(false)];
                let (d, motion) = ask(
                    page,
                    &[
                        Text("close"),
                        List(&id),
                        Bool(key[hosts[i] as usize]),
                        List(&leave),
                        List(&destination),
                    ],
                    |reply| {
                        check_restore(reply, "close");
                        answered(reply)
                    },
                );
                dim = d;
                if motion != "none" {
                    moving = format!("{motion}{i}");
                } else {
                    gone(List(&id));
                    kinds[i] = 0;
                }
            }
            b'f' if opening[i] => {
                appeared();
                opening[i] = false;
            }
            b'f' => gone(List(&id)),
            b'B' => ask(page, &[Text("handBack"), List(&id), Bool(key[hosts[i] as usize])], |reply| {
                check_restore(reply, "handBack");
                if case == "handBack" {
                    assert_eq!(
                        target(field(reply, "restore")),
                        Some(Target { window: 1, owner: 8, generation: 1 })
                    );
                }
            }),
            b'g' => send(page, &[Text("floating"), window, Int(0), Int(7), Bool(true)]),
            b'h' => source = false,
            b'x' => send(page, &[Text("forget"), List(&[window, Int(8), Int(1)])]),
            b'w' => key[i] = false,
            b'z' => send(page, &[Text("focus"), List(&[window, Int(7), Int(1)]), Null]),
            _ => {
                let event = match op {
                    b'e' | b'q' => "escape",
                    b'k' => "enter",
                    b't' => "any",
                    b'p' => "pointer",
                    b'a' => "background",
                    b'd' => "defaultBackground",
                    _ => panic!("{command}"),
                };
                let command = if matches!(op, b'a' | b'd') {
                    vec![Text("route"), List(&id), Text(event)]
                } else {
                    vec![Text("key"), window, Text(event), Bool(op == b'q')]
                };
                ask(page, &command, |result| {
                    for &closing in list(field(result, "finish")).unwrap() {
                        heard += &format!("{}.finish", name(target(closing)));
                        gone(closing);
                    }
                    if let Some(id) = target(field(result, "recipient")) {
                        let Text(action) = field(result, "action") else { panic!("{result:?}") };
                        heard += &format!("{}.{action}", id.owner);
                    }
                    if !heard.is_empty() {
                        heard += if matches!(field(result, "consume"), Bool(true)) { ".1" } else { ".0" };
                    }
                });
            }
        }
        if heard.is_empty() {
            heard.push('-');
        }
        let held = ask(page, &[Text("held"), Int(5)], |reply| {
            if case == "shared" && command == "r2" {
                assert!(matches!(field(reply, "count"), Int(2)));
            }
            if matches!(field(reply, "count"), Int(0)) { "free" } else { "held" }
        });
        let actual = format!("{} {} {dim} {held} {moving} {heard}", snapshot(page, 1), snapshot(page, 2));
        assert_eq!(actual, expected[at.parse::<usize>().unwrap()], "{case} step {} {command}", index + 1);
    }
}

#[test]
fn modal_page_matches_the_swift_recording() {
    let document = compiled(LAYOUT);
    let mut expected = Vec::new();
    let mut cases = 0;
    let mut chains = 0;
    for line in include_str!("../../../tests/fixtures/modal.txt").lines() {
        let (case, data) = line.split_once(' ').unwrap();
        if let Some(index) = case.strip_prefix('=') {
            assert_eq!(index.parse::<usize>().unwrap(), expected.len());
            expected.push(data);
        } else {
            let commands: Vec<_> = data.split_whitespace().collect();
            if case.starts_with("chain") {
                assert_eq!(commands.len(), 60);
                chains += 1;
            } else {
                cases += 1;
            }
            let mut page = Stage::open_document(LAYOUT, document.clone(), 2);
            page.draw(0., &[]);
            replay(&page, &commands, &expected, case);
        }
    }
    assert_eq!((cases, chains), (24, 300));
}
