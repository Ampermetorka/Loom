#![forbid(unsafe_code)]
use loom_runtime::{
    DocumentScope, ScopeMessage, ScopeValue,
    access::AccessHost,
    binary::DecodeProfile,
    document::{Action, ActionOp, Document, Handler, HostCall, Instruction, decode},
    environment::Environment,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::{ActionId, ExprId, SlotId, StringId, TableRange, Trust, Value},
    page::{Page, Surface},
    session::{Event, Input, Session},
    values::Error,
};

struct TestHost;

impl AccessHost for TestHost {}
impl TextHost for TestHost {
    fn text(&mut self, item: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer {
            size: Size {
                width: item.text.len() as f64 * 7.0,
                height: 16.0,
            },
            reusable: true,
        }
    }

    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

fn surface(now: f64) -> Surface {
    Surface {
        viewport: Size {
            width: 320.0,
            height: 240.0,
        },
        now,
        ..Surface::default()
    }
}

fn bytes_with_strings(strings: &[&str]) -> Vec<u8> {
    let tail_hex = "00010105000102010301000d00010901010001030001000100000000000700";
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"LOOM");
    bytes.extend_from_slice(&4u16.to_le_bytes());
    bytes.push(strings.len() as u8);
    for s in strings {
        bytes.push(s.len() as u8);
        bytes.extend_from_slice(s.as_bytes());
    }
    for i in (0..tail_hex.len()).step_by(2) {
        bytes.push(u8::from_str_radix(&tail_hex[i..i + 2], 16).unwrap());
    }
    bytes
}

fn scope_document(bytes: &[u8]) -> Document<'_> {
    let mut doc = decode(bytes, DecodeProfile::Bundled).unwrap();
    doc.functions = vec![StringId(2), StringId(3)];
    let p = &mut doc.program;
    p.instructions = vec![
        Instruction::Slot(SlotId(0)),
        Instruction::Push(Value::String(StringId(6))),
        Instruction::Push(Value::String(StringId(7))),
        Instruction::Push(Value::String(StringId(8))),
        Instruction::Local(0),
        Instruction::Local(1),
    ];
    p.expressions = vec![
        TableRange { start: 0, count: 1 },
        TableRange { start: 1, count: 1 },
        TableRange { start: 2, count: 1 },
        TableRange { start: 3, count: 1 },
        TableRange { start: 4, count: 1 },
        TableRange { start: 5, count: 1 },
    ];
    p.arguments = vec![
        ExprId(1),
        ExprId(2),
        ExprId(3),
        ExprId(4),
        ExprId(5),
        ExprId(4),
    ];
    p.operations = vec![
        ActionOp::Host(HostCall {
            function: 0,
            arguments: TableRange { start: 0, count: 2 },
        }),
        ActionOp::Host(HostCall {
            function: 1,
            arguments: TableRange { start: 2, count: 1 },
        }),
        ActionOp::Set(SlotId(0), ExprId(5)),
        ActionOp::Host(HostCall {
            function: 0,
            arguments: TableRange { start: 3, count: 2 },
        }),
        ActionOp::Host(HostCall {
            function: 1,
            arguments: TableRange { start: 5, count: 1 },
        }),
    ];
    p.actions = vec![
        Action {
            ops: TableRange { start: 0, count: 2 },
            exclusive: false,
        },
        Action {
            ops: TableRange { start: 2, count: 1 },
            exclusive: false,
        },
        Action {
            ops: TableRange { start: 3, count: 1 },
            exclusive: false,
        },
        Action {
            ops: TableRange { start: 4, count: 1 },
            exclusive: false,
        },
    ];
    doc.handlers = vec![
        Handler {
            name: StringId(4),
            parameters: 0,
            action: ActionId(0),
        },
        Handler {
            name: StringId(5),
            parameters: 2,
            action: ActionId(1),
        },
        Handler {
            name: StringId(9),
            parameters: 2,
            action: ActionId(2),
        },
        Handler {
            name: StringId(10),
            parameters: 1,
            action: ActionId(3),
        },
    ];
    doc
}

fn scope_strings() -> Vec<u8> {
    bytes_with_strings(&[
        "",
        "received",
        "events.send",
        "journal.print",
        "send",
        "message",
        "selected",
        "one",
        "sent",
        "relay",
        "log",
    ])
}

fn state_text(session: &Session<'_>) -> String {
    session.values().text(session.state()[0]).unwrap()
}

fn root_text(session: &Session<'_>) -> String {
    let props = session.instances()[0]
        .properties
        .slice(session.properties())
        .unwrap();
    session.values().text(props[0].value).unwrap()
}

#[test]
fn scoped_messages_and_journal_match_swift_plugin_language_test() {
    let bytes = scope_strings();
    let scope = DocumentScope::new();
    let other = DocumentScope::new();
    let mut first = Session::open(scope_document(&bytes), Trust::App).unwrap();
    let mut second = Session::open(scope_document(&bytes), Trust::App).unwrap();
    let mut outside = Session::open(scope_document(&bytes), Trust::App).unwrap();

    assert!(scope.attach(&mut first));
    assert!(scope.attach(&mut first));
    assert!(scope.attach(&mut second));
    assert!(other.attach(&mut outside));
    assert!(!other.attach(&mut second));
    assert_eq!(scope.attached_count(), 2);
    assert_eq!(other.attached_count(), 1);
    assert_eq!(first.document_scope(), Some(&scope));
    assert_eq!(second.document_scope(), Some(&scope));
    assert_eq!(outside.document_scope(), Some(&other));

    first.step(&[Event::Handler("send", &[])]).unwrap();
    assert_eq!(state_text(&first), "");
    assert_eq!(state_text(&second), "");
    assert_eq!(scope.pending_messages(), 1);
    assert_eq!(scope.entries(), vec!["sent"]);
    assert!(other.entries().is_empty());

    let delivered = scope
        .flush_sessions(&mut [&mut second, &mut first, &mut outside])
        .unwrap();
    assert_eq!(delivered, 1);
    assert_eq!(scope.pending_messages(), 0);
    assert_eq!(state_text(&first), "one");
    assert_eq!(state_text(&second), "one");
    assert_eq!(state_text(&outside), "");

    other.detach(&mut second);
    assert!(scope.is_attached(&second));
    scope.detach(&mut second);
    assert!(!scope.is_attached(&second));
    assert_eq!(scope.attached_count(), 1);
    assert!(other.attach(&mut second));

    first
        .step(&[Event::Handler(
            "relay",
            &[Input::Text("topic"), Input::Text("two")],
        )])
        .unwrap();
    scope
        .flush_sessions(&mut [&mut first, &mut second, &mut outside])
        .unwrap();
    assert_eq!(state_text(&first), "two");
    assert_eq!(state_text(&second), "one");
    assert_eq!(state_text(&outside), "");
}

#[test]
fn scoped_messages_and_journal_work_across_pages_with_surface_clock() {
    let bytes = scope_strings();
    let scope = DocumentScope::new();
    let other = DocumentScope::new();
    let mut host = TestHost;

    let mut first = Page::open(
        Session::open(scope_document(&bytes), Trust::App).unwrap(),
        surface(10.0),
        &mut host,
    )
    .unwrap();
    let mut second = Page::open(
        Session::open(scope_document(&bytes), Trust::App).unwrap(),
        surface(10.0),
        &mut host,
    )
    .unwrap();
    let mut outside = Page::open(
        Session::open(scope_document(&bytes), Trust::App).unwrap(),
        surface(10.0),
        &mut host,
    )
    .unwrap();

    assert!(scope.attach_page(&mut first));
    assert!(scope.attach_page(&mut second));
    assert!(other.attach_page(&mut outside));
    assert!(!other.attach_page(&mut second));

    first
        .step(&[Event::Handler("send", &[])], &[], surface(10.0), &mut host)
        .unwrap();
    assert_eq!(scope.entries(), vec!["sent"]);
    assert_eq!(root_text(second.session()), "");

    let delivered = scope
        .flush_pages(
            &mut [&mut first, &mut second, &mut outside],
            surface(10.0),
            &mut host,
        )
        .unwrap();
    assert_eq!(delivered, 1);
    assert_eq!(root_text(first.session()), "one");
    assert_eq!(root_text(second.session()), "one");
    assert_eq!(root_text(outside.session()), "");

    scope.detach_page(&mut second);
    first
        .step(
            &[Event::Handler(
                "relay",
                &[Input::Text("next"), Input::Text("updated")],
            )],
            &[],
            surface(11.0),
            &mut host,
        )
        .unwrap();
    scope
        .flush_pages(
            &mut [&mut first, &mut second, &mut outside],
            surface(11.0),
            &mut host,
        )
        .unwrap();
    assert_eq!(root_text(first.session()), "updated");
    assert_eq!(root_text(second.session()), "one");
}

#[test]
fn flush_reports_the_first_recipient_error_after_delivering_every_message() {
    let bytes = scope_strings();
    for pages in [false, true] {
        let scope = DocumentScope::new();
        let recipient = || {
            let mut doc = scope_document(&bytes);
            let program = &mut doc.program;
            program.actions[1].ops = TableRange { start: 5, count: 2 };
            program.operations.extend([
                ActionOp::Set(SlotId(0), ExprId(5)),
                ActionOp::Host(HostCall {
                    function: 1,
                    arguments: TableRange { start: 4, count: 1 },
                }),
            ]);
            Session::open(doc, Trust::App).unwrap()
        };
        let mut broken = scope_document(&bytes);
        broken.program.operations[2] = ActionOp::Set(SlotId(1), ExprId(5));
        let mut first = Session::open(broken, Trust::App).unwrap();
        let mut second = recipient();
        let mut third = recipient();
        for session in [&mut first, &mut second, &mut third] {
            assert!(scope.attach(session));
        }
        for payload in ["one", "two"] {
            third.step(&[Event::Handler("relay", &[Input::Text("topic"), Input::Text(payload)])]).unwrap();
        }
        let (result, received) = if pages {
            let mut host = TestHost;
            let mut first = Page::open(first, surface(10.0), &mut host).unwrap();
            let mut second = Page::open(second, surface(10.0), &mut host).unwrap();
            let mut third = Page::open(third, surface(10.0), &mut host).unwrap();
            let result = scope.flush_pages(&mut [&mut third, &mut second, &mut first], surface(10.0), &mut host);
            (result, [state_text(second.session()), state_text(third.session())])
        } else {
            let result = scope.flush_sessions(&mut [&mut third, &mut second, &mut first]);
            (result, [state_text(&second), state_text(&third)])
        };
        assert_eq!(result, Err(Error::InvalidReference));
        assert_eq!(received, ["two", "two"]);
        assert_eq!(scope.entries(), ["one", "one", "two", "two"]);
        assert_eq!(scope.pending_messages(), 0);
    }
}

#[test]
fn attach_enforces_sixteen_member_cap_and_reclaims_dropped_sessions() {
    let bytes = scope_strings();
    let scope = DocumentScope::new();
    let mut sessions: Vec<_> = (0..17)
        .map(|_| Session::open(scope_document(&bytes), Trust::App).unwrap())
        .collect();

    for session in &mut sessions[..16] {
        assert!(scope.attach(session));
    }
    assert_eq!(scope.attached_count(), 16);
    assert!(scope.attach(&mut sessions[0]));
    assert_eq!(scope.attached_count(), 16);
    assert!(!scope.attach(&mut sessions[16]));
    assert_eq!(scope.attached_count(), 16);

    scope.detach(&mut sessions[5]);
    assert_eq!(scope.attached_count(), 15);
    assert!(scope.attach(&mut sessions[16]));
    assert_eq!(scope.attached_count(), 16);

    let removed = sessions.remove(0);
    drop(removed);
    assert_eq!(scope.attached_count(), 15);

    let mut replacement = Session::open(scope_document(&bytes), Trust::App).unwrap();
    assert!(scope.attach(&mut replacement));
    assert_eq!(scope.attached_count(), 16);
}

#[test]
fn events_send_validates_topic_and_payload_external_size() {
    let bytes = scope_strings();
    let scope = DocumentScope::with_clock(0.0);
    let mut sender = Session::open(scope_document(&bytes), Trust::App).unwrap();
    let mut receiver = Session::open(scope_document(&bytes), Trust::App).unwrap();
    assert!(scope.attach(&mut sender));
    assert!(scope.attach(&mut receiver));

    sender
        .step(&[Event::Handler(
            "relay",
            &[Input::Text(""), Input::Text("ignored")],
        )])
        .unwrap();
    sender
        .step(&[Event::Handler(
            "relay",
            &[Input::Int(42), Input::Text("ignored")],
        )])
        .unwrap();
    sender
        .step(&[Event::Handler(
            "relay",
            &[Input::Bool(true), Input::Text("ignored")],
        )])
        .unwrap();
    sender
        .step(&[Event::Handler(
            "relay",
            &[Input::Null, Input::Text("ignored")],
        )])
        .unwrap();
    let topic_129 = "t".repeat(129);
    sender
        .step(&[Event::Handler(
            "relay",
            &[Input::Text(&topic_129), Input::Text("ignored")],
        )])
        .unwrap();
    let emoji_132 = "😀".repeat(33);
    sender
        .step(&[Event::Handler(
            "relay",
            &[Input::Text(&emoji_132), Input::Text("ignored")],
        )])
        .unwrap();
    let payload_too_big = "x".repeat(16_369);
    sender
        .step(&[Event::Handler(
            "relay",
            &[Input::Text("ok"), Input::Text(&payload_too_big)],
        )])
        .unwrap();

    assert_eq!(scope.pending_messages(), 0);
    assert_eq!(scope.available_tokens(0.0), 64.0);

    let topic_128 = "a".repeat(128);
    let emoji_128 = "😀".repeat(32);
    let payload_exact = "x".repeat(16_368);
    sender
        .step(&[Event::Handler(
            "relay",
            &[Input::Text(&topic_128), Input::Text(&payload_exact)],
        )])
        .unwrap();
    sender
        .step(&[Event::Handler(
            "relay",
            &[Input::Text(&emoji_128), Input::Text("emoji-ok")],
        )])
        .unwrap();
    let fields = [("count", Input::Int(7)), ("flag", Input::Bool(true))];
    let items = [Input::Int(1), Input::Record(&fields)];
    sender
        .step(&[Event::Handler(
            "relay",
            &[Input::Text("structured"), Input::List(&items)],
        )])
        .unwrap();

    assert_eq!(scope.pending_messages(), 3);
    assert_eq!(scope.available_tokens(0.0), 61.0);

    let messages = scope.take_messages();
    assert_eq!(messages.len(), 3);
    assert_eq!(messages[0].topic, topic_128);
    assert_eq!(messages[0].payload, ScopeValue::String(payload_exact));
    assert_eq!(messages[1].topic, emoji_128);
    assert_eq!(
        messages[1].payload,
        ScopeValue::String("emoji-ok".to_owned())
    );
    assert_eq!(
        messages[2],
        ScopeMessage {
            topic: "structured".to_owned(),
            payload: ScopeValue::List(vec![
                ScopeValue::Int(1),
                ScopeValue::Record(vec![
                    ("count".to_owned(), ScopeValue::Int(7)),
                    ("flag".to_owned(), ScopeValue::Bool(true)),
                ]),
            ]),
        }
    );

    assert!(scope.deliver_to_session(&mut receiver, &messages[2]).unwrap());
    assert_eq!(state_text(&receiver), "[1, {count: 7, flag: true}]");
}

#[test]
fn events_send_enforces_thirty_two_message_queue_cap_without_wasting_tokens() {
    let bytes = scope_strings();
    let scope = DocumentScope::with_clock(0.0);
    let mut sender = Session::open(scope_document(&bytes), Trust::App).unwrap();
    assert!(scope.attach(&mut sender));

    for i in 0..40 {
        sender
            .step(&[Event::Handler(
                "relay",
                &[Input::Text("msg"), Input::Int(i)],
            )])
            .unwrap();
    }
    assert_eq!(scope.pending_messages(), 32);
    assert_eq!(scope.available_tokens(0.0), 32.0);

    let first_batch = scope.take_messages();
    assert_eq!(first_batch.len(), 32);
    assert_eq!(first_batch[0].payload, ScopeValue::Int(0));
    assert_eq!(first_batch[31].payload, ScopeValue::Int(31));

    for i in 0..32 {
        sender
            .step(&[Event::Handler(
                "relay",
                &[Input::Text("msg"), Input::Int(100 + i)],
            )])
            .unwrap();
    }
    assert_eq!(scope.pending_messages(), 32);
    assert_eq!(scope.available_tokens(0.0), 0.0);

    let second_batch = scope.take_messages();
    assert_eq!(second_batch.len(), 32);
    assert_eq!(second_batch[0].payload, ScopeValue::Int(100));
    assert_eq!(second_batch[31].payload, ScopeValue::Int(131));

    sender
        .step(&[Event::Handler(
            "relay",
            &[Input::Text("msg"), Input::Int(999)],
        )])
        .unwrap();
    assert_eq!(scope.pending_messages(), 0);
}

#[test]
fn token_bucket_limits_burst_to_sixty_four_and_refills_at_thirty_two_per_second() {
    let bytes = scope_strings();
    let scope = DocumentScope::with_clock(0.0);
    let mut session = Session::open(scope_document(&bytes), Trust::App).unwrap();
    assert!(scope.attach(&mut session));

    for i in 0..64 {
        session
            .step(&[Event::Handler("log", &[Input::Int(i)])])
            .unwrap();
    }
    assert_eq!(scope.entries().len(), 64);

    session
        .step(&[Event::Handler("log", &[Input::Int(64)])])
        .unwrap();
    session
        .step(&[Event::Handler(
            "relay",
            &[Input::Text("blocked"), Input::Int(1)],
        )])
        .unwrap();
    assert_eq!(scope.entries().len(), 64);
    assert_eq!(scope.pending_messages(), 0);

    session
        .step(&[
            Event::Clock(0.25),
            Event::Handler("relay", &[Input::Text("open"), Input::Int(1)]),
        ])
        .unwrap();
    assert_eq!(scope.pending_messages(), 1);
    for i in 0..8 {
        session
            .step(&[Event::Handler("log", &[Input::Int(100 + i)])])
            .unwrap();
    }
    assert_eq!(scope.entries().len(), 71);

    scope.clear();
    let _ = scope.take_messages();
    session.step(&[Event::Clock(10.0)]).unwrap();
    for i in 0..70 {
        session
            .step(&[Event::Handler("log", &[Input::Int(i)])])
            .unwrap();
    }
    assert_eq!(scope.entries().len(), 64);
}

#[test]
fn journal_print_validates_external_size_truncates_utf8_and_evicts_ring_buffer() {
    let bytes = scope_strings();
    let scope = DocumentScope::with_clock(0.0);
    let mut session = Session::open_with_environment(
        scope_document(&bytes),
        Trust::App,
        &[],
        &[],
        Environment::default().with_document_scope(scope.clone()),
    )
    .unwrap();
    assert_eq!(scope.attached_count(), 0);

    let too_large = "x".repeat(4_081);
    session
        .step(&[Event::Handler("log", &[Input::Text(&too_large)])])
        .unwrap();
    assert!(scope.entries().is_empty());
    assert_eq!(scope.available_tokens(0.0), 64.0);

    let exact_limit = "x".repeat(4_080);
    session
        .step(&[Event::Handler("log", &[Input::Text(&exact_limit)])])
        .unwrap();
    assert_eq!(scope.entries(), vec!["x".repeat(2_048)]);

    let euros = "\u{20AC}".repeat(700);
    let emojis = format!("a{}", "😀".repeat(512));
    let cjk = format!("a{}", "中".repeat(683));
    session
        .step(&[Event::Handler("log", &[Input::Text(&euros)])])
        .unwrap();
    session
        .step(&[Event::Handler("log", &[Input::Text(&emojis)])])
        .unwrap();
    session
        .step(&[Event::Handler("log", &[Input::Text(&cjk)])])
        .unwrap();
    let entries = scope.entries();
    assert_eq!(entries[1], "\u{20AC}".repeat(682));
    assert_eq!(entries[1].len(), 2_046);
    assert_eq!(entries[2], format!("a{}", "😀".repeat(511)));
    assert_eq!(entries[2].len(), 2_045);
    assert_eq!(entries[3], format!("a{}", "中".repeat(682)));
    assert_eq!(entries[3].len(), 2_047);

    scope.clear();
    assert!(scope.entries().is_empty());

    let mut now = 2.0;
    for i in 0..140 {
        if i % 32 == 0 {
            now += 2.0;
            scope.set_clock(now);
        }
        let label = format!("entry-{i}");
        session
            .step(&[Event::Handler("log", &[Input::Text(&label)])])
            .unwrap();
    }
    let ring = scope.entries();
    assert_eq!(ring.len(), 128);
    assert_eq!(ring.first().map(String::as_str), Some("entry-12"));
    assert_eq!(ring.last().map(String::as_str), Some("entry-139"));
}

#[test]
fn deferred_delivery_queues_reentrant_messages_for_next_flush_and_skips_missing_handlers() {
    let bytes = bytes_with_strings(&[
        "",
        "seen",
        "events.send",
        "message",
        "ping",
        "pong",
        "start",
    ]);
    let mut responder_doc = decode(&bytes, DecodeProfile::Bundled).unwrap();
    responder_doc.functions = vec![StringId(2)];
    responder_doc.program.instructions = vec![
        Instruction::Slot(SlotId(0)),
        Instruction::Local(0),
        Instruction::Push(Value::String(StringId(4))),
        Instruction::Push(Value::String(StringId(5))),
        Instruction::Local(1),
    ];
    responder_doc.program.expressions = vec![
        TableRange { start: 0, count: 1 },
        TableRange { start: 1, count: 1 },
        TableRange { start: 2, count: 1 },
        TableRange { start: 3, count: 1 },
        TableRange { start: 4, count: 1 },
    ];
    responder_doc.program.arguments = vec![ExprId(2), ExprId(4), ExprId(3), ExprId(4)];
    responder_doc.program.operations = vec![
        ActionOp::Set(SlotId(0), ExprId(1)),
        ActionOp::Host(HostCall {
            function: 0,
            arguments: TableRange { start: 2, count: 2 },
        }),
        ActionOp::Host(HostCall {
            function: 0,
            arguments: TableRange { start: 0, count: 2 },
        }),
    ];
    responder_doc.program.actions = vec![
        Action {
            ops: TableRange { start: 0, count: 2 },
            exclusive: false,
        },
        Action {
            ops: TableRange { start: 2, count: 1 },
            exclusive: false,
        },
    ];
    responder_doc.handlers = vec![
        Handler {
            name: StringId(3),
            parameters: 2,
            action: ActionId(0),
        },
        Handler {
            name: StringId(6),
            parameters: 2,
            action: ActionId(1),
        },
    ];

    let mut silent_doc = decode(&bytes, DecodeProfile::Bundled).unwrap();
    silent_doc.functions.clear();
    silent_doc.program.instructions = vec![Instruction::Slot(SlotId(0))];
    silent_doc.program.expressions = vec![TableRange { start: 0, count: 1 }];

    let scope = DocumentScope::with_clock(0.0);
    let mut responder = Session::open(responder_doc, Trust::App).unwrap();
    let mut silent = Session::open(silent_doc, Trust::App).unwrap();
    assert!(scope.attach(&mut responder));
    assert!(scope.attach(&mut silent));

    responder
        .step(&[Event::Handler(
            "start",
            &[Input::Text("ignored"), Input::Int(9)],
        )])
        .unwrap();
    assert_eq!(scope.pending_messages(), 1);
    assert_eq!(state_text(&responder), "");

    let first_pass = scope
        .flush_sessions(&mut [&mut responder, &mut silent])
        .unwrap();
    assert_eq!(first_pass, 1);
    assert_eq!(state_text(&responder), "ping");
    assert_eq!(state_text(&silent), "");
    assert_eq!(scope.pending_messages(), 1);

    let second_pass = scope
        .flush_sessions(&mut [&mut responder, &mut silent])
        .unwrap();
    assert_eq!(second_pass, 1);
    assert_eq!(state_text(&responder), "pong");
    assert_eq!(scope.pending_messages(), 1);
}

#[test]
fn detach_clears_host_provided_scope_so_following_journal_writes_nothing() {
    let bytes = scope_strings();
    let scope = DocumentScope::new();
    let mut host = TestHost;
    let session = Session::open_with_environment(
        scope_document(&bytes),
        Trust::App,
        &[],
        &[],
        Environment::default().with_document_scope(scope.clone()),
    )
    .unwrap();
    let mut page = Page::open(session, surface(10.0), &mut host).unwrap();
    assert!(scope.attach_page(&mut page));

    page.step(
        &[Event::Handler("log", &[Input::Text("attached")])],
        &[],
        surface(10.0),
        &mut host,
    )
    .unwrap();
    assert_eq!(scope.entries(), vec!["attached"]);

    scope.clear();
    assert!(scope.entries().is_empty());

    scope.detach_page(&mut page);
    assert!(page.document_scope().is_none());
    assert!(page.session().active_document_scope().is_none());

    page.step(
        &[Event::Handler("log", &[Input::Text("detached")])],
        &[],
        surface(11.0),
        &mut host,
    )
    .unwrap();
    assert!(scope.entries().is_empty());
}

#[test]
fn refreshing_with_an_unscoped_environment_clears_the_library_scope() {
    let bytes = scope_strings();
    let scope = DocumentScope::new();
    let mut session = Session::open_with_environment(
        scope_document(&bytes),
        Trust::App,
        &[],
        &[],
        Environment::default().with_document_scope(scope.clone()),
    )
    .unwrap();
    assert_eq!(session.active_document_scope(), Some(&scope));
    session.refresh_environment(Environment::default()).unwrap();
    assert!(session.active_document_scope().is_none());
    session.step(&[Event::Handler("log", &[Input::Text("removed")])]).unwrap();
    assert!(scope.entries().is_empty());
}

#[test]
fn two_pages_with_different_clocks_count_elapsed_time_independently() {
    let bytes = scope_strings();
    let scope = DocumentScope::new();
    let mut host = TestHost;

    let mut first = Page::open(
        Session::open(scope_document(&bytes), Trust::App).unwrap(),
        surface(1000.0),
        &mut host,
    )
    .unwrap();
    let mut second = Page::open(
        Session::open(scope_document(&bytes), Trust::App).unwrap(),
        surface(10.0),
        &mut host,
    )
    .unwrap();
    assert!(scope.attach_page(&mut first));
    assert!(scope.attach_page(&mut second));

    for i in 0..64 {
        first
            .step(
                &[Event::Handler("log", &[Input::Int(i)])],
                &[],
                surface(1000.0),
                &mut host,
            )
            .unwrap();
    }
    first
        .step(
            &[Event::Handler("log", &[Input::Int(64)])],
            &[],
            surface(1000.0),
            &mut host,
        )
        .unwrap();
    assert_eq!(scope.entries().len(), 64);

    second
        .step(
            &[Event::Handler("relay", &[Input::Text("blocked"), Input::Int(0)])],
            &[],
            surface(10.0),
            &mut host,
        )
        .unwrap();
    assert_eq!(scope.pending_messages(), 0);

    for i in 0..33 {
        second
            .step(
                &[Event::Handler("relay", &[Input::Text("refilled"), Input::Int(i)])],
                &[],
                surface(11.0),
                &mut host,
            )
            .unwrap();
    }
    assert_eq!(scope.pending_messages(), 32);
    let _ = scope.take_messages();

    first
        .step(
            &[Event::Handler("relay", &[Input::Text("no-double"), Input::Int(1)])],
            &[],
            surface(1001.0),
            &mut host,
        )
        .unwrap();
    assert_eq!(scope.pending_messages(), 0);

    let scope_idle = DocumentScope::new();
    let mut page_a = Page::open(
        Session::open(scope_document(&bytes), Trust::App).unwrap(),
        surface(1000.0),
        &mut host,
    )
    .unwrap();
    let mut page_b = Page::open(
        Session::open(scope_document(&bytes), Trust::App).unwrap(),
        surface(10.0),
        &mut host,
    )
    .unwrap();
    assert!(scope_idle.attach_page(&mut page_a));
    assert!(scope_idle.attach_page(&mut page_b));
    for i in 0..64 {
        page_a
            .step(
                &[Event::Handler("log", &[Input::Int(i)])],
                &[],
                surface(1000.0),
                &mut host,
            )
            .unwrap();
    }
    page_b
        .step(
            &[Event::Handler("relay", &[Input::Text("after-one-sec"), Input::Int(1)])],
            &[],
            surface(11.0),
            &mut host,
        )
        .unwrap();
    assert_eq!(scope_idle.pending_messages(), 1);

    let session_scope = DocumentScope::new();
    let mut s1 = Session::open(scope_document(&bytes), Trust::App).unwrap();
    let mut s2 = Session::open(scope_document(&bytes), Trust::App).unwrap();
    assert!(session_scope.attach(&mut s1));
    assert!(session_scope.attach(&mut s2));
    s1.step(&[Event::Clock(1000.0)]).unwrap();
    s2.step(&[Event::Clock(10.0)]).unwrap();
    for i in 0..64 {
        s1.step(&[Event::Handler("log", &[Input::Int(i)])]).unwrap();
    }
    s2.step(&[
        Event::Clock(11.0),
        Event::Handler("relay", &[Input::Text("session-ok"), Input::Int(1)]),
    ])
    .unwrap();
    assert_eq!(session_scope.pending_messages(), 1);
}
