//! What the app gives together with the number of an attribute, so that Rust never asks it in the middle of a
//! step. A number holds only what a person chose. What the place of the text gives is not in it: the size,
//! family and weight of a heading, the slant of a pull quote, the bold of a table's header. So a change of
//! paragraph style changes no number.

use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Attribute {
    pub indivisible: bool,
    pub code: bool,
    pub link: u32,
    pub next: u32,
    pub without_link: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EmptyTexts {
    pub paragraph: u32,
    pub code: u32,
    pub quote: u32,
    pub author: u32,
    pub caption: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run<T = String> {
    pub text: T,
    pub number: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look<T = ()> {
    pub size: Option<f64>,
    pub family: Option<String>,
    pub weight: Option<f64>,
    pub italic: Option<bool>,
    pub style: T,
}

#[derive(Clone, Debug, Default)]
pub struct Numbers<T = ()> {
    attributes: HashMap<u32, (Attribute, Look<T>)>,
    pub empty: EmptyTexts,
}

impl Numbers {
    pub fn register(&mut self, number: u32, attribute: Attribute) {
        self.attributes.insert(number, (attribute, Look::default()));
    }
}

impl<T> Numbers<T> {
    pub fn look(&self, number: u32) -> Option<&Look<T>> {
        self.attributes.get(&number).map(|(_, look)| look)
    }

    pub fn registered(&self) -> impl Iterator<Item = u32> + '_ {
        self.attributes.keys().copied()
    }

    pub fn register_look(&mut self, number: u32, attribute: Attribute, look: Look<T>) -> bool {
        if self.attributes.contains_key(&number)
            || [attribute.next, attribute.without_link]
                .into_iter()
                .any(|target| target != number && !self.attributes.contains_key(&target))
            || attribute.link != 0
                && (attribute.without_link == number
                    || self.attribute(attribute.without_link).link != 0)
            || attribute.indivisible != (attribute.next != number)
            || attribute.link == 0 && attribute.without_link != number
        {
            return false;
        }
        self.attributes.insert(number, (attribute, look));
        true
    }

    pub fn remove(&mut self, number: u32) {
        self.attributes.remove(&number);
    }

    pub fn attribute(&self, number: u32) -> Attribute {
        let unknown = Attribute {
            next: number,
            without_link: number,
            ..Attribute::default()
        };
        self.attributes
            .get(&number)
            .map_or(unknown, |entry| entry.0)
    }

    pub fn include_references(&self, held: &mut HashSet<u32>) {
        let empty = self.empty;
        held.extend([
            empty.paragraph,
            empty.code,
            empty.quote,
            empty.author,
            empty.caption,
        ]);
        let mut pointed: Vec<u32> = held.iter().copied().collect();
        while let Some(number) = pointed.pop() {
            let attribute = self.attribute(number);
            for next in [attribute.next, attribute.without_link] {
                if held.insert(next) {
                    pointed.push(next);
                }
            }
        }
    }

    pub fn typing(
        &self,
        caret: usize,
        length: usize,
        at: impl Fn(usize) -> Option<u32>,
    ) -> Option<u32> {
        if length == 0 {
            return None;
        }
        let caret = caret.min(length);
        let neighbour = self.attribute(at(caret.saturating_sub(1))?);
        let next = self.attribute(neighbour.next);
        let inside = next.link != 0
            && caret > 0
            && caret < length
            && neighbour.link == next.link
            && at(caret).is_some_and(|number| self.attribute(number).link == next.link);
        Some(if next.link != 0 && !inside {
            next.without_link
        } else {
            neighbour.next
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_keeps_only_the_same_link_on_both_sides() {
        let mut numbers = Numbers::default();
        for (number, link) in [(2, 77), (3, 77), (4, 88)] {
            numbers.register(
                number,
                Attribute {
                    link,
                    next: number,
                    without_link: 1,
                    ..Attribute::default()
                },
            );
        }
        let runs = [2, 3, 4];
        let typed = |caret| numbers.typing(caret, runs.len(), |at| Some(runs[at]));
        assert_eq!(
            [typed(0), typed(1), typed(2), typed(3)],
            [Some(1), Some(2), Some(1), Some(1)]
        );
    }

    #[test]
    fn typing_follows_an_atom_before_removing_the_link() {
        let mut numbers = Numbers::default();
        numbers.register(
            2,
            Attribute {
                link: 7,
                next: 2,
                without_link: 1,
                ..Attribute::default()
            },
        );
        numbers.register(
            3,
            Attribute {
                indivisible: true,
                link: 7,
                next: 2,
                without_link: 4,
                ..Attribute::default()
            },
        );
        let runs = [3, 2];
        assert_eq!(numbers.typing(1, 2, |at| Some(runs[at])), Some(2));
        assert_eq!(numbers.typing(1, 1, |_| Some(3)), Some(1));
        numbers.register(
            5,
            Attribute {
                link: 8,
                next: 2,
                without_link: 1,
                indivisible: true,
                ..Attribute::default()
            },
        );
        assert_eq!(numbers.typing(1, 2, |_| Some(5)), Some(1));
        assert_eq!(numbers.typing(0, 0, |_| unreachable!()), None);
        assert_eq!(numbers.typing(1, 1, |_| Some(9)), Some(9));
    }
}
