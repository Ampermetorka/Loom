use std::sync::LazyLock;

const EMOJI: u8 = 1;
const EMOJI_PRESENTATION: u8 = 2;

pub fn emoji_properties(letter: char) -> u8 {
    static PAGES: LazyLock<Vec<Option<Box<[u8; 256]>>>> = LazyLock::new(|| {
        let mut pages = Vec::new();
        for row in include_str!("../unicode/emoji-properties.tsv").lines() {
            let mut fields = row.split_whitespace();
            let start: usize = fields.next().unwrap().parse().unwrap();
            let end: usize = fields.next().unwrap().parse().unwrap();
            let flags = fields.next().unwrap().parse().unwrap();
            if pages.len() <= end / 256 {
                pages.resize_with(end / 256 + 1, || None);
            }
            for scalar in start..=end {
                let page = pages[scalar / 256].get_or_insert_with(|| Box::new([0; 256]));
                page[scalar % 256] = flags;
            }
        }
        pages
    });
    let scalar = letter as usize;
    PAGES.get(scalar / 256).and_then(Option::as_ref).map_or(0, |page| page[scalar % 256])
}

pub fn has_emoji_style(character: &str) -> bool {
    let mut letters = character.chars();
    match letters.next() {
        Some('0'..='9' | '#' | '*') => letters.any(|letter| letter == '\u{20e3}'),
        Some(first) => letters.next() == Some('\u{fe0f}') && emoji_properties(first) & EMOJI != 0,
        None => false,
    }
}

pub fn is_emoji(character: &str) -> bool {
    if character.len() < 2 {
        return false;
    }
    let enough = if character.chars().nth(1).is_some() { EMOJI | EMOJI_PRESENTATION } else { EMOJI_PRESENTATION };
    character.chars().any(|letter| !letter.is_ascii() && emoji_properties(letter) & enough != 0)
        || has_emoji_style(character)
}
