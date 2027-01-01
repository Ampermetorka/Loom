use crate::class::{Class, after};
use crate::pattern::{Assertion, Node, Pattern};
use crate::{Finder, Match, UNSET};

#[derive(Clone, Copy)]
enum Step {
    Accept,
    Class(usize, usize),
    Assert(Assertion, usize),
    Save(usize, usize),
    Split(usize, usize),
    Loop(usize, usize, u32),
    Enter(usize, u32),
}

pub(crate) struct Exact {
    steps: Vec<Step>,
    classes: Vec<Class>,
    start: usize,
    loops: u32,
    group: usize,
}

enum Job {
    Go(usize, usize, u64),
    Slot(usize, usize, usize),
    Fail(usize),
}

impl Exact {
    pub(crate) fn new(pattern: Pattern, group: usize) -> Exact {
        let mut exact =
            Exact { steps: vec![Step::Accept, Step::Save(1, 0)], classes: pattern.classes, start: 0, loops: 0, group };
        let body = exact.compile(&pattern.tree, 1);
        exact.start = exact.push(Step::Save(0, body));
        exact
    }

    fn push(&mut self, step: Step) -> usize {
        self.steps.push(step);
        self.steps.len() - 1
    }

    fn compile(&mut self, node: &Node, next: usize) -> usize {
        match node {
            Node::Class(index) => self.push(Step::Class(*index, next)),
            Node::Assert(test) => self.push(Step::Assert(*test, next)),
            Node::Sequence(nodes) => nodes.iter().rev().fold(next, |next, node| self.compile(node, next)),
            Node::Either(nodes) => {
                let mut nodes = nodes.iter().rev();
                let last = nodes.next().map_or(next, |node| self.compile(node, next));
                nodes.fold(last, |tail, node| {
                    let branch = self.compile(node, next);
                    self.push(Step::Split(branch, tail))
                })
            }
            Node::Group(index, body) if *index == self.group => {
                let end = self.push(Step::Save(3, next));
                let body = self.compile(body, end);
                self.push(Step::Save(2, body))
            }
            Node::Group(_, body) => self.compile(body, next),
            Node::Repeat(body, least, Some(most)) => {
                let optional = (*least..*most).fold(next, |tail, _| {
                    let branch = self.compile(body, tail);
                    self.push(Step::Split(branch, next))
                });
                (0..*least).fold(optional, |tail, _| self.compile(body, tail))
            }
            Node::Repeat(body, least, None) => {
                let (place, index) = (self.push(Step::Accept), self.loops);
                self.loops += 1;
                let branch = self.compile(body, place);
                self.steps[place] = Step::Loop(branch, next, index);
                let tail = match least {
                    0 => return place,
                    _ if body.can_be_empty() => self.push(Step::Enter(branch, index)),
                    _ => branch,
                };
                (1..*least).fold(tail, |tail, _| self.compile(body, tail))
            }
        }
    }

    pub(crate) fn read<T>(&self, text: &[u8], read: impl Fn(Finder) -> T) -> T {
        let mut failed = vec![0; (text.len() + 1) * self.steps.len() / 64 + 1];
        let mut jobs = Vec::new();
        read(&mut |from| self.find(text, from, &mut failed, &mut jobs))
    }

    fn find(&self, text: &[u8], from: usize, failed: &mut [u64], jobs: &mut Vec<Job>) -> Option<Match> {
        let mut start = from;
        while start <= text.len() {
            let (mut place, mut at, mut active, mut slots) = (self.start, start, 0u64, [UNSET; 4]);
            loop {
                let state = at * self.steps.len() + place;
                let next = match self.steps[place] {
                    Step::Accept => {
                        jobs.clear();
                        let group = if self.group == 0 { (slots[0], slots[1]) } else { (slots[2], slots[3]) };
                        return Some(Match { start: slots[0], end: slots[1], group });
                    }
                    Step::Loop(_, second, index) if active >> index & 1 != 0 => {
                        Some((second, at, active & !(1 << index)))
                    }
                    _ if failed[state / 64] >> (state % 64) & 1 != 0 => None,
                    Step::Class(index, next) => {
                        failed[state / 64] |= 1 << (state % 64);
                        self.classes[index].step(text, at).map(|end| (next, end, 0))
                    }
                    Step::Assert(test, next) => {
                        jobs.push(Job::Fail(state));
                        test.holds(text, at).then_some((next, at, active))
                    }
                    Step::Save(slot, next) => {
                        jobs.push(Job::Slot(state, slot, std::mem::replace(&mut slots[slot], at)));
                        Some((next, at, active))
                    }
                    Step::Enter(branch, index) => {
                        jobs.push(Job::Fail(state));
                        Some((branch, at, active | 1 << index))
                    }
                    Step::Split(first, second) => {
                        jobs.push(Job::Go(state, second, active));
                        Some((first, at, active))
                    }
                    Step::Loop(first, second, index) => {
                        jobs.push(Job::Go(state, second, active));
                        Some((first, at, active | 1 << index))
                    }
                };
                if let Some(next) = next {
                    (place, at, active) = next;
                    continue;
                }
                let retry = loop {
                    match jobs.pop() {
                        Some(Job::Slot(state, slot, old)) => {
                            slots[slot] = old;
                            failed[state / 64] |= 1 << (state % 64);
                        }
                        Some(Job::Fail(state)) => failed[state / 64] |= 1 << (state % 64),
                        Some(Job::Go(state, second, active)) => {
                            jobs.push(Job::Fail(state));
                            break Some((second, state / self.steps.len(), active));
                        }
                        None => break None,
                    }
                };
                match retry {
                    Some(next) => (place, at, active) = next,
                    None => break,
                }
            }
            start = after(text, start);
        }
        None
    }
}
