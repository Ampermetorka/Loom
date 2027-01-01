#![forbid(unsafe_code)]
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    environment::{Answer, Environment, Fact},
    model::{SlotId, Trust, Value},
    session::{Event, Input, OpenError, Session},
};

use loom_runtime::values::{Error, STRING_BYTES};
use std::time::{Duration, Instant};

fn fixture(id: usize) -> Vec<u8> {
    let encoded = match id {
        0 => {
            "4c4f4f4d0400040001730861626364656667680467726f770001010502000201010003010001000600010100000101030001000100000001030000000700"
        }
        1 => {
            "4c4f4f4d0400050001731030313233343536373839616263646566016c0467726f77000201050203060000030301010100090c0203010001000a020501000100010001000b04010200000100010201030001000100000001040000000700"
        }
        2 => {
            "4c4f4f4d04000400016c0467726f77036164640001010601030200030301000900010a010501000100010001000b0401010002010000010101000201030001000100000002020000030001000700"
        }
        3 => {
            "4c4f4f4d040002000362696700010106a08d06!100000!0001800201000913010900010100091301090001060001000913010900010600010009130109000106000100091301090001060001000913010900010600010009130109000106000100091301090001060001000913010900010600010009130109000106000100091301090001060001000913010900010600010009130109000106000100091301090001060001000913010900010600010009130109000106000100091301090001060001000913010900010600010009130109000106000100091301090001060001000913010900010600010009130109000106000100091301090001060001000913010900010600010009130109000106000100091301090001060001000913010900010600010009130109000106000100091301090001060001000913010900010600010009130109000106000100091301090001060001000913010900010600010009130109000106000100091301090001060001000913010900010600010009130109000106000100091301090001060001000913010900010600010009130109000106000100091301090001060001000913010900010600010009130109000106000100091301090001060001000913010900010600010009130109000106000100091301090001060001000913010900010600010009130109000106000100091301090001060001000913010900010600010009130109000106000100091301090001060001000913010900010600010009130109000106000100091301090001060001000913010900010600010009130109000106000100091301090001060001000913010900010600010009130109000106000100091301090001060001000913010900010600010009130109000106000a010001030001000100000000000700"
        }
        4 => {
            "4c4f4f4d04000400016e016c017800020103000206030302030403060006030100090f010a010701010100010000031406020915030a010401010100040a010d010009070101000501090801010009090101000100090a020100091a010a0501010003010001000602000603000100010000030001000101000300010001020003000100010300030004000005030a01040b0105030104000000000500010203040500000700"
        }
        5 => {
            "4c4f4f4d0400020001780000000201020101020300050300010000050100100202270006d00f!2000!28010101000000000101100002270006d00f!2000!280100010200000001030400000700"
        }
        6 => {
            "4c4f4f4d0a000400056974656d73026964036b657900000101060000030101000702000302120d07020003030201060d0202000a0100030300010001020010000227010028010101000000000101020000070000"
        }
        7 => {
            "4c4f4f4d04000400016e0120047469636b0001010300000301020104020000050201000a03030100000302060001010000020403000100010100100002270006e807!1000!28010001000d000001010c000001020301030000000700"
        }
        8 => {
            "4c4f4f4d04000100000000020102010202000a01000303000100010100100002270006ac02!300!280100010000000001010200000700"
        }
        9 => {
            "4c4f4f4d040002000362696700010106d08603!50000!00020102010401000913010900010a01000303000100010100100002270006c0b802!40000!280100010000000001010200000700"
        }
        10 => {
            "4c4f4f4d040006000173036f757405636f756e74017802676f000201050002030000020201000303040003d00f090f010f00000009000101010001010103000100000504000001050000000700"
        }
        11 => {
            "4c4f4f4d0400070001610162036f757403626967017802676f000301060002060003030000020501000304010103040605040003a01f090f010f00000009000101010002010103000100000505000001060000000700"
        }
        12 => {
            "4c4f4f4d0400060001610162036f7574017802676f0003010600020600030300000203010001010605040003a01f090f010f00000009000101010002010103000100000504000001050000000700"
        }
        13 => {
            "4c4f4f4d04000600016c036f757405636f756e74017802676f0002010600020300000202020003030301000f00000009000101010001010103000100000504000001050000000700"
        }
        14 => {
            "4c4f4f4d04000300017305636f756e74000101050000020102010201000302000303000100010100100002270006d00f!2000!280100010000000001010200000700"
        }
        15 => {
            "4c4f4f4d040004000173017405757070657200020105000205000002010201040100030301010605000303000100010100100002270006d00f!2000!280100010000000001010200000700"
        }
        16 => {
            "4c4f4f4d0a000900056974656d7301610162056d6f7665640564656c6179026964036b6579046c617465000003010602050205030403000503d00f00060101000702000306120d07020003070200060d010201010200010102010003000201000102010c0004000001000105030300010001030010000327010028010172030001000000000101020108000100070000"
        }
        _ => unreachable!(),
    };
    let mut data = Vec::new();
    for (i, part) in encoded.split('!').enumerate() {
        if i % 2 == 0 {
            data.extend(
                (0..part.len())
                    .step_by(2)
                    .map(|j| u8::from_str_radix(&part[j..j + 2], 16).unwrap()),
            );
        } else {
            for item in 0..part.parse::<u32>().unwrap() {
                data.push(3);
                let mut n = item * 2;
                while n >= 128 {
                    data.push((n as u8) | 128);
                    n >>= 7;
                }
                data.push(n as u8);
            }
        }
    }
    data
}

fn restricted<'a>(
    data: &'a [u8],
    initial: &[(SlotId, Input<'_>)],
) -> Result<Session<'a>, OpenError> {
    Session::open_restricted(data, Trust::Untrusted, initial, &[])
}

fn failure(result: Result<Session<'_>, OpenError>) -> Error {
    match result {
        Err(OpenError::Runtime(e)) => e,
        Err(e) => panic!("{e:?}"),
        Ok(_) => panic!("page exceeded its budget"),
    }
}

#[test]
fn doubling_and_interpolation_stop_at_the_string_limit() {
    for (id, count) in [(0, 40), (1, 30)] {
        let data = fixture(id);
        let mut s = restricted(&data, &[]).unwrap();
        let start = Instant::now();
        for _ in 0..count {
            s.step(&[Event::Handler("grow", &[])]).unwrap();
            assert!(s.values().text(s.state()[0]).unwrap().len() <= STRING_BYTES);
        }
        assert!(start.elapsed() < Duration::from_secs(10));
    }
}

#[test]
fn self_nesting_lists_do_not_grow_exponentially() {
    fn count(s: &Session<'_>, v: Value, depth: usize) -> usize {
        assert!(depth <= 32);
        match v {
            Value::List(r) => {
                1 + s
                    .values()
                    .list(r)
                    .unwrap()
                    .iter()
                    .map(|&item| count(s, item, depth + 1))
                    .sum::<usize>()
            }
            _ => 1,
        }
    }
    let data = fixture(2);
    let mut s = restricted(&data, &[]).unwrap();
    for name in ["grow", "add"] {
        for _ in 0..16 {
            let start = Instant::now();
            let before = s.revision();
            if let Err(error) = s.step(&[Event::Handler(name, &[])]) {
                assert_eq!(error, Error::Limit("state memory limit"));
                assert_eq!(s.revision(), before);
            }
            assert!(count(&s, s.state()[0], 0) <= 1 << 20);
            let _ = s.values().text(s.state()[0]);
            assert!(start.elapsed() < Duration::from_secs(10));
        }
    }
}

#[test]
fn collection_work_and_long_evaluations_are_bounded() {
    for id in [3, 9] {
        let data = fixture(id);
        let start = Instant::now();
        if id == 3 {
            let page = restricted(&data, &[]).unwrap();
            assert_eq!(page.properties()[0].value, Value::Null);
        } else {
            let error = failure(restricted(&data, &[]));
            assert!(
                matches!(
                    error,
                    Error::Limit("instruction limit" | "frame work" | "evaluation time")
                ),
                "{id}: {error:?}"
            );
        }
        assert!(start.elapsed() < Duration::from_secs(if id == 3 { 10 } else { 22 }));
    }
}

#[test]
fn huge_numbers_never_trap() {
    let data = fixture(4);
    let s = restricted(&data, &[(SlotId(0), Input::Double(1e300))]).unwrap();
    let v = s.values();
    assert_eq!(v.integer(Value::Double(1e300)), None);
    assert_eq!(v.integer(Value::Double(-1e19)), None);
    assert_eq!(v.integer(Value::Double(42.9)), Some(42));
}

#[test]
fn nested_eager_loops_stop_at_the_element_budget() {
    let data = fixture(5);
    let start = Instant::now();
    assert_eq!(
        failure(restricted(&data, &[])),
        Error::Limit("element count")
    );
    assert!(start.elapsed() < Duration::from_secs(30));
}

#[test]
fn eager_list_updates_keep_every_row() {
    let data = fixture(6);
    let items: Vec<_> = (0..31).map(Input::Int).collect();
    let mut s = restricted(&data, &[(SlotId(0), Input::List(&items[..30]))]).unwrap();
    let built = s.instances().len();
    s.step(&[Event::Set(SlotId(0), Input::List(&items))])
        .unwrap();
    assert_eq!(s.instances().len(), built + 2);
}

#[test]
fn steady_cheap_work_is_never_cut() {
    let data = fixture(7);
    let mut s = restricted(&data, &[]).unwrap();
    let list = s
        .instances()
        .iter()
        .map(|i| i.identity)
        .find(|&id| s.lazy_rows(id).is_some())
        .unwrap();
    let start = Instant::now();
    let mut ticks = 0;
    while start.elapsed() < Duration::from_millis(2600) {
        let i = (ticks % 1000) as u32;
        s.step(&[
            Event::Handler("tick", &[]),
            Event::Rows(list, i.saturating_sub(9)..i + 1),
        ])
        .unwrap();
        ticks += 1;
        std::thread::sleep(Duration::from_millis(3));
    }
    assert!(ticks > 100);
    assert_eq!(s.state()[0], Value::Int(ticks));
}

#[test]
fn app_trust_keeps_all_rows() {
    let data = fixture(8);
    let s = Session::open(decode(&data, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    assert!(s.instances().len() > 300);
}

fn with_character_count<'a>(
    data: &'a [u8],
    state: &[(SlotId, Input<'_>)],
    args: &'a [Input<'a>],
) -> Result<Session<'a>, OpenError> {
    let env = Environment::new(
        &[],
        &[Fact {
            opcode: 0,
            arguments: args,
            answer: Answer::Value(Input::Int(450000)),
        }],
    )
    .unwrap();
    Session::open_restricted_with_environment(data, Trust::Untrusted, state, &[], env)
}

#[test]
fn lambdas_charge_for_string_fields_and_collection_comparisons() {
    let big = "é".repeat(450000);
    let items: Vec<_> = (0..50000).map(Input::Int).collect();
    let record = [("big", Input::List(&items))];
    for (id, value) in [
        (10, Input::Text(&big)),
        (11, Input::Record(&record)),
        (12, Input::List(&items)),
    ] {
        let data = fixture(id);
        let mut state = vec![(SlotId(0), value)];
        if id != 10 {
            state.push((SlotId(1), value));
        }
        let args = [Input::Text(&big)];
        let mut s = with_character_count(&data, &state, &args).unwrap();
        let start = Instant::now();
        assert_eq!(
            s.step(&[Event::Handler("go", &[])]),
            Err(Error::Limit("instruction limit")),
            "case {id}"
        );
        assert_eq!(s.state().last(), Some(&Value::Int(0)));
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}

#[test]
fn oversized_local_strings_are_rejected_before_lambda_execution() {
    let data = fixture(13);
    let big = "é".repeat(450000);
    let items = vec![Input::Text(&big); 200];
    let error = failure(restricted(&data, &[(SlotId(0), Input::List(&items))]));
    assert_eq!(error, Error::Limit("input value"));
}

#[test]
fn element_fields_charge_string_lengths_and_comparisons() {
    let big = "é".repeat(450000);
    for id in [14, 15] {
        let data = fixture(id);
        let state = [
            (SlotId(0), Input::Text(&big)),
            (SlotId(1), Input::Text(&big)),
        ];
        let start = Instant::now();
        let error = failure(with_character_count(
            &data,
            &state[..id - 13],
            &[Input::Text(&big)],
        ));
        assert!(
            matches!(error, Error::Limit("evaluation time" | "frame work")),
            "case {id}: {error:?}"
        );
        assert!(start.elapsed() < Duration::from_secs(4));
    }
}

#[test]
fn a_move_runs_after_a_timer_limit() {
    let data = fixture(16);
    let mut s = Session::open_restricted(&data, Trust::User, &[], &[]).unwrap();
    assert_eq!(
        s.step(&[Event::Handler("late", &[])]),
        Err(Error::Limit("timer limit"))
    );
    let instance = s
        .instances()
        .iter()
        .position(|i| {
            i.properties
                .slice(s.properties())
                .unwrap()
                .iter()
                .any(|p| p.key == 114)
        })
        .unwrap();
    s.step(&[Event::ActivateWith {
        instance: instance as u32,
        property: 114,
        arguments: &[Input::Int(0), Input::Int(1)],
    }])
    .unwrap();
    assert_eq!(s.state()[1], Value::Int(1));
}

#[test]
fn app_trust_exceeds_untrusted_frame_work_budget() {
    let data = fixture(14);
    let big = "a".repeat(100_000);
    let doc = decode(&data, DecodeProfile::Bundled).unwrap();
    let session = Session::open_with_state(doc, Trust::App, &[(SlotId(0), Input::Text(&big))]);
    assert!(session.is_ok(), "{:?}", session.err());
}
