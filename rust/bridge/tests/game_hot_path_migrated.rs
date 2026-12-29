#![forbid(unsafe_code)]

use loom_compiler::{
    BinaryOp, Document, Expr, Instr, Options, PropKey, Record, Trust as CompileTrust, Value,
    compile, libraries::Libraries, vm,
};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::{SlotId, Trust},
    session::{Event, Input, Session},
};

fn compile_roundtrip(source: &str) -> (Document, Vec<u8>) {
    let libraries = Libraries::standard();
    let options = Options {
        trust: CompileTrust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let doc = compile(source, &options).unwrap().document;
    let bytes = doc.encoded().unwrap();
    let decoded = decode(&bytes, DecodeProfile::Bundled).unwrap();
    assert_eq!(decoded.tree.nodes.len(), doc.nodes.len());
    assert_eq!(decoded.program.expressions.len(), doc.exprs.len());
    (doc, bytes)
}

fn texts(session: &Session<'_>) -> Vec<String> {
    let values = session.values();
    let mut out = Vec::new();
    for instance in session.instances() {
        let props = instance.properties.slice(session.properties()).unwrap();
        if let Some(prop) = props.iter().rev().find(|p| p.action.is_none() && p.key == PropKey::Text as u16) {
            out.push(values.text(prop.value).unwrap());
        }
    }
    out
}

fn run_handler(session: &mut Session<'_>, name: &str) {
    let doc = session.document();
    let handler = doc
        .handlers
        .iter()
        .find(|h| doc.constants.string(h.name) == Some(name))
        .unwrap();
    session
        .step(&[Event::ActionFor(handler.action, &[], "")])
        .unwrap();
}

#[test]
fn small_pure_functions_inline_without_building_vectors() {
    let (doc, bytes) = compile_roundtrip(
        r#"import v from "loom:vec3"
state a = [1, 2, 3]
VStack { Text("\(v.dot(v.cross(a, [0, 1, 0]), [1, 1, 1]))|\(v.add(a, v.scale(a, 2))[1])") }"#,
    );
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    assert_eq!(texts(&session), ["-2|6"]);
    let top: Vec<&Expr> = doc
        .exprs
        .iter()
        .filter(|e| e.code.iter().any(|op| matches!(op, Instr::Slot(_))))
        .collect();
    assert!(!top.is_empty());
    for expr in top {
        assert!(
            !expr
                .code
                .iter()
                .any(|op| matches!(op, Instr::Apply(_, _) | Instr::MakeList(_)))
        );
    }
    let next = [Input::Int(0), Input::Int(0), Input::Int(1)];
    session
        .step(&[Event::Set(SlotId(0), Input::List(&next))])
        .unwrap();
    assert_eq!(texts(&session), ["-1|0"]);
}

#[test]
fn inlining_keeps_recursion_and_shared_arguments_correct() {
    let (doc, bytes) = compile_roundtrip(
        r#"state n = 5
func down(x) = x <= 0 ? 0 : down(x - 1) + 1
func sq(x) = x * x
func twice(x) = [x, x]
func pick(r) = r.b
VStack { Text("\(down(n))|\(sq(n + 1))|\(twice(n * 2)[1])|\(pick(["a": n, "b": n + 3]))") }"#,
    );
    let session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    assert_eq!(texts(&session), ["5|36|10|8"]);
    assert!(
        doc.exprs
            .iter()
            .any(|e| e.code.iter().any(|op| matches!(op, Instr::Apply(_, _))))
    );
}

#[test]
fn local_access_matches_plain_instructions() {
    let eval = |code: Vec<Instr>, locals: &[Value]| -> Value {
        let expr = Expr::new(code);
        let mut work = 0;
        let mut stack = Vec::new();
        vm::eval_in(&expr, &[], locals, &[], &mut work, &mut stack)
    };
    let local_access = vec![
        Instr::Local(0),
        Instr::Push(Value::Int(1)),
        Instr::Index,
        Instr::Local(1),
        Instr::Field("x".into()),
        Instr::Binary(BinaryOp::Add),
    ];
    let locals = [
        Value::list(vec![Value::Int(10), Value::Int(20)]),
        Value::Record(Record::from_pairs([("x".into(), Value::Int(5))])),
    ];
    assert_eq!(eval(local_access.clone(), &locals), Value::Int(25));
    assert_eq!(
        eval(local_access, &[Value::string("ab"), Value::Null]),
        eval(
            vec![
                Instr::Push(Value::string("ab")),
                Instr::Push(Value::Int(1)),
                Instr::Index,
                Instr::Push(Value::Null),
                Instr::Field("x".into()),
                Instr::Binary(BinaryOp::Add),
            ],
            &[]
        )
    );
    let targeted = vec![
        Instr::Local(0),
        Instr::JumpIfFalse(4),
        Instr::Local(1),
        Instr::Jump(5),
        Instr::Push(Value::list(vec![Value::Int(7), Value::Int(8)])),
        Instr::Push(Value::Int(0)),
        Instr::Index,
    ];
    assert_eq!(
        eval(
            targeted.clone(),
            &[Value::Bool(true), Value::list(vec![Value::Int(1)])]
        ),
        Value::Int(1)
    );
    assert_eq!(
        eval(targeted, &[Value::Bool(false), Value::Null]),
        Value::Int(7)
    );
}

#[test]
fn list_item_edits_in_actions() {
    let (_, bytes) = compile_roundtrip(
        r#"state ents = [["x": 1, "v": 1], ["x": 2, "v": 2], ["x": 3, "v": 3]]
state log = [1, 2, 3]
on go() {
    for i in range(3) { ents[i] = ["x": ents[i].x + ents[i].v, "v": ents[i].v] }
    ents[1].x = 100
    log.append(4)
    log.remove(0)
    log[0] = 9
}
VStack { Text("\(map(ents, e => e.x))|\(log)") }"#,
    );
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    run_handler(&mut session, "go");
    assert_eq!(texts(&session), ["[2, 100, 6]|[9, 3, 4]"]);
}

#[test]
fn app_documents_run_large_game_steps() {
    let (_, bytes) = compile_roundtrip(
        r#"state ents = map(range(1500), i => ["x": i, "y": i % 7])
state rocks = map(range(16), i => ["x": i * 50, "y": 3])
state hits = 0
on step() { hits = count(filter(ents, e => any(rocks, r => (e.x - r.x) * (e.x - r.x) + (e.y - r.y) * (e.y - r.y) < 25))) }
VStack { Text("\(hits)") }"#,
    );
    let mut app = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    run_handler(&mut app, "step");
    assert_eq!(texts(&app), ["132"]);

    let mut user = Session::open_restricted(&bytes, Trust::User, &[], &[]).unwrap();
    let doc = user.document();
    let handler = doc.handlers[0].action;
    let _ = user.step(&[Event::ActionFor(handler, &[], "")]);
    assert_eq!(texts(&user), ["0"]);
}

#[test]
fn vec2_and_steering_modules() {
    let (_, bytes) = compile_roundtrip(
        r#"import v from "loom:vec2"
import steer from "loom:steer"
state a = steer.agent([0, 0], [0, 0])
state ticks = 0
on step() {
    for i in range(240) { a = steer.integrate(steer.defaults, a, steer.arrive(steer.defaults, a, [100, 50]), 1 / 60) }
}
VStack {
    Text("\(round(v.len([3, 4])))|\(v.dot(v.perp([1, 0]), [0, 1]))|\(v.circles([0, 0], 1, [1.5, 0], 1))|\(v.rects([0, 0, 2, 2], [3, 0, 1, 1]))")
    Text("\(v.dist(a.p, [100, 50]) < 3)")
}"#,
    );
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    assert_eq!(texts(&session).first().map(String::as_str), Some("5|1|true|false"));
    run_handler(&mut session, "step");
    assert_eq!(texts(&session).last().map(String::as_str), Some("true"));
}
