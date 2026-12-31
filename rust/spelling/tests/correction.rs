use loom_spelling::{choice, choice_utf16, may_change, may_change_utf16};

fn pick(word: &str, found: &[&str]) -> Option<String> {
    let list: Vec<String> = found.iter().map(|&entry| entry.to_string()).collect();
    choice(word, &list)
}

#[test]
fn only_a_clearly_meant_word_is_chosen() {
    assert_eq!(pick("teh", &["tech", "the", "eh"]).as_deref(), Some("the"));
    assert_eq!(pick("Teh", &["the"]).as_deref(), Some("The"));
    assert_eq!(
        pick("dont", &["don", "don't", "dent"]).as_deref(),
        Some("don't")
    );
    assert_eq!(pick("paris", &["pairs", "Paris"]).as_deref(), Some("Paris"));
    assert_eq!(
        pick("adress", &["address", "dress"]).as_deref(),
        Some("address")
    );
    assert_eq!(
        pick("untill", &["until", "untilled"]).as_deref(),
        Some("until")
    );
    assert_eq!(
        pick("seperate", &["separate", "desperate"]).as_deref(),
        Some("separate")
    );
    assert_eq!(
        pick("превет", &["привет", "предмет"]).as_deref(),
        Some("привет")
    );
    assert_eq!(pick("wich", &["which", "witch", "wish"]), None);
    assert_eq!(pick("lol", &["loll", "lo"]), None);
    assert_eq!(pick("infact", &["in fact", "infect"]), None);
    assert_eq!(pick("alot", &["a lot", "allot"]), None);
    assert_eq!(pick("hte", &[]), None);
    assert_eq!(pick("xello", &["hello"]), None);
    assert_eq!(pick("tommorow", &["tomorrow"]), None);
    assert_eq!(pick("hello", &["hello"]), None);
}

#[test]
fn a_split_blocks_automatic_correction_even_when_it_cannot_wrap() {
    for split in ["a lot", "a\u{a0}lot", "a\u{202f}lot"] {
        assert_eq!(pick("alot", &[split, "allot"]), None);
        assert_eq!(pick("alot", &["allot", split]), None);
    }
    for split in ["well-known", "well\u{2010}known", "well\u{2011}known"] {
        assert_eq!(pick("wellknown", &[split]), None);
    }
    assert_eq!(pick("alot", &["allot"]).as_deref(), Some("allot"));
}

#[test]
fn the_order_of_the_suggestions_does_not_matter() {
    let found = ["tech", "the", "eh", "ten", "tea"];
    for shift in 0..found.len() {
        let mut rotated = Vec::with_capacity(found.len());
        rotated.extend_from_slice(&found[shift..]);
        rotated.extend_from_slice(&found[..shift]);
        assert_eq!(pick("teh", &rotated).as_deref(), Some("the"));
    }
    assert_eq!(pick("acress", &["access", "across", "actress"]), None);
}

#[test]
fn names_and_capitals_stay() {
    let words = ["teh", "Teh", "TEH", "iPone"];
    assert_eq!(
        words.map(|word| may_change(word, false)),
        [true, false, false, false]
    );
    assert_eq!(
        words.map(|word| may_change(word, true)),
        [true, true, false, false]
    );
}

#[test]
fn edges_of_length_splits_duplicates_and_quotes() {
    assert_eq!(pick("dont", &["don\u{2019}t"]).as_deref(), Some("don\u{2019}t"));
    assert_eq!(pick("dont", &["don-t", "don't"]).as_deref(), Some("don't"));
    assert_eq!(pick("ab", &["a'b"]), None);
    assert_eq!(pick("abc", &["a'bc"]).as_deref(), Some("a'bc"));
    assert_eq!(pick("ab", &["ba"]), None);
    assert_eq!(pick("add", &["ad"]), None);
    assert_eq!(pick("addd", &["add"]).as_deref(), Some("add"));
    assert_eq!(pick("wold", &["word"]), None);
    assert_eq!(pick("worlx", &["world"]).as_deref(), Some("world"));
    assert_eq!(pick("teh", &["the", "the"]).as_deref(), Some("the"));
    assert_eq!(pick("teh", &["the", "The"]), None);
    assert_eq!(pick("wellknown", &["well-known", "wellknoun"]), None);
    assert_eq!(
        pick("infact", &["in act", "infect"]).as_deref(),
        Some("infect")
    );
    assert_eq!(pick("Teh", &["teh"]), None);
    assert_eq!(pick("", &["a"]), None);
    assert!(may_change("", false));
    assert!(may_change("\u{10400}ab", false));
    assert_eq!(
        pick("\u{10400}ab", &["\u{10400}ba"]).as_deref(),
        Some("\u{10400}ba")
    );
    assert!(!may_change("iPone", true));
    assert!(!may_change("AbCd", true));
}

#[test]
fn utf16_correction_seams_match_str_helpers() {
    let u = |text: &str| -> Vec<u16> { text.encode_utf16().collect() };
    assert!(may_change_utf16(&u("teh"), false));
    assert!(!may_change_utf16(&u("Teh"), false));
    assert!(may_change_utf16(&u("Teh"), true));
    assert!(!may_change_utf16(&u("TEH"), true));
    assert!(may_change_utf16(&[0xD800, 0x0061, 0x0062], false));

    let tech = u("tech");
    let the = u("the");
    let eh = u("eh");
    assert_eq!(
        choice_utf16(&u("teh"), &[&tech, &the, &eh]),
        Some(the.clone())
    );
    assert_eq!(choice_utf16(&u("Teh"), &[&the]), Some(u("The")));
    let broken_src = [0xD800, 0x0061, 0x0062];
    let broken_dst = [0xD800, 0x0062, 0x0061];
    assert_eq!(
        choice_utf16(&broken_src, &[&broken_dst]),
        Some(broken_dst.to_vec())
    );
}
