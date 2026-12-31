use crate::page::*;
use loom_compiler::{Action, ActionOp, AwaitSite, Document, Expr, Handler, Instr, Node, NodeKind, Overlap, Value, libraries::Libraries};
use loom_runtime::{
    environment::Environment,
    host::{Binding, Kind},
    model::Trust,
    session::{Event, OpenError, Session},
};
use std::collections::{BTreeMap, HashSet};

const API: &str = r#"{"name":"api","summary":"","functions":[
    {"name":"fetch","parameters":["id"],"kind":"async","access":"public","summary":""},
    {"name":"send","parameters":["amount"],"kind":"async","access":"user","summary":""},
    {"name":"confirm","parameters":["event","title","text"],"kind":"action","access":"user","summary":""},
    {"name":"confirm","parameters":["title","text"],"kind":"async","access":"user","summary":""},
    {"name":"note","parameters":["value"],"kind":"action","access":"public","summary":""}
]}"#;

fn bindings() -> Vec<Binding<'static>> {
    vec![
        binding("api.fetch", Kind::Async, Trust::Untrusted, [1, 1]),
        binding("api.send", Kind::Async, Trust::User, [1, 1]),
        binding("api.confirm", Kind::Async, Trust::User, [2, 2]),
        binding("api.confirm", Kind::Action, Trust::User, [3, 3]),
        binding("api.note", Kind::Action, Trust::Untrusted, [1, 1]),
    ]
}

fn libraries() -> Libraries {
    declared(&[API])
}

fn document(source: &str) -> Document {
    compiled(source, &libraries()).unwrap_or_else(|message| panic!("{message}: {source}")).document
}

fn open(document: &Document, trust: Trust) -> Page {
    let named: Vec<_> = bindings().into_iter().filter(|binding| document.functions.iter().any(|name| &**name == binding.name)).collect();
    Page::open(document, trust, &[], &named, Environment::default())
}

fn page(source: &str) -> Page {
    open(&document(source), Trust::App)
}

#[test]
fn an_action_does_the_same_before_and_after_it_waits() {
    for prefix in ["", "await api.fetch(0);"] {
        let mut page = page(&format!(
            r#"import api
state total = 0
state rows = [1, 2]
state item = ["n": 0]
state enabled = false
on go() {{
    {prefix}
    var n = 0; n = 2; n += 3; total = n; total += 1
    rows.append(9); rows.remove(at: 0); rows[0] = total; item.n = n; enabled.toggle()
    let clock = after(10) {{ total = -1 }}; clock.cancel()
    api.note(total); emit("seen", rows, item.n, enabled)
}}
Text("ok")"#
        ));
        page.handle("go", &[]);
        if !prefix.is_empty() {
            assert!(page.performed().is_empty() && page.emitted().is_empty());
            let call = page.call();
            page.reply(&call, 0);
        }
        assert_eq!(page.performed(), [("api.note".into(), vec![6.into()])]);
        assert_eq!(page.emitted(), [("seen".into(), vec![list([6, 9]), 5.into(), true.into()])]);
        assert_eq!(page.session.timers().len(), 0);
        page.clock(20.0);
        assert_eq!(page.value("total"), 6.into());
    }
}

#[test]
fn each_await_goes_on_with_the_locals_of_its_row() {
    let mut page = page(
        r#"import api
state items = ["alpha", "beta"]
state out = ""
VStack {
    for item, idx in items {
        Button(item) {
            let captured = item
            var sum = idx * 10
            let ok = await api.confirm("Go", captured)
            if ok {
                let a = await api.fetch(sum + 1)
                sum += a
                let b = await api.fetch(sum + 2)
                out = "\(captured):\(idx):\(sum):\(b)"
            }
        }.id("row_\(idx)")
    }
}"#,
    );
    page.tap("row_1");
    assert_eq!(page.waiting(), 1);
    let call = page.call();
    assert_eq!((call.name.as_str(), &call.arguments[1]), ("api.confirm", &"beta".into()));
    page.reply(&call, true);
    let call = page.call();
    assert_eq!(call.arguments, [11.into()]);
    page.reply(&call, 5);
    let call = page.call();
    assert_eq!(call.arguments, [17.into()]);
    page.reply(&call, 99);
    assert_eq!(page.waiting(), 0);
    assert_eq!(page.value("out"), "beta:1:15:99".into());
}

#[test]
fn typed_locals_around_an_await_use_the_types_of_their_module() {
    let module = r#"import api
export type Pick { label: string }
component Picker(selected) {
    Button("pick") {
        let next: Pick = await api.fetch(1)
        let shown: Pick = ["label": next.label + "!"]
        selected = shown.label
    }.id("pick")
}"#;
    let source = "import api\nimport ui from \"./ui.loom\"\nstate chosen = \"\"\nVStack { ui.Picker(selected: $chosen) }";
    let mut page = open(&built_with(source, None, &[("./ui.loom", module)], &libraries()).unwrap().0.document, Trust::App);
    page.tap("pick");
    let call = page.call();
    page.reply(&call, record([("label", "A".into())]));
    assert_eq!(page.value("chosen"), "A!".into());
}

#[test]
fn timers_work_after_an_await_and_in_an_exclusive_handler() {
    let mut page = page(
        "import api
state count = 0
on go() {
    let base = await api.fetch(0)
    let clock = every(0.02) { count += 1000 }
    clock.cancel()
    after(0.02) { count += base }
}
exclusive on once(amount) {
    var local = amount
    let timer = after(0.02) { count += local }
    local = 999
}
Text(\"ok\")",
    );
    page.handle("go", &[]);
    let call = page.call();
    page.reply(&call, 5);
    page.handle("once", &[30.into()]);
    page.clock(1.0);
    assert_eq!(page.value("count"), 35.into());
    let message = compiled("import api\non go() { after(1) { await api.fetch(1) } }\nText(\"ok\")", &libraries()).err().unwrap();
    assert!(message.contains("await is not allowed in a timer"), "{message}");
    let nested = "import api\nfunc refresh() { await api.fetch(1) }\non go() { after(1) { refresh() } }\nText(\"ok\")";
    let message = compiled(nested, &libraries()).err().unwrap();
    assert!(message.contains("await is not allowed in a timer"), "{message}");
}

#[test]
fn a_timer_keeps_its_locals_after_loops_and_calls() {
    let mut page = page(
        "state total = 0
state afterLoop = 0
state afterCall = 0
state nested = 0
func add(amount) {
    let next = total + amount
    total = next
}
on loop() {
    for value in [3, 4] { total += value }
    after(1) {
        let next = total + 1
        afterLoop = next
    }
}
on call() {
    add(5)
    let timer = after(1) {
        let next = total + 1
        afterCall = next
        after(1) {
            let last = next + 1
            nested = last
        }
    }
}
Text(\"ok\")",
    );
    page.handle("loop", &[]);
    page.clock(1.0);
    assert_eq!(page.value("afterLoop"), 8.into());
    page.handle("call", &[]);
    page.clock(2.0);
    assert_eq!((page.value("afterCall"), page.value("nested")), (13.into(), 0.into()));
    page.clock(3.0);
    assert_eq!(page.value("nested"), 14.into());
    let module = r#"import haptic
export component Tap(items) {
    Button("tap") {
        for item in items { emit("item", item) }
        after(1) { haptic.tap("generic") }
    }
}"#;
    let haptic = r#"{"name":"haptic","summary":"","functions":[{"name":"tap","parameters":["kind"],"kind":"action","access":"public","summary":""}]}"#;
    let mut libraries = Libraries::standard();
    if libraries.function("haptic.tap").is_none() {
        libraries = declared(&[haptic]);
    }
    assert!(built_with("import \"./ui.loom\"\nTap(items: [1])", None, &[("./ui.loom", module)], &libraries).is_ok());
}

#[test]
fn the_body_of_a_timer_may_call_actions_and_loop() {
    let mut page = page(
        r#"state hits = 0
state total = 0
func bump() { hits += 1 }
on start() {
    let base = 10
    after(1) { bump(); total += base }
    debounce("search", 1) { bump() }
    var runs = 0
    throttle("save", 1) { runs += 1; bump() }
    total = runs
    after(1) { for value in [3, 4] { total += value + base } }
}
Text("ok")"#,
    );
    page.handle("start", &[]);
    assert_eq!(page.value("hits"), 1.into());
    page.clock(1.0);
    assert_eq!((page.value("hits"), page.value("total")), (3.into(), 38.into()));
}

#[test]
fn the_handle_of_a_timer_may_have_the_name_of_its_delay_or_key() {
    let mut page = page(
        "state count = 0
exclusive on start(delay, key) {
    let delay = after(delay) { count += 1 }
    let key = debounce(key, 0.02) { count += 10 }
}
Text(\"ok\")",
    );
    page.handle("start", &[0.05.into(), "save".into()]);
    assert_eq!(page.session.timers().len(), 2);
    page.clock(1.0);
    assert_eq!(page.value("count"), 11.into());
}

#[test]
fn cancelling_the_waits_of_a_page_keeps_the_handler_that_runs() {
    let mut page = page(
        "import time
import api
exclusive on load() {
    time.cancelAwaits()
    let _ = await api.fetch(1)
}
Text(\"ok\")",
    );
    page.handle("load", &[]);
    let first = page.call();
    page.handle("load", &[]);
    assert!(page.calls().is_empty() && page.cancelled().is_empty());
    assert!(page.session.awaiting(first.request, 0));
    page.session.cancel_awaits();
    assert!(!page.session.awaiting(first.request, 0));
    page.handle("load", &[]);
    assert_eq!(page.calls().len(), 1);
}

#[test]
fn a_continuation_of_a_document_stops_at_255_locals() {
    let site = AwaitSite { timeout: -1, waits: false, result_local: -1, resume: 1, catch_local: -1, on_error: -1 };
    let suspend = ActionOp::AwaitHost { function: 0, args: vec![0], site };
    let bind = ActionOp::Bind { expr: 0 };
    let mut document = document("import api\nstate reached = 0\non go() { await api.fetch(1) }\nText(\"\")");
    document.exprs = vec![Expr::new(vec![Instr::Push(1.into())])];
    document.actions = vec![
        Action { ops: vec![bind.clone(); 254].into_iter().chain([suspend.clone()]).collect(), overlap: Overlap::Exclusive },
        Action { ops: vec![bind.clone(), ActionOp::Set { slot: 0, expr: 0 }, bind, suspend], overlap: Overlap::Together },
    ];
    document.nodes = vec![Node::new(NodeKind::Text, vec![], vec![])];
    document.root = 0;
    document.handlers = vec![Handler { name: "go".into(), parameters: 0, action: 0 }];
    let mut page = open(&document, Trust::User);
    for _ in 0..2 {
        page.handle("go", &[]);
        let call = page.call();
        page.reply(&call, Value::Null);
        assert!(page.calls().is_empty());
        assert_eq!(page.value("reached"), 1.into());
        assert_eq!(page.waiting(), 0);
    }
}

#[test]
fn replies_are_taken_in_the_order_they_come() {
    let mut page = page(
        "import api
state order = []
on run(id) {
    let v = await api.fetch(id)
    order.append(v)
}
Text(\"ok\")",
    );
    let calls = [1, 2, 3].map(|id| {
        page.handle("run", &[id.into()]);
        page.call()
    });
    assert_eq!(page.waiting(), 3);
    for (call, answer) in [(1, "second"), (2, "third"), (0, "first")] {
        page.reply(&calls[call], answer);
    }
    assert_eq!(page.waiting(), 0);
    assert_eq!(page.value("order"), list(["second", "third", "first"]));
}

#[test]
fn an_await_inside_branches_and_loops_goes_on_where_it_stopped() {
    let mut page = page(
        r#"import api
state list = [1, 2, 3]
state trace = []
on go() {
    for x, i in list {
        if x == 2 {
            list.append(99)
            for y in [4, 5] {
                let v = await api.fetch(x + y)
                trace.append("nested:\(i):\(v)")
            }
        } else {
            let v = await api.fetch(x)
            trace.append("flat:\(i):\(v)")
        }
    }
    trace.append("done")
}
Text("ok")"#,
    );
    page.handle("go", &[]);
    let mut asked = vec![];
    while page.waiting() > 0 {
        let call = page.call();
        let id = call.arguments[0].as_int().unwrap();
        asked.push(id);
        page.reply(&call, id * 10);
    }
    assert_eq!(asked, [1, 6, 7, 3]);
    assert_eq!(page.value("trace"), list(["flat:0:10", "nested:1:60", "nested:1:70", "flat:2:30", "done"]));
    assert_eq!(page.value("list"), list([1, 2, 3, 99]));
}

#[test]
fn a_cancelled_call_ignores_its_late_reply_and_the_second_reply_of_a_call_is_ignored() {
    let mut page = page(
        r#"import api
state value = "initial"
state hits = 0
on run() {
    try {
        value = await api.fetch(1)
        hits += 1
    } catch err {
        value = "err:" + str(err)
        hits += 100
    }
}
Text(value)"#,
    );
    page.handle("run", &[]);
    let first = page.call();
    page.session.cancel_awaits();
    assert_eq!(page.waiting(), 0);
    page.reply(&first, "late");
    page.answer(&first, Err("lateErr".into()));
    assert_eq!(page.value("value"), "initial".into());
    page.handle("run", &[]);
    let call = page.call();
    assert_ne!(call.request, first.request);
    page.reply(&call, "first");
    page.reply(&call, "second");
    page.answer(&call, Err("lateError".into()));
    assert_eq!((page.value("value"), page.value("hits")), ("first".into(), 1.into()));
}

#[test]
fn a_call_times_out_after_its_own_time_the_default_or_at_once() {
    let mut page = page(
        r#"import api
state status = ""
on runPerCall() {
    try { let v = await(timeout: 0.04) api.fetch(1); status = "ok:" + str(v) } catch err { status = "err:" + str(err) }
}
on runDefault() {
    try { let v = await api.fetch(2); status = "ok:" + str(v) } catch err { status = "default:" + str(err) }
}
on runZero() {
    try { let v = await(timeout: 0) api.fetch(3); status = "ok:" + str(v) } catch err { status = "zero:" + str(err) }
}
Text(status)"#,
    );
    page.handle("runPerCall", &[]);
    let call = page.call();
    page.clock(0.03);
    assert_eq!(page.waiting(), 1);
    page.clock(0.04);
    assert_eq!(page.value("status"), "err:timeout".into());
    assert_eq!((page.waiting(), page.cancelled()), (0, vec![call.request]));
    page.reply(&call, "tooLate");
    assert_eq!(page.value("status"), "err:timeout".into());
    page.session.set_default_await_timeout(0.04).unwrap();
    page.handle("runDefault", &[]);
    page.clock(0.08);
    assert_eq!(page.value("status"), "default:timeout".into());
    page.handle("runZero", &[]);
    assert_eq!(page.value("status"), "zero:timeout".into());
    assert_eq!(page.waiting(), 0);
}

#[test]
fn only_a_page_of_the_app_may_wait_without_a_time_limit() {
    let source = r#"import api
state status = ""
on go() {
    try { let v = await api.fetch(1); status = "ok:" + str(v) } catch err { status = "err:" + str(err) }
}
on both() {
    try { let v = await all(api.fetch(1), api.fetch(2)); status = "all:" + str(v[0]) + str(v[1]) } catch err { status = "err:" + str(err) }
}
Text(status)"#;
    let mut page = page(source);
    page.session.set_default_await_timeout(0.04).unwrap();
    page.handle("go", &[]);
    let call = page.call();
    page.session.waive_timeout(call.request);
    page.clock(5.0);
    assert_eq!((page.value("status"), page.waiting()), ("".into(), 1));
    page.reply(&call, "late");
    assert_eq!(page.value("status"), "ok:late".into());
    page.handle("both", &[]);
    let calls = page.calls();
    page.session.waive_timeout(calls[0].request);
    page.clock(10.0);
    assert_eq!(calls.len(), 2);
    page.reply(&calls[0], "a");
    page.reply(&calls[1], "b");
    assert_eq!(page.value("status"), "all:ab".into());
    let mut user = open(&document(source), Trust::User);
    user.session.set_default_await_timeout(0.04).unwrap();
    user.handle("go", &[]);
    let call = user.call();
    user.session.waive_timeout(call.request);
    user.clock(5.0);
    assert_eq!(user.value("status"), "err:timeout".into());
    assert_eq!(user.cancelled(), [call.request]);
}

#[test]
fn a_page_that_is_not_trusted_waits_for_few_calls_and_starts_few_in_a_row() {
    let document = document(
        "import api
state errors = []
on start(n) {
    try {
        let _ = await api.fetch(n)
    } catch err {
        errors.append(err)
    }
}
Text(\"ok\")",
    );
    for (trust, started, most) in [(Trust::Untrusted, 10, 8), (Trust::User, 34, 32)] {
        let mut page = open(&document, trust);
        for n in 0..started {
            page.handle("start", &[n.into()]);
        }
        assert_eq!(page.waiting(), most);
        assert_eq!(page.value("errors"), list(["limit", "limit"]));
    }
    let mut page = open(&document, Trust::User);
    for n in 0..45 {
        page.handle("start", &[n.into()]);
        if page.waiting() >= 20 {
            page.session.cancel_awaits();
        }
    }
    assert_eq!(page.value("errors"), list(["rate"; 5]));
}

#[test]
fn an_exclusive_action_of_a_row_that_left_does_not_block_the_row_in_its_place() {
    let mut page = page(
        r#"import api
state items = [1, 2, 3]
List { for item in items key item { Button("Open", exclusive: true) { await api.fetch(item) }.id("open-\(item)") } }"#,
    );
    let lists: Vec<_> = page.session.instances().iter().filter(|instance| page.session.lazy_rows(instance.identity).is_some()).map(|instance| instance.identity).collect();
    page.session.step(&[Event::Rows(lists[0], 0..1)]).unwrap();
    page.tap("open-1");
    assert_eq!(page.call().arguments, [1.into()]);
    page.tap("open-1");
    assert!(page.calls().is_empty());
    page.session.step(&[Event::Rows(lists[0], 2..3)]).unwrap();
    assert!(page.find("open-1").is_none());
    page.tap("open-3");
    assert_eq!(page.call().arguments, [3.into()]);
    page.tap("open-3");
    assert!(page.calls().is_empty());
}

#[test]
fn an_exclusive_handler_is_free_again_however_it_ends() {
    let mut page = page(
        r#"import api
state starts = 0
state finishes = 0
exclusive on guarded() {
    starts += 1
    let a = await api.fetch(1)
    let b = await api.fetch(a)
    finishes += b
}
on unguarded() {
    starts += 1
    let a = await api.fetch(2)
    finishes += a
}
VStack {
    Button("A", exclusive: true) {
        starts += 1
        let v = await api.fetch(10)
        finishes += v
    }.id("btnA")
    Button("B", exclusive: true) {
        starts += 1
        let v = await api.fetch(20)
        finishes += v
    }.id("btnB")
}"#,
    );
    page.handle("guarded", &[]);
    let call = page.call();
    page.handle("guarded", &[]);
    page.handle("guarded", &[]);
    assert_eq!(page.value("starts"), 1.into());
    page.reply(&call, 3);
    let call = page.call();
    page.handle("guarded", &[]);
    assert_eq!(page.value("starts"), 1.into());
    page.reply(&call, 7);
    assert_eq!((page.value("finishes"), page.waiting()), (7.into(), 0));
    page.handle("guarded", &[]);
    assert_eq!(page.value("starts"), 2.into());
    let call = page.call();
    page.answer(&call, Err("abort".into()));
    assert_eq!(page.waiting(), 0);
    page.handle("guarded", &[]);
    assert_eq!(page.value("starts"), 3.into());
    page.session.cancel_awaits();
    page.tap("btnA");
    page.tap("btnA");
    page.tap("btnB");
    assert_eq!((page.value("starts"), page.waiting()), (5.into(), 2));
    page.session.cancel_awaits();
    page.handle("unguarded", &[]);
    page.handle("unguarded", &[]);
    assert_eq!((page.value("starts"), page.waiting()), (7.into(), 2));
}

#[test]
fn an_animation_lasts_over_an_await_and_belongs_to_its_own_change() {
    let mut page = page(
        "import api
state step = 0
on go() {
    withAnimation(0.3) {
        step = 1
        let v = await api.fetch(1)
        step = v
    }
}
Text(\"\\(step)\")",
    );
    page.handle("go", &[]);
    assert_eq!((page.session.animation_ms(), page.value("step")), (300, 1.into()));
    let call = page.call();
    page.reply(&call, 2);
    assert_eq!((page.session.animation_ms(), page.value("step")), (300, 2.into()));
    page.set("step", 3);
    assert_eq!(page.session.animation_ms(), 0);
}

#[test]
fn a_sleep_ends_with_true_or_with_its_timeout() {
    let mut page = open(
        &document(
            r#"import time
state done = false
state cancelled = false
on fast() {
    let ok = await time.sleep(25)
    done = ok
}
on slow() {
    try {
        let _ = await(timeout: 0.03) time.sleep(5000)
    } catch err {
        cancelled = err == "timeout"
    }
}
Text("ok")"#,
        ),
        Trust::Untrusted,
    );
    page.handle("fast", &[]);
    page.clock(0.024);
    assert_eq!(page.value("done"), false.into());
    page.clock(0.025);
    assert_eq!(page.value("done"), true.into());
    page.handle("slow", &[]);
    page.clock(0.06);
    assert_eq!((page.value("cancelled"), page.waiting()), (true.into(), 0));
}

fn operations(document: &Document) -> Vec<&ActionOp> {
    fn collect<'a>(ops: &'a [ActionOp], out: &mut Vec<&'a ActionOp>) {
        for op in ops {
            out.push(op);
            match op {
                ActionOp::Animate { ops, .. } => collect(ops, out),
                ActionOp::IfElse { then, otherwise, .. } => {
                    collect(then, out);
                    collect(otherwise, out);
                }
                _ => {}
            }
        }
    }
    let mut out = vec![];
    document.actions.iter().for_each(|action| collect(&action.ops, &mut out));
    out
}

fn waits(document: &Document) -> Vec<(&str, &[i32], &AwaitSite)> {
    operations(document)
        .into_iter()
        .filter_map(|op| match op {
            ActionOp::AwaitHost { function, args, site } => Some((&*document.functions[*function as usize], args.as_slice(), site)),
            ActionOp::AwaitGroup { site, .. } => Some(("", [].as_slice(), site)),
            _ => None,
        })
        .collect()
}

fn count(document: &Document, wanted: fn(&ActionOp) -> bool) -> usize {
    operations(document).into_iter().filter(|op| wanted(op)).count()
}

#[test]
fn an_await_keeps_its_arguments_its_timeout_and_the_places_it_goes_on() {
    let document = document(
        r#"import api
state status = ""
Button("Go") {
    let ok = await api.confirm("Title", "Body")
    if ok {
        let r = await(timeout: 15) api.send(42)
        status = r.ok ? "sent" : r.error
    }
}"#,
    );
    assert_eq!(document.encoded().unwrap()[4], 7);
    let found = waits(&document);
    let [(confirm, title, first), (send, amount, second)] = found[..] else { panic!("{found:?}") };
    assert_eq!((confirm, title.len(), send, amount.len()), ("api.confirm", 2, "api.send", 1));
    assert!(first.timeout == -1 && first.result_local >= 0 && first.resume >= 0);
    assert!(second.timeout >= 0 && second.result_local >= 0 && second.resume >= 0);
}

#[test]
fn an_await_whose_result_is_unused_still_goes_on_times_out_and_fails() {
    for call in ["api.fetch(1)", "all(api.fetch(1), api.fetch(2))", "race(api.fetch(1), api.fetch(2))"] {
        for local in ["", "let value = "] {
            let document = document(&format!(
                "import api\non load {{ try {{ {local}await(timeout: 4) {call}; emit(\"done\") }} catch {{ emit(\"failed\") }} }}\nText(\"\")"
            ));
            let found = waits(&document);
            let [(_, _, site)] = found[..] else { panic!("{found:?}") };
            assert_eq!(site.result_local >= 0, !local.is_empty(), "{call}");
            assert!(site.timeout >= 0 && site.resume >= 0 && site.on_error >= 0, "{call}");
        }
    }
}

#[test]
fn an_action_and_an_async_function_of_one_name_are_told_apart() {
    let mut page = page(
        r#"import api
state status = ""
on confirmed(ok) {
    status = ok ? "legacy" : "no"
}
VStack {
    Button("Legacy") { api.confirm("confirmed", "T", "B") }.id("legacy")
    Button("Async") {
        let ok = await api.confirm("T", "B")
        status = ok ? "async" : "no"
    }.id("async")
}"#,
    );
    page.tap("legacy");
    assert_eq!(page.performed(), [("api.confirm".into(), vec!["confirmed".into(), "T".into(), "B".into()])]);
    assert!(page.calls().is_empty());
    page.tap("async");
    assert!(page.performed().is_empty());
    let call = page.call();
    assert_eq!(call.arguments, ["T".into(), "B".into()]);
    page.reply(&call, true);
    assert_eq!(page.value("status"), "async".into());
}

#[test]
fn a_document_without_an_await_keeps_the_first_format() {
    let plain = document("import api\nstate n = 0\nButton(\"Tap\") {\n    n += 1\n    api.note(n)\n}");
    assert_eq!(plain.encoded().unwrap()[4], 4);
    let saved = document("state result = 0\nfunc save(value) { result = value }\non go() { save(42) }\nText(\"ok\")");
    assert_eq!(saved.encoded().unwrap()[4], 7);
    let mut page = open(&saved, Trust::App);
    page.handle("go", &[]);
    assert_eq!(page.value("result"), 42.into());
}

#[test]
fn locals_that_live_over_an_await_have_fixed_places() {
    let document = document(
        r#"import api
state out = ""
Button("Go") {
    let prefix = "hi:"
    var acc = 1
    let a = await api.fetch(1)
    acc += a
    let b = await api.fetch(acc)
    out = prefix + str(acc + b)
}"#,
    );
    assert_eq!(count(&document, |op| matches!(op, ActionOp::Bind { .. })), 0);
    for local in [0, 1] {
        assert!(operations(&document).iter().any(|op| matches!(op, ActionOp::SetLocal { index, .. } if *index == local)));
    }
}

#[test]
fn awaits_in_loops_branches_and_operators_become_jumps() {
    let looped = document(
        "import api
state items = [1, 2, 3]
state total = 0
Button(\"Run\") {
    for x, i in items {
        if x > 1 {
            let v = await api.fetch(x + i)
            for y in [10, 20] {
                let w = await api.fetch(v + y)
                total += w
            }
        } else {
            total += 1
        }
    }
}",
    );
    assert_eq!(waits(&looped).len(), 2);
    assert!(count(&looped, |op| matches!(op, ActionOp::Jump { .. })) >= 4);
    let chosen = document(
        "import api
state cond = false
state out = nil
Button(\"Go\") {
    let a = cond && await api.fetch(1)
    let b = cond || await api.fetch(2)
    let c = out ?? await api.fetch(3)
    let d = cond ? await api.fetch(4) : await api.fetch(5)
    out = [a, b, c, d]
}",
    );
    assert_eq!(count(&chosen, |op| matches!(op, ActionOp::IfElse { .. })), 4);
    assert_eq!(waits(&chosen).len(), 5);
    let helpers = document(
        r#"import api
import format
state result = ""
func double(x) = x * 2
func clamped(x) { return min(x, 10) }
func formatted(x) { format.number(x) }
func bump(x) {
    result = formatted(clamped(double(x)))
}
async func loadPair(a, b) {
    let x = await api.fetch(a)
    if x == nil {
        return "empty"
    }
    let y = await api.fetch(b)
    return str(x) + "+" + str(y)
}
VStack {
    Text(formatted(clamped(double(3))))
    Button("Go") {
        bump(4)
        let pair = await loadPair(1, 2)
        result = pair
    }
}"#,
    );
    assert_eq!(waits(&helpers).len(), 2);
}

#[test]
fn an_await_fails_into_the_catch_around_it() {
    let document = document(
        r#"import api
state status = ""
Button("Run") {
    try {
        let a = await api.fetch(1)
        try {
            let b = await api.fetch(a)
            status = str(b)
        } catch innerErr {
            let fallback = await api.fetch(99)
            status = "inner:" + str(innerErr) + ":" + str(fallback)
        }
    } catch outerErr {
        status = "outer:" + str(outerErr)
    }
}"#,
    );
    let found = waits(&document);
    assert_eq!(found.len(), 3);
    assert!(found.iter().all(|(_, _, site)| site.catch_local >= 0 && site.on_error >= 0));
    assert_eq!(found.iter().map(|(_, _, site)| site.on_error).collect::<HashSet<_>>().len(), 2);
    let targets: BTreeMap<_, _> = found
        .iter()
        .map(|(_, args, site)| {
            let argument = match &document.exprs[args[0] as usize].code[..] {
                [Instr::Push(value)] => value.text(),
                _ => "local".into(),
            };
            (argument, site.on_error)
        })
        .collect();
    assert_eq!(targets["1"], targets["99"]);
    assert_ne!(targets["1"], targets["local"]);
}

#[test]
fn an_exclusive_action_and_an_animation_are_kept_around_an_await() {
    let document = document(
        r#"import api
state n = 0
exclusive on refresh(x) {
    withAnimation(0.3) {
        try {
            n = await api.fetch(x)
        } catch {
            n = -1
        }
    }
}
VStack {
    Button("A", exclusive: true) { await api.fetch(1) }
    Text("B").onTap(exclusive: true) { await api.fetch(2) }
    Text("C").reveal(trailing: "Del", exclusive: true) { await api.fetch(3) }
    for x in [1, 2] {
        Text("\(x)")
    }.onMove(exclusive: true) { await api.fetch(from) }
}"#,
    );
    assert_eq!(document.actions.iter().filter(|action| action.overlap == Overlap::Exclusive).count(), 5);
    let animated = |action: &&Action| action.ops.iter().any(|op| matches!(op, ActionOp::Animate { duration: 300, .. }));
    assert!(document.actions.iter().filter(animated).count() >= 2);
    let mut page = open(&document, Trust::App);
    page.handle("refresh", &[7.into()]);
    let call = page.call();
    page.answer(&call, Err("no".into()));
    assert_eq!((page.value("n"), page.session.animation_ms()), ((-1).into(), 300));
}

#[test]
fn a_document_whose_await_points_nowhere_is_refused() {
    let valid = document("import api\nstate n = 0\nButton(\"Go\", exclusive: true) { n = await api.fetch(1) }").encoded().unwrap();
    assert_eq!(valid[4], 7);
    let refused = |bytes: &[u8]| matches!(Session::open_restricted(bytes, Trust::Untrusted, &[], &bindings()[..1]), Err(OpenError::Decode(_)));
    assert!(!refused(&valid));
    let mut older = valid.clone();
    older[4] = 6;
    assert!(refused(&older));
    let site = AwaitSite { timeout: -1, waits: false, result_local: -1, resume: -1, catch_local: -1, on_error: -1 };
    let wait = |site| ActionOp::AwaitHost { function: 0, args: vec![], site };
    for op in [
        ActionOp::Jump { action: 5 },
        wait(AwaitSite { resume: 9, ..site.clone() }),
        wait(AwaitSite { on_error: 9, ..site.clone() }),
        wait(AwaitSite { result_local: 300, ..site }),
    ] {
        let mut broken = document("import api\non go() { await api.fetch(1) }\nText(\"\")");
        broken.actions = vec![Action { ops: vec![op.clone()], overlap: Overlap::Together }];
        assert!(broken.encoded().map_or(true, |bytes| refused(&bytes)), "{op:?}");
    }
}
