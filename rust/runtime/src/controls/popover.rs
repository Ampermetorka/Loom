use super::{Point, hit::HitNode, swift_max, swift_min};
use crate::layout::box_model::Size;
use crate::model::Frame;

pub fn clipped_anchor(rect: Frame, bounds: Frame) -> Option<Frame> {
    let x = swift_max(rect.x, bounds.x);
    let y = swift_max(rect.y, bounds.y);
    let width = swift_min(rect.x + rect.width, bounds.x + bounds.width) - x;
    let height = swift_min(rect.y + rect.height, bounds.y + bounds.height) - y;
    (width > 0. && height > 0.).then_some(Frame {
        x,
        y,
        width,
        height,
    })
}

pub fn visible_anchor(
    nodes: &[HitNode],
    target: u32,
    visible: Frame,
    mut rendered: impl FnMut(u32) -> Frame,
) -> Option<Frame> {
    let node = nodes.get(target as usize)?;
    if node.hidden {
        return None;
    }
    let mut rect = clipped_anchor(rendered(target), visible)?;
    let mut next = node.parent;
    for _ in 0..nodes.len() {
        let Some(id) = next else { return Some(rect) };
        let parent = nodes.get(id as usize)?;
        if parent.hidden {
            return None;
        }
        if parent.scroll_offset.is_some() || (!parent.escapes_frame && !parent.transparent) {
            rect = clipped_anchor(rect, rendered(id))?;
        }
        next = parent.parent;
    }
    None
}

const EDGE: f64 = 5.;
const GAP: f64 = 7.;
const ROOM: f64 = 17.;
const SIDES: f64 = 22.;
const REACH: f64 = 27.;
const PATIENCE: f64 = 0.2;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HoverArea {
    pub margin: Option<f64>,
    pub top: Option<f64>,
    pub bottom: Option<f64>,
    pub delay: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PopoverRequest {
    pub size: Size,
    pub height: Option<f64>,
    pub page: Size,
    pub grows_up: bool,
    pub anchor: Frame,
    pub from_top: bool,
    pub ends_at_anchor: bool,
    pub hangs: bool,
    pub inset: Point,
    pub corner: f64,
    pub area: Option<HoverArea>,
    pub pointer: Point,
    pub is_hovered: bool,
    pub is_static: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Leaving {
    Stays,
    AsksAfter(f64),
    Closes,
}

#[derive(Clone, Debug, Default)]
pub struct Popover {
    frame: Option<Frame>,
    anchor: Frame,
    grows_up: bool,
    full: f64,
    area: Option<HoverArea>,
    delay: f64,
    asks: Option<f64>,
}

fn contains(frame: Frame, point: Point) -> bool {
    (frame.x..frame.x + frame.width).contains(&point.x) && (frame.y..frame.y + frame.height).contains(&point.y)
}

fn grown(frame: Frame, sides: f64, above: f64, below: f64) -> Frame {
    Frame {
        x: frame.x - sides,
        y: frame.y - above,
        width: frame.width + 2. * sides,
        height: frame.height + above + below,
    }
}

impl Popover {
    pub fn place(&mut self, asked: &PopoverRequest) -> Option<(Frame, f64)> {
        let PopoverRequest { size, page, anchor, .. } = *asked;
        let opens = self.frame.is_none();
        if opens && !asked.is_static && (asked.is_hovered || asked.area.is_some()) && !contains(anchor, asked.pointer) {
            return None;
        }
        let full = if opens { size.height } else { self.full };
        let height = match asked.height {
            Some(height) if !(height.is_finite() && height > 0.) => return None,
            Some(height) => swift_min(full, height),
            None => size.height,
        };
        let height = swift_min(height, swift_max(0., page.height - SIDES));
        let width = swift_min(size.width, swift_max(0., page.width - SIDES));
        let start = anchor.x - if asked.ends_at_anchor { width } else { 0. };
        let edge = if asked.from_top == asked.grows_up { anchor.y + anchor.height } else { anchor.y };
        let up = if asked.grows_up { edge } else { page.height - edge } - if asked.hangs { height } else { 0. };
        let x = swift_min(swift_max(EDGE, start + asked.inset.x), swift_max(EDGE, page.width - width - ROOM)).round() + GAP;
        let y = swift_min(swift_max(EDGE, up + asked.inset.y), page.height - height - ROOM).round() + GAP;
        let frame = Frame { x, y: if asked.grows_up { y } else { page.height - y - height }, width, height };
        if opens {
            (self.area, self.full) = (asked.area, full);
            self.delay = if asked.area.is_some() { 0. } else { PATIENCE };
        }
        (self.frame, self.anchor, self.grows_up) = (Some(frame), anchor, asked.grows_up);
        Some((frame, swift_min(asked.corner, swift_min(width, height) / 2.)))
    }

    pub fn holds(&mut self, point: Point, has_question: bool) -> bool {
        let Some(frame) = self.frame else { return false };
        let over_anchor = contains(self.anchor, point);
        let Some(area) = self.area else {
            return contains(grown(frame, REACH, REACH, REACH), point) || over_anchor || has_question;
        };
        if over_anchor {
            self.delay = 0.;
            return true;
        }
        let reach = |side: Option<f64>, other: f64| side.unwrap_or(other).clamp(0., REACH);
        let margin = reach(area.margin, 0.);
        let (top, bottom) = (reach(area.top, margin), reach(area.bottom, margin));
        let (above, below) = if self.grows_up { (bottom, top) } else { (top, bottom) };
        let held = contains(grown(frame, margin, above, below), point);
        if held {
            self.delay = area.delay.unwrap_or(PATIENCE).clamp(0., 1.);
        }
        held
    }

    pub fn pointer(&mut self, point: Point, has_question: bool, is_busy: bool, now: f64) -> Leaving {
        if self.frame.is_none() || self.holds(point, has_question) {
            self.asks = None;
            return Leaving::Stays;
        }
        match self.asks {
            Some(time) if now < time => return Leaving::Stays,
            Some(_) if !is_busy => return Leaving::Closes,
            Some(_) => self.delay = swift_max(PATIENCE, self.delay),
            None => {}
        }
        self.asks = Some(now + self.delay);
        Leaving::AsksAfter(self.delay)
    }

    pub fn gives_focus_back(is_asked: bool, has_focus: bool, is_elsewhere: bool) -> bool {
        is_asked && (has_focus || !is_elsewhere)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::Point;
    fn rect(x: f64, y: f64, width: f64, height: f64) -> Frame {
        Frame {
            x,
            y,
            width,
            height,
        }
    }
    #[test]
    fn anchor_is_clipped_to_its_bounds() {
        assert_eq!(
            clipped_anchor(rect(-10., 10., 50., 40.), rect(0., 0., 100., 100.)),
            Some(rect(0., 10., 40., 40.))
        );
    }

    #[test]
    fn only_part_inside_every_clipping_parent_counts() {
        let mut nodes = [HitNode::default(); 5];
        for (i, n) in nodes.iter_mut().enumerate() {
            n.parent = i.checked_sub(1).map(|p| p as u32);
        }
        nodes[0].escapes_frame = true;
        nodes[1].scroll_offset = Some(Point::default());
        nodes[2].transparent = true;
        let visible = rect(0., 0., 200., 200.);
        let mut frames = [
            rect(0., 0., 30., 30.),
            rect(20., 0., 90., 40.),
            Frame::default(),
            rect(0., 0., 50., 90.),
            rect(10., 10., 60., 60.),
        ];
        let anchor =
            |n: &[HitNode], v: Frame, f: &[Frame]| visible_anchor(n, 4, v, |i| f[i as usize]);
        assert_eq!(
            anchor(&nodes, visible, &frames),
            Some(rect(20., 10., 30., 30.))
        );
        assert_eq!(
            anchor(&nodes, rect(0., 0., 25., 15.), &frames),
            Some(rect(20., 10., 5., 5.))
        );
        frames[3].width = 20.;
        assert_eq!(anchor(&nodes, visible, &frames), None);
        frames[3].width = 50.;
        for i in [4, 1] {
            nodes[i].hidden = true;
            assert_eq!(anchor(&nodes, visible, &frames), None);
            nodes[i].hidden = false;
            assert!(anchor(&nodes, visible, &frames).is_some());
        }
    }

    const PAGE: Size = Size { width: 400., height: 300. };
    const ANCHOR: Frame = Frame { x: 100., y: 200., width: 40., height: 20. };

    fn request() -> PopoverRequest {
        PopoverRequest {
            size: Size { width: 120., height: 80. },
            page: PAGE,
            anchor: ANCHOR,
            from_top: true,
            corner: 18.,
            pointer: Point { x: 110., y: 210. },
            ..PopoverRequest::default()
        }
    }

    fn placed(request: PopoverRequest) -> Option<Frame> {
        Popover::default().place(&request).map(|(frame, _)| frame)
    }

    #[test]
    fn a_popover_stands_on_each_side_of_its_anchor() {
        let at = |x, y| Some(rect(x, y, 120., 80.));
        assert_eq!(placed(request()), at(107., 113.));
        assert_eq!(placed(PopoverRequest { hangs: true, ..request() }), at(107., 193.));
        assert_eq!(placed(PopoverRequest { ends_at_anchor: true, anchor: rect(200., 200., 40., 20.), ..request() }), at(87., 113.));
        assert_eq!(placed(PopoverRequest { inset: Point { x: -10., y: 6. }, ..request() }), at(97., 107.));
        assert_eq!(placed(PopoverRequest { from_top: false, ..request() }), at(107., 133.));
    }

    #[test]
    fn a_popover_stands_the_same_on_a_page_that_grows_up() {
        let up = Frame { y: 80., ..ANCHOR };
        for (from_top, hangs) in [(true, false), (true, true), (false, false), (false, true)] {
            let down = placed(PopoverRequest { from_top, hangs, ..request() }).unwrap();
            let grown = placed(PopoverRequest { from_top, hangs, grows_up: true, anchor: up, ..request() }).unwrap();
            assert_eq!(grown, Frame { y: PAGE.height - down.y - down.height, ..down }, "{from_top} {hangs}");
        }
    }

    #[test]
    fn a_popover_stays_inside_its_window() {
        let at = |x, y| placed(PopoverRequest { anchor: rect(x, y, 40., 20.), ..request() }).unwrap();
        let frame = at(-30., 290.);
        assert_eq!((frame.x, frame.y), (12., 203.));
        let frame = at(390., 10.);
        assert_eq!((frame.x, frame.y), (270., 10.));
        let narrow = placed(PopoverRequest { page: Size { width: 100., height: 300. }, ..request() }).unwrap();
        assert_eq!((narrow.x, narrow.width), (12., 78.));
    }

    #[test]
    fn a_tall_popover_fits_between_the_window_edges_in_both_directions() {
        for grows_up in [false, true] {
            for height in [None, Some(600.)] {
                let frame = placed(PopoverRequest {
                    size: Size { width: 350., height: 640. },
                    page: Size { width: 380., height: 550. },
                    anchor: rect(320., 490., 40., 40.),
                    ends_at_anchor: true,
                    grows_up,
                    height,
                    ..request()
                }).unwrap();
                assert_eq!((frame.y, frame.height), (if grows_up { 12. } else { 10. }, 528.));
            }
        }
    }

    #[test]
    fn a_popover_takes_its_height_from_its_page_up_to_the_first_one() {
        let mut popover = Popover::default();
        let mut height = |height, size: f64| {
            popover.place(&PopoverRequest { height: Some(height), size: Size { width: 120., height: size }, ..request() })
        };
        let (frame, corner) = height(50., 80.).unwrap();
        assert_eq!((frame.y + frame.height, frame.height, corner), (193., 50., 18.));
        let (frame, corner) = height(20., 50.).unwrap();
        assert_eq!((frame.y + frame.height, frame.height, corner), (193., 20., 10.));
        assert_eq!(height(500., 20.).unwrap().0.height, 80.);
        for wrong in [0., -1., f64::NAN, f64::INFINITY] {
            assert_eq!(height(wrong, 80.), None);
        }
    }

    #[test]
    fn a_popover_opens_by_hovering_only_while_the_pointer_is_at_its_anchor() {
        let away = Point { x: 10., y: 10. };
        for area in [None, Some(HoverArea::default())] {
            let asked = PopoverRequest { is_hovered: area.is_none(), area, ..request() };
            assert_eq!(placed(PopoverRequest { pointer: away, ..asked }), None);
            assert!(placed(PopoverRequest { pointer: away, is_static: true, ..asked }).is_some());
            let mut popover = Popover::default();
            assert!(popover.place(&asked).is_some());
            assert!(popover.place(&PopoverRequest { pointer: away, ..asked }).is_some());
        }
        assert!(placed(PopoverRequest { pointer: away, ..request() }).is_some());
    }

    fn open(area: Option<HoverArea>) -> Popover {
        let mut popover = Popover::default();
        popover.place(&PopoverRequest { area, ..request() }).unwrap();
        popover
    }

    #[test]
    fn a_popover_closes_a_moment_after_the_pointer_leaves() {
        let mut popover = open(None);
        let (near, away) = (Point { x: 81., y: 87. }, Point { x: 79., y: 87. });
        assert_eq!(popover.pointer(near, false, false, 1.), Leaving::Stays);
        assert_eq!(popover.pointer(away, false, false, 2.), Leaving::AsksAfter(0.2));
        assert_eq!(popover.pointer(away, false, false, 2.1), Leaving::Stays);
        assert_eq!(popover.pointer(near, false, false, 2.15), Leaving::Stays);
        assert_eq!(popover.pointer(away, false, false, 2.3), Leaving::AsksAfter(0.2));
        assert_eq!(popover.pointer(away, false, false, 2.35), Leaving::Stays);
        assert_eq!(popover.pointer(away, false, false, 2.6), Leaving::Closes);
    }

    #[test]
    fn a_popover_waits_for_a_held_button_an_open_menu_and_a_question() {
        let mut popover = open(None);
        let away = Point { x: 300., y: 20. };
        assert_eq!(popover.pointer(away, false, true, 1.), Leaving::AsksAfter(0.2));
        assert_eq!(popover.pointer(away, false, true, 1.3), Leaving::AsksAfter(0.2));
        assert_eq!(popover.pointer(away, false, true, 1.6), Leaving::AsksAfter(0.2));
        assert_eq!(popover.pointer(away, true, false, 1.9), Leaving::Stays);
        assert_eq!(popover.pointer(away, false, false, 2.), Leaving::AsksAfter(0.2));
        assert_eq!(popover.pointer(away, false, false, 2.3), Leaving::Closes);
    }

    #[test]
    fn a_popover_with_its_own_area_leaves_at_once_from_its_button() {
        let mut popover = open(Some(HoverArea { margin: Some(4.), top: Some(99.), bottom: None, delay: Some(0.5) }));
        let at = |x, y| Point { x, y };
        assert_eq!(popover.pointer(at(10., 10.), false, false, 0.), Leaving::AsksAfter(0.));
        assert_eq!(popover.pointer(at(110., 210.), false, false, 1.), Leaving::Stays);
        assert_eq!(popover.pointer(at(104., 87.), false, false, 2.), Leaving::Stays);
        assert_eq!(popover.pointer(at(104., 85.), true, false, 3.), Leaving::AsksAfter(0.5));
        assert!(popover.holds(at(110., 196.), false));
        assert!(!popover.holds(at(110., 198.), false));
        let mut up = Popover::default();
        up.place(&PopoverRequest { area: Some(HoverArea { top: Some(20.), ..HoverArea::default() }), grows_up: true, anchor: rect(100., 80., 40., 20.), pointer: at(110., 90.), ..request() }).unwrap();
        assert!(up.holds(at(110., 206.), false) && !up.holds(at(110., 208.), false) && !up.holds(at(110., 106.), false));
    }

    #[test]
    fn the_focus_goes_back_unless_someone_else_has_it() {
        let back = Popover::gives_focus_back;
        assert!(back(true, true, true) && back(true, false, false));
        assert!(!back(true, false, true) && !back(false, true, true));
    }
}
