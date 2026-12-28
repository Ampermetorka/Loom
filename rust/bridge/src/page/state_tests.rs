use super::{Output, motion_tests, step};

const PAGE: &str = r#"
state rows = []
state name = "a"
VStack { for row in rows key row.id { Rect().frame(width: 5, height: 5) } }.id(name)
on more() { rows.append(["id": 7, "text": "made here"]) }
"#;

fn int(n: usize) -> Vec<u8> {
    [&[3][..], &n.to_le_bytes()].concat()
}

fn num(n: f64) -> Vec<u8> {
    [&[4][..], &n.to_le_bytes()].concat()
}

fn text(s: &str) -> Vec<u8> {
    [&[5][..], &(s.len() as u32).to_le_bytes(), s.as_bytes()].concat()
}

fn list(items: &[Vec<u8>]) -> Vec<u8> {
    [&[6][..], &(items.len() as u32).to_le_bytes(), &items.concat()].concat()
}

fn rows(count: usize) -> Vec<u8> {
    let key = |s: &str| text(s)[1..].to_vec();
    let row = |n| [vec![7, 2, 0, 0, 0], key("id"), int(n), key("text"), text("first")].concat();
    list(&(0..count).map(row).collect::<Vec<_>>())
}

fn ask(page: u64, args: &[Vec<u8>]) -> Option<Vec<u8>> {
    let answer = step(page, Some(&[b"LPS1LPI1".to_vec(), list(args)].concat()), Output::Advance);
    let bytes = (answer.state == crate::DONE).then(|| crate::find::<Vec<u8>>(answer.id).unwrap().to_vec());
    crate::free(answer.id);
    bytes
}

struct Reads {
    page: u64,
    known: [usize; 2],
}

impl Reads {
    fn send(&self, event: &[Vec<u8>]) {
        ask(self.page, &[text("send"), int(1), list(event)]).unwrap();
    }

    fn sent(&mut self) -> [bool; 2] {
        let known = list(&self.known.map(int));
        let bytes = ask(self.page, &[text("changed"), int(0), known]).unwrap();
        let mut at = 0;
        let sent = [0, 1].map(|slot| {
            at += 1;
            if bytes[at - 1] == 0 {
                return false;
            }
            self.known[slot] = u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap()) as usize;
            let value = ask(self.page, &[text("read"), int(slot)]).unwrap();
            assert_eq!(bytes[at + 8..][..value.len()], value);
            at += 8 + value.len();
            true
        });
        assert_eq!(at, bytes.len());
        sent
    }
}

#[test]
fn a_value_is_copied_again_only_when_it_changed() {
    let page = motion_tests::test_page(PAGE);
    let mut reads = Reads { page, known: [0; 2] };
    reads.send(&[int(0), int(0), rows(500)]);
    assert_eq!(reads.sent(), [true; 2]);
    assert_eq!(reads.sent(), [false; 2]);
    reads.send(&[int(0), int(1), text("other")]);
    assert_eq!(reads.sent(), [false, true]);
    reads.send(&[int(7), int(0), vec![0], vec![0], list(&[list(&[int(5), int(0), int(2), list(&[])])])]);
    assert_eq!(reads.sent(), [true, false]);
    reads.send(&[int(9), int(0), list(&[])]);
    assert_eq!(reads.sent(), [true, false]);
    ask(page, &[text("suspend")]).unwrap();
    ask(page, &[text("resume")]).unwrap();
    assert_eq!(reads.sent(), [false; 2]);
    let one = ask(page, &[text("changed"), int(1), list(&[int(reads.known[1])])]);
    assert_eq!(one, Some(vec![0]));
    assert!(crate::free(page));
}

#[test]
fn an_expression_that_is_a_whole_list_answers_with_its_slot() {
    let page = motion_tests::test_page(PAGE);
    let reads = Reads { page, known: [0; 2] };
    reads.send(&[int(0), int(0), rows(200)]);
    let slots = (0..64).filter_map(|id| ask(page, &[text("evalShared"), int(id), list(&[])]));
    assert!(slots.filter(|answer| *answer == [11, 0, 0, 0, 0]).count() > 0);
    assert!(crate::free(page));
}

#[test]
fn a_timed_change_keeps_its_time_until_the_page_is_drawn() {
    let source = "state on = false
        state far = 0
        on timed() { withAnimation(0.4) { on = !on } }
        on brief() { withAnimation(0.2) { far += 30 } }
        on plain() { far += 30 }
        ZStack { Rect().fill(\"#ff0000\").frame(width: 40, height: 40).offset(x: on ? 90 : far).opacity(on ? 1 : 0.2)
        if on { Rect().fill(\"#ff0000\").frame(width: 20, height: 20).transition(\"|fade\") } }";
    let frames = |sent: bool, turns: &[(usize, &str)]| {
        let page = motion_tests::test_page(source);
        let frames: Vec<_> = (0..16)
            .map(|frame| {
                let now = 1. + frame as f64 * 0.05;
                let turns = turns.iter().filter(|turn| turn.0 == frame);
                let turns: Vec<_> = turns.map(|turn| list(&[int(1), text(turn.1), list(&[])])).collect();
                let surface = list(&[int(420), int(1360), num(now), int(1), int(2), int(0), int(1), int(1)]);
                if sent {
                    for turn in turns {
                        ask(page, &[text("send"), num(now), turn]).unwrap();
                    }
                    ask(page, &[text("render"), surface, list(&[])]).unwrap();
                } else {
                    let packet = [b"LPI1".to_vec(), list(&[surface, list(&[]), list(&turns), list(&[])])].concat();
                    let answer = step(page, Some(&packet), Output::Advance);
                    assert_eq!(answer.state, crate::DONE);
                    crate::free(answer.id);
                }
                crate::with_page_snapshot(page, |page| {
                    let scene = page.display.drawing().unwrap();
                    format!("{:?} {}", scene.commands, scene.exits.samples.len())
                })
                .unwrap()
            })
            .collect();
        assert!(crate::free(page));
        frames
    };
    for turns in [&[(1, "timed")][..], &[(1, "timed"), (4, "timed")], &[(1, "plain")], &[(1, "brief"), (1, "timed")], &[(1, "plain"), (1, "timed")]] {
        let shown = frames(true, turns);
        assert!(shown == frames(false, turns), "{turns:?}");
        assert_eq!(shown[2] != shown[4], turns != [(1, "plain")]);
    }
    assert!(frames(true, &[(1, "timed"), (1, "plain")]) == frames(true, &[(1, "plain"), (1, "timed")]));
}
