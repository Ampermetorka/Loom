use crate::letters::{Letters, Shape};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Closeness {
    SameLetters,
    SwappedLetters,
    DoubledLetter,
    OneLetter,
}

impl Closeness {
    fn shortest(self) -> usize {
        match self {
            Self::SameLetters | Self::SwappedLetters => 3,
            Self::DoubledLetter => 4,
            Self::OneLetter => 5,
        }
    }
}

pub fn may_change_utf16(units: &[u16], starts_sentence: bool) -> bool {
    match Letters::usual().shape(units) {
        Shape::Lower => true,
        Shape::Title => starts_sentence,
        Shape::Upper | Shape::Mixed | Shape::MixedTitle => false,
    }
}

pub fn may_change(word: &str, starts_sentence: bool) -> bool {
    let units: Vec<u16> = word.encode_utf16().collect();
    may_change_utf16(&units, starts_sentence)
}

fn is_separator(letter: u16) -> bool {
    crate::text::is_space(letter) || matches!(letter, 0x2D | 0x2010 | 0x2011)
}

pub fn choice_utf16(written: &[u16], found: &[&[u16]]) -> Option<Vec<u16>> {
    let letters = Letters::usual();
    let source = letters.lowered(written);
    let mut best_rank: Option<Closeness> = None;
    let mut best_word: &[u16] = &[];
    let mut ambiguous = false;
    let mut splits = false;
    let mut lowered = Vec::new();
    for &candidate in found {
        if candidate.iter().copied().any(is_separator) {
            if !splits {
                splits = candidate
                    .iter()
                    .copied()
                    .filter(|&letter| !is_separator(letter))
                    .map(|letter| letters.lower(letter))
                    .eq(source.iter().copied());
            }
            continue;
        }
        lowered.clear();
        lowered.extend(candidate.iter().map(|&letter| letters.lower(letter)));
        let Some(rank) = closeness(&source, &lowered) else {
            continue;
        };
        match best_rank {
            Some(best) if rank > best => {}
            Some(best) if rank == best => {
                if candidate != best_word {
                    ambiguous = true;
                }
            }
            _ => {
                best_rank = Some(rank);
                best_word = candidate;
                ambiguous = false;
            }
        }
    }
    let rank = best_rank?;
    if ambiguous
        || source.len() < rank.shortest()
        || (splits && rank != Closeness::SameLetters)
    {
        return None;
    }
    let chosen = if letters.shape(written) == Shape::Title {
        letters.title(best_word)
    } else {
        best_word.to_vec()
    };
    if chosen == written {
        None
    } else {
        Some(chosen)
    }
}

pub fn choice(word: &str, found: &[String]) -> Option<String> {
    let written: Vec<u16> = word.encode_utf16().collect();
    let encoded: Vec<Vec<u16>> = found
        .iter()
        .map(|entry| entry.encode_utf16().collect())
        .collect();
    let slices: Vec<&[u16]> = encoded.iter().map(Vec::as_slice).collect();
    choice_utf16(&written, &slices).map(|chosen| String::from_utf16_lossy(&chosen))
}

fn shown(word: &[u16]) -> impl Iterator<Item = u16> + '_ {
    word.iter().copied().filter(|&letter| is_shown(letter))
}

fn closeness(source: &[u16], target: &[u16]) -> Option<Closeness> {
    if shown(source).eq(shown(target)) {
        return Some(Closeness::SameLetters);
    }
    if source.len().abs_diff(target.len()) >= 2 {
        return None;
    }
    let head = source
        .iter()
        .zip(target)
        .take_while(|(left, right)| left == right)
        .count();
    let tail = source[head..]
        .iter()
        .rev()
        .zip(target[head..].iter().rev())
        .take_while(|(left, right)| left == right)
        .count();
    let left = &source[head..source.len() - tail];
    let right = &target[head..target.len() - tail];
    if left.len() == 2 && right.len() == 2 {
        return (left[0] == right[1] && left[1] == right[0]).then_some(Closeness::SwappedLetters);
    }
    if left.len() >= 2 || right.len() >= 2 {
        return None;
    }
    if left.len() != right.len()
        && head > 0
        && left
            .first()
            .or(right.first())
            .is_some_and(|&letter| source[head - 1] == letter)
    {
        return Some(Closeness::DoubledLetter);
    }
    (head > 0).then_some(Closeness::OneLetter)
}

fn is_shown(letter: u16) -> bool {
    !matches!(letter, 0x27 | 0x2019)
}

#[cfg(test)]
mod tests {
    use super::{Closeness, closeness};

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn closeness_ranks_each_edit_kind() {
        assert_eq!(
            closeness(&units("dont"), &units("don't")),
            Some(Closeness::SameLetters)
        );
        assert_eq!(
            closeness(&units("dont"), &units("don\u{2019}t")),
            Some(Closeness::SameLetters)
        );
        assert_eq!(
            closeness(&units("teh"), &units("the")),
            Some(Closeness::SwappedLetters)
        );
        assert_eq!(
            closeness(&units("adress"), &units("address")),
            Some(Closeness::DoubledLetter)
        );
        assert_eq!(
            closeness(&units("untill"), &units("until")),
            Some(Closeness::DoubledLetter)
        );
        assert_eq!(
            closeness(&units("seperate"), &units("separate")),
            Some(Closeness::OneLetter)
        );
        assert_eq!(
            closeness(&units("adrs"), &units("adxrs")),
            Some(Closeness::OneLetter)
        );
        assert_eq!(closeness(&units("xd"), &units("d")), None);
        assert_eq!(closeness(&units("xello"), &units("hello")), None);
        assert_eq!(closeness(&units("tommorow"), &units("tomorrow")), None);
        assert_eq!(closeness(&units("abc"), &units("abcde")), None);
    }
}
