use crate::class::{Class, after, before, decode, find};
use crate::pattern::{Assertion, Node, Pattern};
use crate::table::Reader;
use crate::{Match, UNSET};
use std::sync::Mutex;

pub(crate) type Place = u16;

#[derive(Clone, Copy)]
pub(crate) enum Step {
    Accept,
    Class(Place, Place),
    Assert(Assertion, Place),
    Save(bool, Place),
    Split(Place, Place, Place),
    Run(Place, Place, Place, bool),
}

pub(crate) struct Search {
    pub(crate) steps: Vec<Step>,
    pub(crate) classes: Vec<Class>,
    pub(crate) start: Place,
    pub(crate) anchored: bool,
    pub(crate) has_boundary: bool,
    reader: Mutex<Reader>,
    is_simple: bool,
    lead: Option<Place>,
    group: usize,
    starts: [u64; 4],
    listed: Vec<(Place, Option<Place>)>,
    can_be_empty: bool,
    prefix: Vec<u8>,
    joins: Place,
}

enum Job {
    Go(Place, usize),
    Back(Place, usize, usize),
    Slot(bool, usize),
}

#[derive(Default)]
pub(crate) struct Scratch {
    seen: Vec<u64>,
    width: usize,
    jobs: Vec<Job>,
    far: usize,
}

struct First {
    starts: [u64; 4],
    wide: Vec<(Place, Option<Place>)>,
    accepts: bool,
    ends: bool,
    asserts: bool,
}

fn merged(node: &Node, classes: &[Class], group: usize) -> Option<Class> {
    match node {
        Node::Class(index) => Some(classes[*index].clone()),
        Node::Group(index, body) if group != *index => merged(body, classes, group),
        Node::Either(nodes) => {
            let mut nodes = nodes.iter().map(|node| merged(node, classes, group));
            let first = nodes.next()??;
            nodes.try_fold(first, |class, other| class.union(&other?))
        }
        _ => None,
    }
}

fn literal_prefix(node: &Node, classes: &[Class], prefix: &mut Vec<u8>) -> bool {
    match node {
        Node::Class(index) => classes[*index].literal.map(|byte| prefix.push(byte)).is_some(),
        Node::Group(_, body) => literal_prefix(body, classes, prefix),
        Node::Sequence(nodes) => nodes.iter().all(|node| literal_prefix(node, classes, prefix)),
        Node::Repeat(body, least, most) if *least > 0 => {
            let times = if *most == Some(*least) { *least } else { 1 };
            (0..times).all(|_| literal_prefix(body, classes, prefix)) && *most == Some(*least)
        }
        _ => false,
    }
}

impl Search {
    pub(crate) fn new(pattern: Pattern, group: usize) -> Search {
        let mut prefix = Vec::new();
        literal_prefix(&pattern.tree, &pattern.classes, &mut prefix);
        let mut search = Search {
            steps: vec![Step::Accept],
            classes: pattern.classes,
            group,
            start: 0,
            starts: [0; 4],
            listed: Vec::new(),
            anchored: false,
            has_boundary: false,
            reader: Mutex::default(),
            is_simple: false,
            lead: None,
            can_be_empty: false,
            prefix,
            joins: 0,
        };
        search.start = search.compile(&pattern.tree, 0);
        for index in 0..search.steps.len() {
            if let Step::Run(join, class, next, _) = search.steps[index] {
                search.steps[index] = Step::Run(join, class, next, search.is_sure(class, next));
            }
        }
        search.anchored = search.is_anchored();
        search.has_boundary =
            search.steps.iter().any(|step| matches!(step, Step::Assert(Assertion::Boundary | Assertion::Interior, _)));
        search.is_simple =
            search.anchored && !search.steps.iter().any(|step| matches!(step, Step::Split(..) | Step::Run(.., false)));
        search.lead = search.leading_run();
        let first = search.first(search.start);
        (search.starts, search.can_be_empty) = (first.starts, first.accepts || first.ends);
        if first.wide.iter().all(|&(index, _)| search.classes[usize::from(index)].has_list()) {
            search.listed = first.wide;
        }
        search
    }

    fn push(&mut self, step: Step) -> Place {
        self.steps.push(step);
        self.steps.len() as Place - 1
    }

    fn join(&mut self) -> Place {
        self.joins += 1;
        self.joins - 1
    }

    fn compile(&mut self, node: &Node, next: Place) -> Place {
        if let Some(class) = merged(node, &self.classes, self.group) {
            let index = self.index(class);
            return self.push(Step::Class(index, next));
        }
        match node {
            Node::Class(index) => self.push(Step::Class(*index as Place, next)),
            Node::Assert(test) => self.push(Step::Assert(*test, next)),
            Node::Sequence(nodes) => nodes.iter().rev().fold(next, |next, node| self.compile(node, next)),
            Node::Either(nodes) => {
                let mut starts: Vec<Place> = nodes.iter().rev().map(|node| self.compile(node, next)).collect();
                let last = starts.remove(0);
                starts.into_iter().fold(last, |tail, start| {
                    let join = self.join();
                    self.push(Step::Split(join, start, tail))
                })
            }
            Node::Group(index, body) if self.group == *index => {
                let end = self.push(Step::Save(true, next));
                let body = self.compile(body, end);
                self.push(Step::Save(false, body))
            }
            Node::Group(_, body) => self.compile(body, next),
            Node::Repeat(body, least, most) => {
                let mut tail = next;
                let mut required = *least;
                if let Some(most) = most {
                    for _ in *least..*most {
                        let start = self.compile(body, tail);
                        let join = self.join();
                        tail = self.push(Step::Split(join, start, next));
                    }
                } else if let Some(class) = merged(body, &self.classes, self.group) {
                    let (index, join) = (self.index(class), self.join());
                    tail = self.push(Step::Run(join, index, next, false));
                } else {
                    let join = self.join();
                    tail = self.push(Step::Accept);
                    let start = self.compile(body, tail);
                    self.steps[usize::from(tail)] = Step::Split(join, start, next);
                    if *least > 0 {
                        tail = start;
                        required -= 1;
                    }
                }
                (0..required).fold(tail, |tail, _| self.compile(body, tail))
            }
        }
    }

    fn index(&mut self, class: Class) -> Place {
        let index = self.classes.iter().position(|other| *other == class).unwrap_or(self.classes.len());
        if index == self.classes.len() {
            self.classes.push(class);
        }
        index as Place
    }

    fn first(&self, start: Place) -> First {
        let mut first = First { starts: [0; 4], wide: Vec::new(), accepts: false, ends: false, asserts: false };
        let mut seen = vec![false; self.steps.len()];
        let mut stack = vec![start];
        while let Some(place) = stack.pop() {
            if std::mem::replace(&mut seen[usize::from(place)], true) {
                continue;
            }
            let mut add = |index: Place, next| {
                let more = self.classes[usize::from(index)].leads();
                first.starts.iter_mut().zip(more).for_each(|(word, more)| *word |= more);
                if self.classes[usize::from(index)].is_wide() {
                    first.wide.push((index, next));
                }
            };
            match self.steps[usize::from(place)] {
                Step::Accept => first.accepts = true,
                Step::Class(index, next) => add(
                    index,
                    match self.steps[usize::from(next)] {
                        Step::Class(second, _) => Some(second),
                        _ => None,
                    },
                ),
                Step::Assert(Assertion::End, _) => first.ends = true,
                Step::Assert(_, next) => {
                    first.asserts = true;
                    stack.push(next);
                }
                Step::Save(_, next) => stack.push(next),
                Step::Split(_, a, b) => stack.extend([a, b]),
                Step::Run(_, index, next, _) => {
                    add(index, None);
                    stack.push(next);
                }
            }
        }
        first
    }

    fn is_sure(&self, class: Place, next: Place) -> bool {
        let (first, class) = (self.first(next), &self.classes[usize::from(class)]);
        !(first.accepts && first.asserts) && class.leads().iter().zip(first.starts).all(|(a, b)| a & b == 0)
    }

    fn leading_run(&self) -> Option<Place> {
        let (mut place, mut lead) = (self.start, None);
        loop {
            match self.steps[usize::from(place)] {
                Step::Save(_, next) => place = next,
                Step::Class(class, next) if lead.is_none_or(|lead| lead == class) => {
                    (place, lead) = (next, Some(class))
                }
                Step::Run(_, class, _, true) => return lead.filter(|&lead| lead == class),
                _ => return None,
            }
        }
    }

    fn is_anchored(&self) -> bool {
        let mut seen = vec![false; self.steps.len()];
        let mut stack = vec![self.start];
        while let Some(place) = stack.pop() {
            if std::mem::replace(&mut seen[usize::from(place)], true) {
                continue;
            }
            match self.steps[usize::from(place)] {
                Step::Assert(Assertion::Start, _) => {}
                Step::Save(_, next) => stack.push(next),
                Step::Split(_, a, b) => stack.extend([a, b]),
                _ => return false,
            }
        }
        true
    }

    fn next_start(&self, text: &[u8], from: usize) -> Option<usize> {
        if self.can_be_empty {
            return Some(from);
        }
        if !self.prefix.is_empty() {
            return find(text, from, &self.prefix);
        }
        if !self.listed.is_empty() {
            return self.next_listed(text, from);
        }
        self.next_byte(text, from)
    }

    fn next_byte(&self, text: &[u8], from: usize) -> Option<usize> {
        let starts = &self.starts;
        text.get(from..)?
            .iter()
            .position(|&byte| starts[usize::from(byte >> 6)] >> (byte & 63) & 1 != 0)
            .map(|index| from + index)
    }

    #[inline(never)]
    fn next_listed(&self, text: &[u8], from: usize) -> Option<usize> {
        let mut at = from;
        while let Some(&byte) = text.get(at) {
            if self.starts[usize::from(byte >> 6)] >> (byte & 63) & 1 == 0 {
                at += 1;
                continue;
            }
            if byte < 128 {
                return Some(at);
            }
            let (scalar, next) = decode(text, at);
            if self.listed.iter().any(|&(index, following)| {
                self.classes[usize::from(index)].accepts_wide(scalar)
                    && following.is_none_or(|i| self.classes[usize::from(i)].step(text, next).is_some())
            }) {
                return Some(at);
            }
            at = next;
        }
        None
    }

    pub(crate) fn find(&self, text: &[u8], from: usize, scratch: &mut Scratch) -> Option<Match> {
        if self.anchored && from > 0 {
            return None;
        }
        let mut start = self.next_start(text, from)?;
        scratch.prepare(usize::from(self.joins), text, start);
        loop {
            let found = self.attempt(text, start, scratch);
            if found.is_some() || self.anchored || start >= text.len() {
                return found;
            }
            let past = self.lead.map_or(0, |class| self.classes[usize::from(class)].run(text, start));
            start = self.next_start(text, past.max(after(text, start)))?;
        }
    }

    pub(crate) fn matches(&self, text: &[u8]) -> bool {
        let reader = if self.is_simple { None } else { self.reader.try_lock().ok() };
        let known = reader.and_then(|mut reader| reader.matches(self, text));
        known.unwrap_or_else(|| self.find(text, 0, &mut Scratch::default()).is_some())
    }

    fn attempt(&self, text: &[u8], start: usize, scratch: &mut Scratch) -> Option<Match> {
        let (mut place, mut at) = (self.start, start);
        let mut slots = (UNSET, UNSET);
        loop {
            match self.steps[usize::from(place)] {
                Step::Accept => {
                    scratch.jobs.clear();
                    return Some(Match { start, end: at, group: if self.group == 0 { (start, at) } else { slots } });
                }
                Step::Class(index, next) => {
                    if let Some(end) = self.classes[usize::from(index)].step(text, at) {
                        (place, at) = (next, end);
                        continue;
                    }
                }
                Step::Assert(test, next) => {
                    if test.holds(text, at) {
                        place = next;
                        continue;
                    }
                }
                Step::Save(is_end, next) => {
                    let slot = if is_end { &mut slots.1 } else { &mut slots.0 };
                    scratch.jobs.push(Job::Slot(is_end, std::mem::replace(slot, at)));
                    place = next;
                    continue;
                }
                Step::Split(join, first, second) => {
                    if !scratch.has_seen(join, at) {
                        scratch.visit(join, at, at);
                        scratch.jobs.push(Job::Go(second, at));
                        place = first;
                        continue;
                    }
                }
                Step::Run(join, index, next, sure) => {
                    let limit = scratch.next_seen(join, at);
                    if limit != at {
                        let mut end = self.classes[usize::from(index)].run(&text[..limit.min(text.len())], at);
                        scratch.visit(join, at, end);
                        if end < limit || !sure {
                            if end == limit {
                                end = before(text, end);
                            }
                            if end > at && !sure {
                                scratch.jobs.push(Job::Back(next, at, end));
                            }
                            (place, at) = (next, end);
                            continue;
                        }
                    }
                }
            }
            loop {
                match scratch.jobs.pop()? {
                    Job::Slot(is_end, old) => *(if is_end { &mut slots.1 } else { &mut slots.0 }) = old,
                    Job::Go(next, old) => {
                        (place, at) = (next, old);
                        break;
                    }
                    Job::Back(next, low, high) => {
                        let previous = before(text, high);
                        if previous > low {
                            scratch.jobs.push(Job::Back(next, low, previous));
                        }
                        (place, at) = (next, previous);
                        break;
                    }
                }
            }
        }
    }
}

impl Scratch {
    fn prepare(&mut self, joins: usize, text: &[u8], from: usize) {
        if self.width == 0 {
            self.width = text.len() / 64 + 1;
            self.seen = vec![0; joins * self.width];
        }
        for at in from..after(text, from) {
            self.seen.iter_mut().skip(at / 64).step_by(self.width).for_each(|word| *word &= !(1 << (at % 64)));
        }
    }

    fn has_seen(&self, join: Place, at: usize) -> bool {
        self.seen[usize::from(join) * self.width + at / 64] >> (at % 64) & 1 != 0
    }

    fn next_seen(&self, join: Place, at: usize) -> usize {
        let row = &self.seen[usize::from(join) * self.width..][..self.width];
        let mut index = at / 64;
        let mut word = row[index] >> (at % 64) << (at % 64);
        while word == 0 {
            index += 1;
            if index > self.far / 64 {
                return UNSET;
            }
            word = row[index];
        }
        index * 64 + word.trailing_zeros() as usize
    }

    fn visit(&mut self, join: Place, from: usize, to: usize) {
        self.far = self.far.max(to);
        let row = &mut self.seen[usize::from(join) * self.width..][..self.width];
        let (first, last) = (from / 64, to / 64);
        let (low, high) = (!0 << (from % 64), !0 >> (63 - to % 64));
        if first == last {
            row[first] |= low & high;
        } else {
            row[first] |= low;
            row[first + 1..last].fill(!0);
            row[last] |= high;
        }
    }
}
