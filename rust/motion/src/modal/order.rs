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
