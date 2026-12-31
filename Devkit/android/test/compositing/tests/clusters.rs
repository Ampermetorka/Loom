#![forbid(unsafe_code)]

#[path = "../../../src/clusters.rs"]
mod clusters;

use clusters::{cluster_boundaries, snap_cluster_byte};

#[test]
fn surrounding_text_never_returns_part_of_a_subdivision_flag() {
    let england = "🏴\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}";
    let text = format!("a{england}b");
    let end = 1 + england.len();
    for offset in 2..15 {
        assert_eq!(snap_cluster_byte(&text, offset, false), (1, 1));
        assert_eq!(snap_cluster_byte(&text, offset, true), (end, 15));
    }
    assert_eq!(cluster_boundaries(&text), [(0, 0), (1, 1), (end, 15), (end + 1, 16)]);
}

#[test]
fn a_plain_black_flag_does_not_absorb_the_next_letter_or_flag() {
    assert_eq!(cluster_boundaries("🏴a🇬🇧"), [(0, 0), (4, 2), (5, 3), (13, 7)]);
}
