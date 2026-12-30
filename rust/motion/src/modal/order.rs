#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct Member {
    pub here: bool,
    pub shown: bool,
    pub closing: bool,
    pub blocks: bool,
    pub attached: bool,
    pub full: bool,
    pub blur: bool,
    pub sets_blur: bool,
    pub alpha: f64,
}

impl Member {
    fn dims(&self) -> bool {
        self.attached && !self.full && !self.blur && self.alpha > 0. && self.alpha < 1.
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Order {
    pub keys: isize,
    pub top: isize,
    pub blur: isize,
    pub dimmed: isize,
}

impl Order {
    pub const NONE: Self = Self { keys: -1, top: -1, blur: -1, dimmed: -1 };
}

fn place(index: Option<usize>) -> isize {
    index.map_or(-1, |index| index as isize)
}

pub fn order(members: &mut [Member], changing: isize, closing: bool) -> Order {
    let changing = usize::try_from(changing).ok();
    for (index, member) in members.iter_mut().enumerate() {
        let leaves = closing && changing == Some(index);
        member.sets_blur = member.here && member.blur && !leaves;
    }
    let last = |takes: fn(&Member) -> bool| place(members.iter().rposition(takes));
    let mut dims = members
        .iter()
        .enumerate()
        .rev()
        .filter(|(index, member)| {
            member.here && member.dims() && (!member.closing || changing == Some(*index))
        })
        .map(|(index, _)| index);
    let owner = dims.next();
    Order {
        keys: last(|m| m.here && m.blocks && !m.closing),
        top: last(|m| m.shown && m.blocks && !m.closing),
        blur: last(|m| m.sets_blur),
        dimmed: place(owner.filter(|_| owner == changing).and_then(|_| dims.next())),
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct Overlay {
    pub window: u64,
    pub main: u64,
    pub source: u64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct Request {
    pub window: u64,
    pub parent: u64,
    pub key: u64,
    pub key_parent: u64,
    pub visible: bool,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Choice {
    pub existing: isize,
    pub creates: bool,
}

impl Choice {
    pub const NONE: Self = Self { existing: -1, creates: false };
}

pub fn overlay(overlays: &[Overlay], request: Request) -> Choice {
    let existing = |index| Choice { existing: index as isize, creates: false };
    if let Some(index) = overlays.iter().position(|o| o.window == request.window) {
        return existing(index);
    }
    let (main, source) = if request.parent != 0 {
        (request.parent, request.window)
    } else if request.key_parent == request.window {
        (request.window, request.key)
    } else {
        (request.window, 0)
    };
    let first = overlays.iter().position(|o| o.main == main);
    if let Some(index) = first.filter(|&i| source == 0 || overlays[i].source == source) {
        return existing(index);
    }
    if source == 0 || !request.visible {
        return Choice::NONE;
    }
    overlays
        .iter()
        .position(|o| o.main == main && o.source == source)
        .map_or(Choice { creates: true, ..Choice::NONE }, existing)
}
