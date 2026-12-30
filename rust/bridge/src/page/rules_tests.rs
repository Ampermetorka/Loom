use super::motion_tests::test_document;
use crate::{LoomPageOpening, find, free};

fn list(items: &[Vec<u8>]) -> Vec<u8> {
    [vec![6], (items.len() as u32).to_le_bytes().to_vec(), items.concat()].concat()
}

fn int(value: i64) -> Vec<u8> {
    [vec![3], value.to_le_bytes().to_vec()].concat()
}

fn text(value: &str) -> Vec<u8> {
    [vec![5], (value.len() as u32).to_le_bytes().to_vec(), value.as_bytes().to_vec()].concat()
}

extern "C" fn silent(_: u64, _: u32, _: u64, _: usize) {}

fn open(source: &str, trust: u32, set: Option<&str>) -> LoomPageOpening {
    let surface = list(&[100, 80, 0, 1, 1, 0, 0, 0].map(int));
    let mut fields = vec![surface, list(&[]), list(&[]), vec![7, 0, 0, 0, 0], vec![0], vec![2]];
    if let Some(set) = set {
        fields.extend([text("rules"), text(set)]);
    }
    let config = [b"LPI1".to_vec(), list(&fields)].concat();
    let document = test_document(source);
    crate::loom_page_open_hosted(document.as_ptr(), document.len(), trust, config.as_ptr(), config.len(), 1, Some(silent))
}

fn refusal(opening: LoomPageOpening) -> String {
    assert_eq!(opening.answer.state, crate::REFUSED);
    assert_eq!(opening.answer.id, 0);
    let reason = find::<Vec<u8>>(opening.refusal.id).unwrap();
    assert!(free(opening.refusal.id));
    String::from_utf8(reason.to_vec()).unwrap()
}

fn opens(opening: LoomPageOpening) {
    assert_eq!(opening.answer.state, crate::DONE);
    assert_eq!(opening.refusal.id, 0);
    assert!(free(opening.answer.id));
}

#[test]
fn a_page_that_keeps_the_rules_of_its_set_opens() {
    opens(open("Text(\"a\")", 0, Some("widget")));
}

#[test]
fn a_page_that_breaks_a_rule_does_not_open_and_the_answer_names_it() {
    let source = "import events\non go() { events.send(\"x\", 1) }\nText(\"a\")";
    opens(open(source, 1, None));
    for trust in [0, 1, 2] {
        assert_eq!(refusal(open(source, trust, Some("widget"))), "unknown function events.send");
    }
}

#[test]
fn an_unknown_set_is_refused() {
    assert_eq!(refusal(open("Text(\"a\")", 0, Some("nope"))), "unknown rule set nope");
}
