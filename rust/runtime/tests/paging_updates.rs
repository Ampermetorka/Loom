#![forbid(unsafe_code)]

#[path = "layout_support/cells.rs"]
mod cells;
pub mod layout_support;

use cells::Cells;
use layout_support::{bytes, hosted, place_host};
use loom_runtime::{
    layout::box_model::Size,
    model::{SlotId, Trust},
    session::{Event, Input},
};

fn check(code: &str, width: f64, height: f64, trust: Trust, steps: &[(&[Event<'_>], &[&str])]) {
    let mut page = hosted(&bytes(code), &[], trust);
    let viewport = Size { width, height };
    for (index, (events, expected)) in steps.iter().enumerate() {
        for event in *events {
            page.with_session(|s| s.step(std::slice::from_ref(event)))
                .unwrap();
        }
        place_host(&mut page, &mut Cells, viewport);
        assert_eq!(page.host_load_more().unwrap(), *expected, "step {index}");
    }
}

#[test]
fn hidden_pager_keeps_its_in_flight_token() {
    for (code, id) in [(HIDDEN_DEFAULT, "list"), (HIDDEN_NAMED, "feed")] {
        check(
            code,
            240.0,
            200.0,
            Trust::Untrusted,
            &[
                (&[], &[id]),
                (&[], &[]),
                (&[Event::Set(SlotId(1), Input::Bool(true))], &[]),
                (&[Event::Set(SlotId(0), Input::Int(20))], &[]),
                (&[Event::Set(SlotId(0), Input::Int(10))], &[]),
                (&[Event::Set(SlotId(1), Input::Bool(false))], &[]),
                (&[Event::Set(SlotId(0), Input::Int(11))], &[id]),
                (&[], &[]),
                (
                    &[
                        Event::Set(SlotId(1), Input::Bool(true)),
                        Event::Set(SlotId(0), Input::Int(12)),
                    ],
                    &[],
                ),
                (&[Event::Set(SlotId(1), Input::Bool(false))], &[id]),
                (&[], &[]),
            ],
        );
    }
}

#[test]
fn views_with_same_id_do_not_rearm_each_other() {
    check(
        SHARED_ID,
        240.0,
        200.0,
        Trust::Untrusted,
        &[
            (&[], &["feed"]),
            (&[], &[]),
            (&[Event::Set(SlotId(0), Input::Int(20))], &["feed"]),
            (&[], &[]),
        ],
    );
}

#[test]
fn shared_sections_request_on_token_changes() {
    check(
        SHARED_SECTIONS,
        240.0,
        200.0,
        Trust::Untrusted,
        &[
            (&[], &["list"]),
            (&[], &[]),
            (&[Event::Set(SlotId(2), Input::Bool(false))], &[]),
            (&[Event::Set(SlotId(0), Input::Int(20))], &["list"]),
            (&[], &[]),
            (
                &[
                    Event::Set(SlotId(2), Input::Bool(true)),
                    Event::Set(SlotId(0), Input::Int(10)),
                ],
                &[],
            ),
            (&[Event::Set(SlotId(2), Input::Bool(false))], &["list"]),
            (&[], &[]),
            (
                &[
                    Event::Set(SlotId(1), Input::Bool(true)),
                    Event::Set(SlotId(0), Input::Int(30)),
                ],
                &[],
            ),
            (&[Event::Set(SlotId(1), Input::Bool(false))], &["list"]),
            (&[], &[]),
        ],
    );
}

#[test]
fn duplicate_targets_keep_the_in_flight_request() {
    check(
        DUPLICATES,
        240.0,
        200.0,
        Trust::Untrusted,
        &[
            (&[], &["list"]),
            (&[Event::Set(SlotId(0), Input::Bool(false))], &[]),
            (&[Event::Set(SlotId(0), Input::Bool(true))], &[]),
            (&[Event::Set(SlotId(1), Input::Bool(true))], &[]),
            (
                &[
                    Event::Set(SlotId(1), Input::Bool(false)),
                    Event::Set(SlotId(2), Input::Bool(true)),
                ],
                &[],
            ),
            (&[Event::Set(SlotId(2), Input::Bool(false))], &[]),
        ],
    );
}

#[test]
fn horizontal_scroll_pages_for_vertical_stack() {
    check(
        HORIZONTAL_PAGER,
        240.0,
        100.0,
        Trust::Untrusted,
        &[(&[], &["list"])],
    );
}

#[test]
fn only_the_shown_alternative_requests_more() {
    for width in [240.0, 500.0] {
        check(
            FITTING_PAGER,
            width,
            200.0,
            Trust::Untrusted,
            &[
                (&[Event::Set(SlotId(0), Input::Int(2))], &["list"]),
                (&[Event::Set(SlotId(0), Input::Int(3))], &["list"]),
                (&[Event::Set(SlotId(0), Input::Int(4))], &["list"]),
            ],
        );
    }
}

#[test]
fn scroll_modifier_requests_until_no_more() {
    check(
        SCROLL_PAGER,
        240.0,
        200.0,
        Trust::Untrusted,
        &[
            (&[], &["items"]),
            (&[], &[]),
            (&[Event::Set(SlotId(0), Input::Int(3))], &["items"]),
            (
                &[
                    Event::Set(SlotId(1), Input::Bool(false)),
                    Event::Set(SlotId(0), Input::Int(4)),
                ],
                &[],
            ),
        ],
    );
}

const HIDDEN_DEFAULT: &str = concat!(
    "4c4f4f4d0400050004726f777308697348696464656e05746f6b656e03526f770002010314020100020201000c0103",
    "01010100030300010000050400000002d9010029010101000c00010b0003900301010200000700",
);

const HIDDEN_NAMED: &str = concat!(
    "4c4f4f4d0400070004726f777308697348696464656e046665656402696405746f6b656e03526f7700020103140201",
    "00020300050301000c02040501010100030300010000050600000002d9010029010101000c00010b00039003010102",
    "00000700",
);

const SHARED_ID: &str = concat!(
    "4c4f4f4d0600070004726f7773046665656402696405746f6b656e054669727374065365636f6e6401020304000101",
    "031400010300050201000c02030400050300010000050500000001d9010001000300010000050600000001d9000800",
    "0502032801020c00010b00039003020103040000070000",
);

const SHARED_SECTIONS: &str = concat!(
    "4c4f4f4d06000600097468697264526f7773076c6f6164696e670b746869726448696464656e05746f6b656e0cd0a1",
    "d182d180d0bed0bad0b00101040003010314020103020004010200020100090f0103010101000c020204010102000a",
    "03000100000505001000022700060a03000302030403060308030a030c030e031003122801000100000001d9000800",
    "0314010103000100000505001000022700061403000302030403060308030a030c030e03100312031403160318031a",
    "031c031e03200322032403262801000103000001d90008000328010403000100000505001000022701012801000106",
    "000002d9010229010301070c00010b0003900303020508090000070000",
);

const DUPLICATES: &str = concat!(
    "4c4f4f4d06000b00067365636f6e6409616c7465726e6174650b7265706c6163656d656e7407656e61626c65640574",
    "6f6b656e19d09fd0b5d180d0b2d0b0d18f20d181d0b5d0bad186d0b8d18f19d092d182d0bed180d0b0d18f20d181d0",
    "b5d0bad186d0b8d18f29d094d0bed0bfd0bed0bbd0bdd0b8d182d0b5d0bbd18cd0bdd0b0d18f20d181d0b5d0bad186",
    "d0b8d18f1fd09fd0bed181d0bbd0b5d0b4d0bdd18fd18f20d181d0b5d0bad186d0b8d18f0cd097d0b0d0bcd0b5d0bd",
    "d0b0010105000301020201030100030301000003140c02040501010201010100100300010000050600000001d90008",
    "00031401000300010000050700000001d9010001020300010000050800000001d90008000314010403000100000509",
    "00000001d9000800031401061300000205070300010000050a00000001d900080003140109130000010a0f00012601",
    "01010b130000010c0f000126010202080d0c00010b000390030301030e0f0000070000",
);

const HORIZONTAL_PAGER: &str = concat!(
    "4c4f4f4d0400020003526f770000000000030300010000050100000001d900070001001e00010b0003c80101010200",
    "000700",
);

const FITTING_PAGER: &str = concat!(
    "4c4f4f4d0400050004726f777305746f6b656e03526f770744657461696c7300010103040003020100090f01010200",
    "0201000c0102000b0300010000050300100002270100280101010000000001010c00020a0003d804d9010201020300",
    "010000050400010001010003000203040300010000050300100002270100280101010600000001070c0001d9010201",
    "081b00000205090a00000700",
);

const SCROLL_PAGER: &str = concat!(
    "4c4f4f4d0400090004726f7773046d6f7265056974656d73026964097468726573686f6c64076861734d6f72650574",
    "6f6b656e03526f77000201030402020003020100090f0101020005000503000378010101000c040405060700040300",
    "010000050800100002270100280101010000000001010c00020b0003f001d9010201020300000700",
);
