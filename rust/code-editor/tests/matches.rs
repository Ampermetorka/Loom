use loom_code_editor::{CodeBuffer, CodeMatches, NsRange, Syntax};

fn found(text: &str, query: &str) -> Vec<NsRange> {
    CodeMatches::new(query, &CodeBuffer::new(text, Syntax::Loom)).ranges().to_vec()
}

#[test]
fn a_search_ignores_case_and_the_form_of_an_accent() {
    assert_eq!(found("Total total TOTAL", "total"), [NsRange::new(0, 5), NsRange::new(6, 5), NsRange::new(12, 5)]);
    assert_eq!(found("e\u{301} é", "é"), [NsRange::new(0, 2), NsRange::new(3, 1)]);
    assert_eq!(found("Straße", "ss"), [NsRange::new(4, 1)]);
    assert!(found("abc", "").is_empty());
}

#[test]
fn a_search_stops_at_the_limit() {
    assert_eq!(found(&"a".repeat(CodeMatches::LIMIT + 10), "a").len(), CodeMatches::LIMIT);
}

#[test]
fn plain_source_uses_the_folded_width_and_skips_overlapping_matches() {
    assert_eq!(found("sSsS S", "ß"), [NsRange::new(0, 2), NsRange::new(2, 2)]);
    assert_eq!(found("aAaaA", "Aa"), [NsRange::new(0, 2), NsRange::new(2, 2)]);
    assert_eq!(found("a\u{301}A", "a"), [NsRange::new(2, 1)]);
    assert!(found("abc", "abcd").is_empty());
}
