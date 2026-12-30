use crate::{LoomBridgeAnswer, find, keep, scroll::ControlRect};
use loom_motion::{
    Insets, Point, Rect, Size,
    split::{Accessory, Act, Ask, Docked, Drag, Host, Mode, Proportion, Request, Split, Tokens, TrailingHost},
};
use std::sync::Mutex;

#[repr(C)]
pub struct LoomSplitHost {
    width: f64,
    height: f64,
    now: f64,
    folds: bool,
    changes: bool,
    hides_list: bool,
    list_trails: bool,
    right_to_left: bool,
    resizes: bool,
    reduces_motion: bool,
    has_window: bool,
    is_shown: bool,
    awaits_layout: bool,
    has_owner: bool,
}

impl From<LoomSplitHost> for Host {
    fn from(host: LoomSplitHost) -> Self {
        Self {
            size: Size { width: host.width, height: host.height },
            now: host.now,
            folds: host.folds,
            changes: host.changes,
            hides_list: host.hides_list,
            list_trails: host.list_trails,
            right_to_left: host.right_to_left,
            resizes: host.resizes,
            reduces_motion: host.reduces_motion,
            has_window: host.has_window,
            is_shown: host.is_shown,
            awaits_layout: host.awaits_layout,
            has_owner: host.has_owner,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LoomSplitInsets {
    top: f64,
    leading: f64,
    bottom: f64,
    trailing: f64,
    is_live: bool,
}

impl From<LoomSplitInsets> for Insets {
    fn from(insets: LoomSplitInsets) -> Self {
        let LoomSplitInsets { top, leading, bottom, trailing, .. } = insets;
        Self { top, leading, bottom, trailing }
    }
}

#[repr(C)]
#[derive(Default)]
pub struct LoomSplitRequest {
    width: f64,
    content_minimum: f64,
    animated: bool,
    floats: bool,
    is_pop: bool,
}

impl LoomSplitRequest {
    fn of(self, pane: u64) -> Request {
        Request {
            pane: (pane != 0).then_some(pane),
            width: self.width,
            content_minimum: self.content_minimum,
            animated: self.animated,
            floats: self.floats,
            is_pop: self.is_pop,
        }
    }
}

#[repr(C)]
#[derive(Default)]
pub struct LoomSplitDocked {
    is_covered: bool,
    has_current: bool,
    sees_current: bool,
}

impl From<LoomSplitDocked> for Docked {
    fn from(docked: LoomSplitDocked) -> Self {
        let LoomSplitDocked { is_covered, has_current, sees_current } = docked;
        Self { is_covered, has_current, sees_current }
    }
}

#[repr(C)]
#[derive(Default)]
pub struct LoomSplitAsk {
    frame: ControlRect,
    insets: LoomSplitInsets,
    request: LoomSplitRequest,
    min: f64,
    max: f64,
    collapsed_width: f64,
    mode: i64,
    index: usize,
    pane: u64,
    docked: LoomSplitDocked,
    kind: u32,
    animated: bool,
    is_on: bool,
}

impl From<LoomSplitAsk> for Ask {
    fn from(ask: LoomSplitAsk) -> Self {
        let LoomSplitAsk { frame, pane, .. } = ask;
        let proportion = Proportion { min: ask.min, max: ask.max };
        match ask.kind {
            1 => Self::Insert {
                pane,
                index: ask.index,
                proportion,
                frame: Rect::new(frame.x, frame.y, frame.width, frame.height),
                is_fixed: ask.is_on,
            },
            2 => Self::Remove(pane),
            3 => Self::Fix(pane, ask.is_on),
            4 => Self::Resize(pane, proportion),
            5 => Self::Accessory(Accessory { pane, trails: ask.is_on, collapsed_width: ask.collapsed_width }, ask.min),
            6 => Self::Mode(mode(ask.mode)),
            7 => Self::Range(mode(ask.mode), proportion),
            8 => Self::Fold,
            9 => Self::Slide { animated: ask.animated, folds: ask.is_on },
            10 => Self::BeginSlide,
            11 => Self::FollowWidth,
            12 => Self::FollowPanes,
            13 => Self::Arrange,
            14 => Self::Dock(TrailingHost {
                size: Size { width: frame.width, height: frame.height },
                top: frame.y,
                insets: ask.insets.into(),
                is_split: ask.is_on,
            }),
            15 => Self::Draw,
            16 => Self::Step,
            17 => {
                let grab = Point { x: frame.x, y: frame.y };
                let moved = Point { x: frame.width, y: frame.height };
                Self::Drag(Drag { begins: ask.animated, grab, moved }, ask.is_on)
            }
            18 => Self::Release,
            19 => Self::Request(ask.request.of(pane), ask.docked.into()),
            20 => Self::Resume(ask.docked.into()),
            _ => Self::Look,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LoomSplitAct {
    frame: ControlRect,
    leading: f64,
    trailing: f64,
    pane: u64,
    kind: u32,
    animated: bool,
    is_on: bool,
    leaves: bool,
    silent: bool,
    is_current: bool,
    empties: bool,
    changed: bool,
    has_handle: bool,
    has_backdrop: bool,
    docks: bool,
}

impl From<Act> for LoomSplitAct {
    fn from(act: Act) -> Self {
        let make = |kind| Self { kind, ..Self::default() };
        let pane = |kind, pane, animated| Self { kind, pane, animated, ..Self::default() };
        let place = |kind, pane, frame| Self { kind, pane, frame: rect(frame), ..Self::default() };
        match act {
            Act::Notice => make(1),
            Act::Layout => make(2),
            Act::Run => make(3),
            Act::Rest => make(4),
            Act::BeginResize => make(5),
            Act::EndResize => make(6),
            Act::Own(id) => pane(7, id, false),
            Act::WillAppear(id, animated) => pane(8, id, animated),
            Act::DidAppear(id, animated) => pane(9, id, animated),
            Act::WillDisappear(id, animated) => pane(10, id, animated),
            Act::DidDisappear(id, animated) => pane(11, id, animated),
            Act::Remove(removal) => Self {
                leaves: removal.leaves,
                silent: removal.is_silent,
                is_current: removal.is_current,
                empties: removal.empties,
                ..pane(12, removal.pane, removal.animated)
            },
            Act::Raise(id) => pane(13, id, false),
            Act::Resume(id) => pane(14, id.unwrap_or(0), false),
            Act::Shift(id, x) => Self { leading: x, ..pane(15, id, false) },
            Act::Host { reserved, docks } => {
                Self { leading: reserved.unwrap_or(0.), is_on: reserved.is_some(), docks, ..make(16) }
            }
            Act::Slot(id, slot) => Self { leading: slot.leading, trailing: slot.trailing, ..place(17, id, slot.frame) },
            Act::Overlay(id, is_on) => Self { is_on, ..pane(18, id, false) },
            Act::Dock { pane: id, reserves } => Self { is_on: reserves, ..pane(19, id, false) },
            Act::Draw(None) => make(20),
            Act::Draw(Some(drawing)) => Self {
                frame: drawing.handle.map(rect).unwrap_or_default(),
                leading: drawing.backdrop.map_or(0., |(x, _)| x),
                trailing: drawing.backdrop.map_or(0., |(_, dim)| dim),
                changed: true,
                has_handle: drawing.handle.is_some(),
                has_backdrop: drawing.backdrop.is_some(),
                docks: drawing.docks,
                ..make(20)
            },
            Act::Place(id, frame) => place(21, id, frame),
            Act::PlaceDock(frame) => place(22, 0, frame),
            Act::Hold(frame) => place(23, 0, frame),
            Act::Mount(id, frame) => place(24, id, frame),
            Act::Cursor => make(25),
            Act::Resize(point) => {
                Self { frame: ControlRect { x: point.x, y: point.y, ..Default::default() }, ..make(26) }
            }
            Act::Fold(is_on) => Self { is_on, ..make(27) },
            Act::Release => make(28),
            Act::Forget(id) => pane(29, id, false),
        }
    }
}

#[repr(C)]
#[derive(Default)]
pub struct LoomSplitPlan {
    handle: ControlRect,
    slot: ControlRect,
    backdrop: ControlRect,
    fixed_width: f64,
    corner: f64,
    resize_x: f64,
    resize_y: f64,
    fixed_count: usize,
    act_count: usize,
    current: u64,
    docked: u64,
    mode: i64,
    is_automatic: bool,
    is_folding: bool,
    is_animating: bool,
    has_handle: bool,
    has_slot: bool,
    has_backdrop: bool,
    list_on_right: bool,
}

const MODES: [Mode; 5] = [Mode::None, Mode::Single, Mode::Dual, Mode::Triple, Mode::Minimized];

fn mode(number: i64) -> Mode {
    number.checked_add(1).and_then(|index| MODES.get(usize::try_from(index).ok()?)).copied().unwrap_or_default()
}

fn rect(frame: Rect) -> ControlRect {
    ControlRect { x: frame.origin.x, y: frame.origin.y, width: frame.size.width, height: frame.size.height }
}

pub fn new() -> LoomBridgeAnswer {
    keep(|_| 0, || Some(Mutex::new(Split::default())))
}

pub fn with<R: Default>(id: u64, work: impl FnOnce(&mut Split) -> R) -> R {
    let split = find::<Mutex<Split>>(id);
    split.and_then(|split| split.lock().ok().map(|mut split| work(&mut split))).unwrap_or_default()
}

pub fn set_tokens(id: u64, names: Option<&[u8]>, sizes: Option<&[usize]>, values: Option<&[f64]>) {
    with(id, |split| {
        let tokens = split.tokens_mut();
        *tokens = Tokens::default();
        let mut rest = names.unwrap_or_default();
        for (&size, &value) in sizes.unwrap_or_default().iter().zip(values.unwrap_or_default()) {
            let Some((name, after)) = rest.split_at_checked(size) else {
                return;
            };
            rest = after;
            if let Ok(name) = str::from_utf8(name) {
                tokens.set(name, value);
            }
        }
    });
}

pub fn tell(id: u64, host: LoomSplitHost, ask: LoomSplitAsk, panes: Option<&[LoomSplitInsets]>) -> LoomSplitPlan {
    let panes: Vec<_> = panes.unwrap_or_default().iter().map(|&item| item.is_live.then(|| item.into())).collect();
    with(id, |split| {
        split.tell(host.into(), ask.into(), &panes);
        plan(split)
    })
}

pub fn take_acts(id: u64, output: Option<&mut [LoomSplitAct]>) -> bool {
    with(id, |split| {
        let Some(output) = output.filter(|output| output.len() == split.act_count()) else {
            return false;
        };
        for (slot, act) in output.iter_mut().zip(split.take_acts()) {
            *slot = act.into();
        }
        true
    })
}

fn plan(split: &Split) -> LoomSplitPlan {
    let (slot, backdrop) = (split.slot(), split.backdrop());
    let handle = rect(split.handle());
    let resize = split.resize_point(Point { x: handle.x + handle.width / 2., y: handle.y + handle.height / 2. });
    LoomSplitPlan {
        handle,
        slot: slot.map(rect).unwrap_or_default(),
        backdrop: backdrop.map(rect).unwrap_or_default(),
        fixed_width: split.fixed_leading_width(),
        corner: split.tokens().corner,
        resize_x: resize.x,
        resize_y: resize.y,
        fixed_count: split.fixed_count(),
        act_count: split.act_count(),
        current: split.current().unwrap_or(0),
        docked: split.docked().unwrap_or(0),
        mode: split.mode() as i64 - 1,
        is_automatic: split.is_automatic(),
        is_folding: split.is_folding(),
        is_animating: split.is_animating(),
        has_handle: split.mode().has_handle(),
        has_slot: slot.is_some(),
        has_backdrop: backdrop.is_some(),
        list_on_right: split.list_on_right(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(id: u64) -> Tokens {
        with(id, |split| *split.tokens())
    }

    #[test]
    fn the_tokens_of_a_theme_arrive_in_one_call() {
        let id = new().id;
        let names = b"navigationCornerRadiussplitHandleWidth";
        set_tokens(id, Some(names), Some(&[22, 16]), Some(&[16., 12.]));
        assert_eq!(tokens(id), Tokens { corner: 16., handle_width: 12., ..Tokens::default() });
        set_tokens(id, Some(b"splitDim"), Some(&[8]), Some(&[50.]));
        assert_eq!(tokens(id), Tokens { dim: 0.5, ..Tokens::default() }, "a new list replaces the old one");
        set_tokens(id, Some(b"\xffsplitDim"), Some(&[1, 8]), Some(&[1., 40.]));
        assert_eq!(tokens(id), Tokens { dim: 0.4, ..Tokens::default() }, "a broken name is passed over");
        set_tokens(id, Some(b"splitDimsplitSlide"), Some(&[8, 99]), Some(&[30., 7.]));
        assert_eq!(tokens(id), Tokens { dim: 0.3, ..Tokens::default() }, "a size past the end stops the list");
        set_tokens(id, Some(b"splitDim"), Some(&[8]), None);
        assert_eq!(tokens(id), Tokens::default());
        set_tokens(id, None, None, None);
        assert_eq!(tokens(id), Tokens::default());
    }

    fn host(list_trails: bool) -> LoomSplitHost {
        LoomSplitHost {
            width: 1000.,
            height: 300.,
            now: 0.,
            folds: false,
            changes: true,
            hides_list: false,
            list_trails,
            right_to_left: false,
            resizes: false,
            reduces_motion: false,
            has_window: true,
            is_shown: true,
            awaits_layout: false,
            has_owner: false,
        }
    }

    const LIVE: LoomSplitInsets = LoomSplitInsets { top: 0., leading: 0., bottom: 0., trailing: 0., is_live: true };

    fn two_panes() -> u64 {
        let id = new().id;
        for (pane, min) in [(1, 300.), (2, 0.)] {
            let index = usize::from(pane == 2);
            let ask = LoomSplitAsk { kind: 1, pane, index, min, max: min, ..Default::default() };
            tell(id, host(false), ask, Some(&[LIVE; 2][..=index]));
        }
        id
    }

    fn acts(id: u64, count: usize) -> Vec<LoomSplitAct> {
        let mut acts = vec![LoomSplitAct::default(); count];
        assert!(take_acts(id, Some(&mut acts)));
        acts
    }

    #[test]
    fn the_plan_tells_the_resize_point_of_its_handle() {
        let id = two_panes();
        let left = tell(id, host(false), LoomSplitAsk { kind: 13, ..Default::default() }, Some(&[LIVE; 2]));
        let middle = Point { x: left.handle.x + left.handle.width / 2., y: left.handle.y + left.handle.height / 2. };
        assert_eq!([left.resize_x, left.resize_y], [middle.x, middle.y]);
        let right = tell(id, host(true), LoomSplitAsk::default(), Some(&[LIVE; 2]));
        let middle =
            Point { x: right.handle.x + right.handle.width / 2., y: right.handle.y + right.handle.height / 2. };
        let told = with(id, |split| split.resize_point(middle));
        assert_eq!([right.resize_x, right.resize_y], [told.x, told.y]);
        assert_eq!(right.resize_x, 1000. - middle.x);
    }

    #[test]
    fn the_list_of_one_step_is_taken_whole_and_once() {
        let id = two_panes();
        let waiting = tell(id, host(false), LoomSplitAsk::default(), Some(&[LIVE; 2])).act_count;
        assert!(!take_acts(id, Some(&mut vec![LoomSplitAct::default(); waiting + 1])), "a list of another length");
        assert!(!take_acts(id, None));
        assert_eq!(acts(id, waiting).len(), waiting);
        let plan = tell(id, host(false), LoomSplitAsk { kind: 13, ..Default::default() }, Some(&[LIVE; 2]));
        let kinds: Vec<_> = acts(id, plan.act_count).iter().map(|act| (act.kind, act.pane)).collect();
        assert_eq!(kinds, [(17, 1), (17, 2), (20, 0), (21, 1), (21, 2)], "slots, the page, the frames");
        assert_eq!(tell(id, host(false), LoomSplitAsk::default(), Some(&[LIVE; 2])).act_count, 0);
    }

    #[test]
    fn a_lost_pane_gives_its_width_back_before_the_answer() {
        let id = two_panes();
        let fix = || LoomSplitAsk { kind: 3, pane: 1, is_on: true, ..Default::default() };
        assert_eq!(tell(id, host(false), fix(), Some(&[LIVE; 2])).fixed_count, 1);
        let gone = LoomSplitInsets { is_live: false, ..LIVE };
        assert_eq!(tell(id, host(false), LoomSplitAsk::default(), Some(&[gone, LIVE])).fixed_count, 0);
    }
}
