use super::{
    Affine, Loop, LoopPart, Rgba, Shell,
    row_settle::{Settle, Shape},
};
use crate::{
    controls::{
        reveal::{Choice, Gesture, Item, Paint, Row, RowIcon, RowState, Snapshot, Update},
        swipe::{Motion, Resume, drawing_order},
        wheel::Phase,
    },
    identity::InstanceId,
    layout::page::{PageLayout, TextHost, TextItem},
    model::Frame,
    session::Session,
    values::Result,
};
use loom_motion::{
    ButtonFrame, ButtonLabel, Size, SwipeIcon, SwipeLayout, SwipeMetrics, SwipeMotion, SwipeState,
};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub struct RowLabel {
    pub text: Arc<str>,
    pub size: Option<f32>,
    pub color: Rgba,
    pub opacity: f64,
    pub flipped: bool,
}

/// The row that a swipe holds open, or the last one that still closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenRow {
    element: u32,
    pub is_active: bool,
    pub is_open: bool,
    pub is_tracked: bool,
    /// Whether the drag has crossed the point from which a lift runs the first action, since it was asked last.
    pub clicks: bool,
    /// Whether the row starts a swipe only near its sides, so that a pager around it stays where it is.
    pub has_edge: bool,
}

impl OpenRow {
    pub(crate) fn element(self) -> u32 {
        self.element
    }
}

pub(super) struct Settling {
    pub slide: Option<Loop>,
    pub surface: Option<(Shell, Rgba, f64, Option<Loop>)>,
}

pub(super) struct MovingButton<'a> {
    pub index: usize,
    pub clip: Frame,
    pub cut: Option<Loop>,
    pub opacity: f64,
    pub fade: Option<Loop>,
    pub slide: Option<Loop>,
    pub pivot: [f64; 2],
    pub scale: Option<Loop>,
    pub shell: Shell,
    pub color: Rgba,
    pub fill: Option<Loop>,
    pub turn: Affine,
    pub title_opacity: f64,
    pub title_fade: Option<Loop>,
    pub labels: [Option<(&'a RowLabel, Frame)>; 2],
    pub label_slides: [Option<Loop>; 2],
}

fn press_fade(on: bool) -> f64 {
    if on { 0.08 } else { 0.18 }
}

fn pressed([red, green, blue, alpha]: Rgba) -> Rgba {
    [red * 0.9, green * 0.9, blue * 0.9, alpha]
}

/// A row on its way to rest: how far it still is from there, frame by frame.
pub struct RowSettling {
    pub element: u32,
    pub start: f64,
    pub duration: f64,
    pub offsets: Vec<f64>,
}

/// A button that the host may give an icon of its own.
#[derive(PartialEq)]
pub struct RowButton {
    pub id: String,
    pub color: Rgba,
    pub icon_side: f64,
}

#[derive(PartialEq)]
pub struct RowHostState {
    pub identity: InstanceId,
    pub name: String,
    pub active: bool,
    pub open: bool,
    pub asks: Vec<RowButton>,
    pub plays: Vec<usize>,
}

struct Look {
    color: Rgba,
    title: RowLabel,
    icon: Option<RowLabel>,
}

pub(super) struct ShownButton<'a> {
    pub index: usize,
    pub clip: Frame,
    pub shell: Shell,
    pub color: Rgba,
    pub turn: Affine,
    pub labels: [Option<(&'a RowLabel, Frame, f64)>; 2],
}

fn framed(r: loom_motion::Rect) -> Frame {
    Frame { x: r.min_x(), y: r.min_y(), width: r.width(), height: r.height() }
}

pub(crate) struct RowFlight {
    element: u32,
    size: Size,
    row: Row<SwipeMotion>,
    layout: SwipeLayout,
    icons: Vec<Option<RowIcon>>,
    plays: Vec<usize>,
    looks: Vec<Look>,
    surface: Option<(Rgba, f64, f64)>,
    sides: Arc<[Vec<Item>; 2]>,
    rtl: bool,
    revision: u64,
    theme: u64,
    active: bool,
    hosted: bool,
    settle: Option<Settle>,
    drag_idle: Option<(u64, f64)>,
    /// Whether the host has been asked for icons of its own, so it is asked once per set of buttons.
    icons_given: bool,
    has_edge: bool,
    lit_button: Option<usize>,
    /// The button whose press shade fades in or out, the way it goes, and since when.
    fade: Option<(usize, bool, f64)>,
}

impl RowFlight {
    pub fn element(&self) -> u32 {
        self.element
    }
    pub(crate) fn controls(&mut self) -> (&mut Row<SwipeMotion>, &SwipeLayout) {
        (&mut self.row, &self.layout)
    }
    pub(crate) fn size(&self) -> Size {
        self.size
    }
    pub fn moving(&self) -> bool {
        self.row.moving()
    }
    pub fn offset(&self) -> f64 {
        match &self.settle {
            Some(settle) => settle.rest().offset,
            None => self.layout.header(&self.row.run.motion).offset,
        }
    }

    fn plan(&mut self, now: f64, hosted: bool, reduces: bool) {
        self.hosted = hosted;
        if hosted && self.row.highlighted != self.lit_button {
            let on = self.row.highlighted.is_some();
            self.fade = self.row.highlighted.or(self.lit_button).filter(|_| !reduces).map(|i| (i, on, now));
            self.lit_button = self.row.highlighted;
        }
        self.fade = self.fade.filter(|&(_, on, since)| now < since + press_fade(on));
        let run = &mut self.row.run;
        let dragging = hosted && run.motion.state() == SwipeState::Dragging && !run.motion.is_at_rest();
        if dragging {
            if self.drag_idle.is_none_or(|(changes, _)| changes != run.changes) {
                self.drag_idle = Some((run.changes, now + run.idle_delay()));
            }
        } else {
            self.drag_idle = None;
        }
        if hosted && self.settle.as_ref().is_some_and(|settle| settle.is_current(run.changes, now)) {
            return;
        }
        let settles = hosted && !run.motion.is_at_rest() && self.drag_idle.is_none_or(|(_, due)| now >= due);
        self.settle = settles.then(|| {
            let start = if dragging { run.time } else { now };
            let (settle, rest) = Settle::plan(&self.layout, &run.motion, run.changes, start);
            run.rest = Some((rest, settle.end()));
            settle
        });
    }

    pub(super) fn needs_frames(&self) -> bool {
        self.row.moving() && !self.hosted
    }

    fn deadline(&self) -> Option<f64> {
        let motion = self.settle.as_ref().map(Settle::end).or_else(|| self.drag_idle.map(|(_, due)| due));
        self.row.deadline().into_iter().chain(motion).reduce(f64::min)
    }

    /// The row's content and surface while the host plays their way to rest.
    pub(super) fn settling(&self, frame: Frame, opacity: f64) -> Option<Settling> {
        let settle = self.settle.as_ref()?;
        let end = settle.rest().offset;
        let surface = self.surface.filter(|_| settle.ever(|shape| shape.surface > 0.)).and_then(|(color, inset, radius)| {
            let (shell, color) = self.surface_shell(frame, end, color, inset, radius)?;
            let fade = settle.play(LoopPart::Fade, |t| t.add(0, 255., |shape| [shape.surface * opacity]));
            Some((shell, color, settle.rest().surface * opacity, fade))
        });
        let slide = settle.play(LoopPart::Turn, |t| t.add(5, 1., |shape| [shape.offset - end]));
        Some(Settling { slide, surface })
    }

    fn surface_shell(&self, frame: Frame, offset: f64, color: Rgba, inset: f64, radius: f64) -> Option<(Shell, Rgba)> {
        let (width, height) = (self.layout.size.width - 2. * inset, self.layout.size.height - 2. * inset);
        if width <= 0. || height <= 0. {
            return None;
        }
        let radius = radius.min(width * 0.5).min(height * 0.5).max(0.);
        let frame = Frame { x: frame.x + offset + inset, y: frame.y + inset, width, height };
        Some((Shell { frame, radii: [radius; 4], smooth: false }, color))
    }

    fn label_frames(&self, b: &ButtonFrame) -> [Frame; 2] {
        let icon = Frame { x: b.icon.min_x() + b.background.min_x(), y: b.icon.min_y() + b.background.min_y(), ..framed(b.icon) };
        [icon, framed(b.title)]
    }

    fn lit(&self, i: usize) -> Rgba {
        let color = self.looks[i].color;
        if self.row.highlighted == Some(i) && self.fade.is_none_or(|(at, ..)| at != i) { pressed(color) } else { color }
    }

    /// The press shade of a button while it fades: its color, where it ends and the way there.
    pub(super) fn shade(&self, i: usize) -> Option<(Rgba, f64, Loop)> {
        let (_, on, since) = self.fade.filter(|&(at, ..)| at == i)?;
        let (from, to) = if on { (0., 1.) } else { (1., 0.) };
        let mut tracks = super::finite::Tracks::default();
        let curve = loom_motion::Curve::named("easeOut", press_fade(on), 0.);
        tracks.scalar(0, since, press_fade(on), 255., |time| from + (to - from) * curve.progress(time));
        Some((pressed(self.looks[i].color), to, tracks.play(LoopPart::Fade)))
    }

    /// The buttons as they rest, each with the tracks that take it there.
    pub(super) fn moving_buttons(&self, frame: Frame, opacity: f64, mut put: impl FnMut(MovingButton<'_>)) {
        let Some(settle) = &self.settle else { return };
        let (leading, width) = (self.layout.direction > 0., self.layout.size.width);
        let height = self.layout.size.height;
        let strip = move |shape: &Shape| {
            let distance = shape.distance.max(0.);
            [frame.x + if leading { 0. } else { width - distance }, frame.y, distance, height]
        };
        let [x, y, w, h] = strip(settle.rest());
        let clip = Frame { x, y, width: w, height: h };
        let cut = settle.cut(strip);
        for i in drawing_order(self.layout.direction, self.layout.buttons.len()) {
            if !settle.ever(|shape| shape.distance > 0. && shape.buttons[i].opacity > 0.) {
                continue;
            }
            let b = settle.rest().buttons[i];
            let left = |shape: &Shape| strip(shape)[0] + shape.buttons[i].slot.min_x();
            let start = left(settle.rest());
            let turn = Affine::moved(start, frame.y);
            let background = turn.bounds(framed(b.background));
            let radius = |shape: &Shape| {
                let b = &shape.buttons[i];
                b.radius.min(b.background.width() * 0.5).min(b.background.height() * 0.5)
            };
            let fill = settle.play(LoopPart::Fill, |t| {
                t.add(19, 1., |shape| [shape.buttons[i].background.width(), shape.buttons[i].background.height()]);
                t.add(18, 1., |shape| [radius(shape)]);
                t.add(5, 1., |shape| [shape.buttons[i].background.min_x() - b.background.min_x()]);
                t.add(6, 1., |shape| [shape.buttons[i].background.min_y() - b.background.min_y()]);
            });
            let ends = self.label_frames(&b);
            let placed = [0, 1].map(|at| {
                settle.play(LoopPart::Turn, |t| {
                    t.add(5, 1., |shape| [self.label_frames(&shape.buttons[i])[at].x - ends[at].x]);
                    t.add(6, 1., |shape| [self.label_frames(&shape.buttons[i])[at].y - ends[at].y]);
                })
            });
            let look = &self.looks[i];
            put(MovingButton {
                index: i,
                clip,
                cut: cut.clone(),
                opacity: b.opacity * opacity,
                fade: settle.play(LoopPart::Fade, |t| t.add(0, 255., |shape| [shape.buttons[i].opacity * opacity])),
                slide: settle.play(LoopPart::Turn, |t| t.add(5, 1., |shape| [left(shape) - start])),
                pivot: [start + b.slot.width() * 0.5, frame.y + b.slot.height() * 0.5],
                scale: settle.play(LoopPart::Turn, |t| t.add(1, 100., |shape| [shape.buttons[i].scale])),
                shell: Shell { frame: background, radii: [radius(settle.rest()); 4], smooth: false },
                color: self.lit(i),
                fill,
                turn,
                title_opacity: b.title_opacity,
                title_fade: settle.play(LoopPart::Fade, |t| t.add(0, 255., |shape| [shape.buttons[i].title_opacity])),
                labels: [look.icon.as_ref().map(|label| (label, ends[0])), Some((&look.title, ends[1]))],
                label_slides: placed,
            });
        }
    }

    fn configure(&mut self, reduces: bool) {
        self.row.configure(|destructive| self.layout.parameters(destructive), !reduces);
        self.follow_drag(reduces);
    }

    fn follow_drag(&mut self, reduces: bool) {
        let run = &mut self.row.run;
        if self.row.buttons.tracking && let Some(&(_, moved)) = run.samples.all().last() {
            run.motion.change(moved * run.direction, 0., f64::MAX, reduces);
        }
    }

    pub(super) fn surface(&self, frame: Frame) -> Option<(Shell, Rgba)> {
        let header = self.layout.header(&self.row.run.motion);
        let (mut color, inset, radius) = self.surface.filter(|_| header.surface_opacity > 0.)?;
        color[3] *= header.surface_opacity;
        self.surface_shell(frame, header.offset, color, inset, radius)
    }

    pub(super) fn buttons(&self, frame: Frame, mut put: impl FnMut(ShownButton<'_>)) {
        let motion = &self.row.run.motion;
        let header = self.layout.header(motion);
        if header.distance <= 0. {
            return;
        }
        let clip = Frame {
            x: frame.x + header.strip.min_x(),
            y: frame.y + header.strip.min_y(),
            width: header.strip.width(),
            height: header.strip.height(),
        };
        for i in drawing_order(self.layout.direction, self.layout.buttons.len()) {
            let b = self.layout.button_frame(motion, i, header.distance);
            if b.opacity <= 0. {
                continue;
            }
            let x = b.slot.width() * 0.5;
            let y = b.slot.height() * 0.5;
            let transform = Affine::moved(-x, -y)
                .then(Affine::scaled(b.scale, b.scale))
                .then(Affine::moved(x + clip.x + b.slot.min_x(), y + frame.y));
            let shape = transform.bounds(framed(b.background));
            let look = &self.looks[i];
            let mut color = self.lit(i);
            color[3] *= b.opacity;
            let radius = (b.radius * b.scale)
                .min(shape.width * 0.5)
                .min(shape.height * 0.5);
            let [icon, title] = self.label_frames(&b);
            put(ShownButton {
                index: i,
                clip,
                shell: Shell {
                    frame: shape,
                    radii: [radius; 4],
                    smooth: false,
                },
                color,
                turn: transform,
                labels: [
                    look.icon.as_ref().map(|label| (label, icon, b.opacity)),
                    Some((&look.title, title, b.opacity * b.title_opacity)),
                ],
            });
        }
    }
}

impl RowFlight {
    pub(crate) fn is_active(&self) -> bool {
        self.active
    }

    pub(crate) fn can_close(&self) -> bool {
        self.active && !self.row.run.motion.filling() && self.row.run.motion.wants_open()
    }

    pub(crate) fn close(&mut self, now: f64, reduces: bool) -> bool {
        let closes = self.can_close();
        if closes {
            self.row.close(now, !reduces);
        }
        closes
    }

    pub(crate) fn deliver(
        &mut self,
        options: &Snapshot<'_>,
        session: &Session<'_>,
        index: usize,
        busy: bool,
        now: f64,
        reduces: bool,
    ) -> Result<Option<Choice>> {
        let Some(choice) = options.choose(self.layout.direction, index)? else {
            return Ok(None);
        };
        if self.row.options.get(index).map(|item| &item.id) != choice.action_id(session)?.as_ref() {
            return Ok(None);
        }
        let Some(delivery) = self.row.deliver(index, busy, true) else {
            return Ok(None);
        };
        self.row.activate(delivery, self.layout.size.width, now, !reduces);
        self.row.finish_delivery();
        Ok(Some(choice))
    }
}

const INSIDE: f32 = 13.;
const OUTSIDE: f32 = 11.;

fn row_layout(
    host: &mut impl TextHost,
    items: &[Item],
    icons: &[Option<RowIcon>],
    snapshot: &Snapshot<'_>,
    instance: u32,
    size: Size,
    direction: f64,
) -> SwipeLayout {
    let measure = |host: &mut _, text: &str, points| {
        TextHost::line_size(host, text, points, 500., None).unwrap_or_else(|| {
            let item = TextItem { text, line_limit: 1, instance };
            TextHost::text(host, item, size.width).size
        })
    };
    let line = measure(host, " ", OUTSIDE).height.ceil();
    let buttons: Vec<_> = items
        .iter()
        .enumerate()
        .map(|(at, item)| {
            let own = icons.get(at).and_then(Option::as_ref).map(|icon| SwipeIcon {
                size: icon.size,
                offset: icon.offset,
                fits: false,
            });
            let icon = own.or_else(|| Some(&item.icon)
                .filter(|name| !name.is_empty())
                .and_then(|name| host.icon_size(name))
                .map(|s| SwipeIcon {
                    size: Size { width: s.width, height: s.height },
                    offset: 0.,
                    fits: true,
                }));
            let title = measure(host, &item.title, if icon.is_some() { OUTSIDE } else { INSIDE });
            ButtonLabel {
                title: Size { width: title.width.ceil(), height: title.height.ceil() },
                icon,
            }
        })
        .collect();
    SwipeLayout {
        metrics: SwipeMetrics::fitting(size.height, &buttons, snapshot.pills(), line),
        buttons,
        size,
        direction,
        scale: 2.,
    }
}

impl PageLayout {
    fn row_size(&self, element: u32) -> Size {
        let f = self.layout.tree.n(element).frame;
        Size { width: f.width, height: f.height }
    }

    fn row_color(&mut self, paint: Option<&Paint>, or: &str) -> Rgba {
        match paint {
            Some(Paint::Token(s)) => self.theme.token(s),
            Some(Paint::Expression(s)) => {
                let ink = self.theme.ink(s, false);
                self.theme.rgba(ink)
            }
            Some(Paint::Rgba(p)) => p.to_be_bytes().map(|v| f64::from(v) / 255.),
            None => self.theme.token(or),
        }
    }

    fn row_looks(&mut self, items: &[Item], icons: &[Option<RowIcon>], layout: &SwipeLayout) -> Vec<Look> {
        items
            .iter()
            .zip(&layout.buttons)
            .enumerate()
            .map(|(at, (item, button))| {
                let given = icons.get(at).and_then(Option::as_ref);
                let own = self.row_color(item.icon_color.as_ref(), "white");
                let (size, color) = match button.icon {
                    Some(_) => (OUTSIDE, self.row_color(item.text_color.as_ref(), "secondary")),
                    None => (INSIDE, own),
                };
                Look {
                    color: self.row_color(item.color.as_ref(), "accent"),
                    title: RowLabel { text: item.title.as_str().into(), size: Some(size), color, opacity: 1., flipped: false },
                    icon: button.icon.map(|_| RowLabel {
                        text: given.map_or_else(|| item.icon.as_str().into(), |icon| icon.name.clone()),
                        size: None,
                        color: own,
                        opacity: 1.,
                        flipped: given.is_some_and(|icon| icon.flipped),
                    }),
                }
            })
            .collect()
    }

    fn row_surface(&mut self, snapshot: &Snapshot<'_>) -> Result<Option<(Rgba, f64, f64)>> {
        Ok(snapshot.surface()?.map(|(paint, inset, radius)| (self.row_color(Some(&paint), "surface"), inset, radius)))
    }

    fn begin_row(
        &mut self,
        element: u32,
        gesture: Gesture,
        session: &Session<'_>,
        host: &mut impl TextHost,
        reduces: bool,
    ) -> Result<bool> {
        let Some(snapshot) = gesture.options(session)? else {
            return Ok(false);
        };
        self.close_other_rows(element, gesture.time, reduces);
        if let Some(i) = self.row_flights.iter().position(|r| r.element == element) {
            match self.row_flights[i].row.resume(gesture.direction, gesture.time) {
                Resume::Refused => return Ok(false),
                Resume::Continues => return Ok(true),
                Resume::Ended => drop(self.row_flights.remove(i)),
            }
        }
        let Some(flight) = self.new_row(element, gesture, Vec::new(), &snapshot, session, host)? else {
            return Ok(false);
        };
        self.row_flights.push(flight);
        Ok(true)
    }

    fn new_row(
        &mut self,
        element: u32,
        gesture: Gesture,
        icons: Vec<Option<RowIcon>>,
        snapshot: &Snapshot<'_>,
        session: &Session<'_>,
        host: &mut impl TextHost,
    ) -> Result<Option<RowFlight>> {
        let size = self.row_size(element);
        let room = Size { width: (size.width - snapshot.trailing_inset()).max(0.), ..size };
        let mut layout = None;
        let row = snapshot.row(gesture, |items, destructive| {
            layout
                .insert(row_layout(host, items, &icons, snapshot, gesture.instance, room, gesture.direction))
                .parameters(destructive)
        })?;
        let Some((row, layout)) = row.zip(layout) else {
            return Ok(None);
        };
        let looks = self.row_looks(&row.options, &icons, &layout);
        let surface = self.row_surface(snapshot)?;
        let sides = snapshot.sides()?;
        Ok(Some(RowFlight {
            element,
            size,
            row,
            layout,
            icons,
            plays: Vec::new(),
            looks,
            surface,
            sides: Arc::new(sides),
            rtl: gesture.rtl,
            revision: session.revision(),
            theme: self.theme.generation(),
            active: true,
            hosted: false,
            settle: None,
            drag_idle: None,
            icons_given: false,
            has_edge: snapshot.has_edge(),
            lit_button: None,
            fade: None,
        }))
    }

    pub fn has_swiped_rows(&self) -> bool {
        !self.row_flights.is_empty()
    }

    pub(crate) fn row_states(&self) -> Vec<RowState> {
        self.row_flights
            .iter()
            .map(|flight| {
                let mut state = flight.row.state(self.identity(flight.element), flight.active, flight.rtl, flight.sides.clone());
                state.icons = flight.icons.clone();
                state
            })
            .collect()
    }

    pub(crate) fn restore_rows(&mut self, states: Vec<RowState>) {
        self.given_rows = Some(states);
        self.redraw();
    }

    fn take_given_rows(&mut self, session: &Session<'_>, host: &mut impl TextHost, reduces: bool) -> Result<()> {
        let Some(states) = self.given_rows.take() else {
            return Ok(());
        };
        let mut shown = std::mem::take(&mut self.row_flights);
        for mut state in states {
            let icons = std::mem::take(&mut state.icons);
            let Some(instance) = session.instances().iter().position(|i| i.identity == state.identity) else {
                continue;
            };
            let Some(element) = self.element(instance) else {
                continue;
            };
            let kept = shown.iter().position(|r| r.element == element && r.row.run.direction == state.direction);
            let mut resized = false;
            let flight = match kept {
                Some(at) => {
                    let mut flight = shown.swap_remove(at);
                    flight.settle = None;
                    if flight.icons != icons
                        && let Some(snapshot) = Snapshot::at(session, instance as u32, state.rtl)?
                    {
                        let (room, items) = (flight.layout.size, &flight.row.options);
                        flight.layout = row_layout(host, items, &icons, &snapshot, instance as u32, room, state.direction);
                        resized = true;
                        flight.looks = self.row_looks(items, &icons, &flight.layout);
                        flight.icons = icons;
                    }
                    Some(flight)
                }
                None => {
                    let gesture = Gesture {
                        instance: instance as u32,
                        identity: state.identity,
                        rtl: state.rtl,
                        phase: Phase::Began,
                        direction: state.direction,
                        translation: 0.,
                        time: state.time,
                        sampled: state.time,
                    };
                    match gesture.options(session)? {
                        Some(snapshot) => self.new_row(element, gesture, icons, &snapshot, session, host)?
                            .filter(|flight| flight.sides.iter().zip(state.sides.iter()).all(|(side, previous)| {
                                side.iter().map(|item| &item.id).eq(previous.iter().map(|item| &item.id))
                            })),
                        None => None,
                    }
                }
            };
            if let Some(mut flight) = flight {
                flight.active = state.active;
                flight.row.restore(state, !reduces);
                if resized {
                    flight.configure(reduces);
                }
                self.row_flights.push(flight);
            }
        }
        Ok(())
    }

    pub(crate) fn track_row(
        &mut self,
        gesture: Gesture,
        session: &Session<'_>,
        host: &mut impl TextHost,
        busy: bool,
        reduces: bool,
    ) -> Result<(bool, Option<Choice>)> {
        let Some(element) = self.element(gesture.instance as usize) else {
            return Ok((false, None));
        };
        if self.identity(element) != gesture.identity
            || gesture.phase == Phase::Began
                && !self.begin_row(element, gesture, session, host, reduces)?
        {
            return Ok((false, None));
        }
        let Some(flight) = self.row_flights.iter_mut().find(|r| r.element == element) else {
            return Ok((false, None));
        };
        let mut choice = None;
        if flight.row.track(gesture, reduces)
            && let Some(options) = gesture.options(session)?
        {
            let index = if flight.layout.direction > 0. { 0 } else { flight.row.options.len() - 1 };
            choice = flight.deliver(&options, session, index, busy, gesture.time, reduces)?;
        }
        Ok((true, choice))
    }

    pub(crate) fn swiped_rows(&self) -> impl Iterator<Item = (InstanceId, bool, [Resume; 2])> {
        self.row_flights.iter().map(|flight| {
            let resumes = [-1., 1.].map(|direction| flight.row.run.resumes(direction));
            (self.identity(flight.element), flight.active, resumes)
        })
    }

    pub(crate) fn close_other_rows(&mut self, element: u32, now: f64, reduces: bool) -> bool {
        let mut closed = false;
        for flight in &mut self.row_flights {
            if std::mem::replace(&mut flight.active, flight.element == element)
                && !flight.active
            {
                if !flight.row.run.motion.filling() {
                    flight.row.close(now, !reduces);
                }
                closed = true;
            }
        }
        closed
    }

    pub(crate) fn can_close_rows(&self) -> bool {
        !self.row_flights.iter().any(|r| r.row.buttons.tracking) && self.row_flights.iter().any(RowFlight::can_close)
    }

    pub(crate) fn close_rows(&mut self, now: f64, reduces: bool) -> bool {
        if self.row_flights.iter().any(|r| r.row.buttons.tracking) {
            return false;
        }
        let mut closed = false;
        for flight in &mut self.row_flights {
            closed |= flight.active && flight.close(now, reduces);
        }
        closed
    }

    pub(crate) fn cancel_row_swipe(&mut self, gesture: Gesture, reduces: bool) -> bool {
        let Some(element) = self.element(gesture.instance as usize) else {
            return false;
        };
        if self.identity(element) != gesture.identity {
            return false;
        }
        let Some(flight) = self.row_flights.iter_mut().find(|r| r.element == element) else {
            return false;
        };
        flight.row.track(gesture, reduces);
        true
    }

    pub(crate) fn close_open_row(&mut self, now: f64, animated: bool) -> bool {
        let Some(flight) = self.row_flights.iter_mut().find(|r| r.active && !r.row.run.motion.filling()) else {
            return false;
        };
        flight.row.close(now, animated);
        true
    }

    pub(crate) fn drop_rows(&mut self) -> bool {
        let shows = !self.row_flights.is_empty();
        self.row_flights.clear();
        shows
    }

    pub(crate) fn wants_open_row(&self) -> bool {
        self.row_flights.iter().any(|r| r.active && r.row.run.motion.wants_open())
    }

    pub(crate) fn active_row(&self) -> Option<(u32, Size, f64)> {
        self.row_flights.iter().find(|r| r.active).map(|r| (r.element, r.size, r.offset()))
    }

    pub(crate) fn open_row(&mut self) -> Option<OpenRow> {
        let is_active = self.row_flights.iter().any(|r| r.active);
        let at = self.row_flights.iter().rposition(|r| r.active || !is_active)?;
        let flight = &mut self.row_flights[at];
        let clicks = std::mem::take(&mut flight.row.clicked);
        let is_tracked = is_active && flight.row.buttons.tracking;
        let (element, has_edge) = (flight.element, flight.has_edge);
        Some(OpenRow { element, is_active, is_open: self.wants_open_row(), is_tracked, clicks, has_edge })
    }

    pub(crate) fn follow_rows(
        &mut self,
        session: &Session<'_>,
        host: &mut impl TextHost,
        now: f64,
        reduces: bool,
    ) -> Result<()> {
        self.take_given_rows(session, host, reduces)?;
        if self.row_flights.is_empty() {
            return Ok(());
        }
        for mut flight in std::mem::take(&mut self.row_flights) {
            if self.follow_row(&mut flight, session, host, now, reduces)? {
                self.row_flights.push(flight);
            }
        }
        Ok(())
    }

    fn follow_row(
        &mut self,
        flight: &mut RowFlight,
        session: &Session<'_>,
        host: &mut impl TextHost,
        now: f64,
        reduces: bool,
    ) -> Result<bool> {
        let size = self.row_size(flight.element);
        if size != flight.size || self.is_hidden(flight.element) {
            return Ok(false);
        }
        let theme = self.theme.generation();
        if flight.revision == session.revision() && flight.theme == theme {
            return Ok(true);
        }
        flight.revision = session.revision();
        let Some(instance) = self.instance(flight.element) else {
            return Ok(false);
        };
        let Some(snapshot) = Snapshot::at(session, instance, flight.rtl)? else {
            return Ok(false);
        };
        flight.surface = self.row_surface(&snapshot)?;
        if flight.theme != theme {
            flight.theme = theme;
            flight.looks = self.row_looks(&flight.row.options, &flight.icons, &flight.layout);
        }
        let sides = snapshot.sides()?;
        if sides == *flight.sides {
            return Ok(true);
        }
        let direction = flight.layout.direction;
        let mut items = Vec::new();
        snapshot.options(direction, &mut items)?;
        let close = match flight.row.update(true, &mut items, flight.active, || now) {
            Update::Ended => return Ok(false),
            Update::Keep => false,
            Update::Close => true,
            Update::Replace { close } => {
                let room = flight.layout.size;
                flight.icons.clear();
                flight.plays.clear();
                flight.icons_given = false;
                flight.has_edge = snapshot.has_edge();
                flight.layout =
                    row_layout(host, &flight.row.options, &[], &snapshot, instance, room, direction);
                flight.looks = self.row_looks(&flight.row.options, &[], &flight.layout);
                flight.configure(reduces);
                close
            }
        };
        flight.sides = Arc::new(sides);
        if close {
            flight.row.close(now, !reduces);
        }
        Ok(true)
    }

    pub(super) fn plan_rows(&mut self, now: f64, hosted: bool, reduces: bool) {
        for row in &mut self.row_flights {
            row.plan(now, hosted, reduces);
        }
    }

    /// How far a swiped row stands from its place, for what the host draws inside it.
    pub fn row_offset(&self, element: u32) -> f64 {
        self.row_flight(element).map_or(0., RowFlight::offset)
    }

    pub fn settling_rows(&self) -> Vec<RowSettling> {
        self.row_flights.iter().filter_map(|row| {
            let (start, duration, offsets) = row.settle.as_ref()?.offsets();
            Some(RowSettling { element: row.element, start, duration, offsets })
        }).collect()
    }

    fn row_buttons(row: &RowFlight) -> Vec<RowButton> {
        let icon_side = SwipeMetrics::new(row.layout.size.height, true, 0.8, 14.).icon_side;
        row.row.options.iter().zip(&row.looks).map(|(item, look)| RowButton { id: item.id.clone(), color: look.color, icon_side }).collect()
    }

    /// The buttons of the open row, the first time they are shown.
    pub fn buttons_without_icons(&self) -> Vec<RowButton> {
        let Some(row) = self.row_flights.iter().find(|r| r.active && !r.icons_given) else {
            return Vec::new();
        };
        Self::row_buttons(row)
    }

    pub(crate) fn play_row_icons(&mut self) {
        for RowFlight { icons, plays, row, layout, .. } in &mut self.row_flights {
            *plays = (0..icons.len())
                .filter(|&i| icons[i].is_some() && loom_motion::icon_plays_in(&row.run.motion, i, layout, plays.contains(&i)))
                .collect();
        }
    }

    pub(crate) fn host_swipe_rows(&self, session: &Session<'_>) -> Vec<RowHostState> {
        self.row_flights.iter().map(|row| RowHostState {
            identity: self.identity(row.element),
            name: self.id(session, row.element),
            active: row.active,
            open: row.row.run.motion.wants_open(),
            asks: if row.active && !row.icons_given { Self::row_buttons(row) } else { Vec::new() },
            plays: row.plays.clone(),
        }).collect()
    }

    pub(crate) fn swiped_place(&self, identity: InstanceId) -> Option<(f64, bool)> {
        let row = self.row_flights.iter().find(|r| self.identity(r.element) == identity)?;
        Some((row.offset(), row.row.buttons.tracking || row.row.buttons.pressed.is_some()))
    }

    /// Lays the open row out again around the host's icons, `None` for a button that keeps its own.
    pub(crate) fn give_row_icons(&mut self, icons: Vec<Option<RowIcon>>, session: &Session<'_>, host: &mut impl TextHost, reduces: bool) -> Result<bool> {
        let Some(at) = self.row_flights.iter().position(|r| r.active) else {
            return Ok(false);
        };
        let mut flight = self.row_flights.swap_remove(at);
        flight.icons_given = true;
        flight.plays.clear();
        let fits = icons.iter().any(Option::is_some) && icons.len() == flight.row.options.len();
        let instance = self.instance(flight.element);
        let snapshot = match instance {
            Some(instance) if fits => Snapshot::at(session, instance, flight.rtl)?.map(|snapshot| (instance, snapshot)),
            _ => None,
        };
        let relaid = snapshot.is_some();
        if let Some((instance, snapshot)) = snapshot {
            let (room, direction) = (flight.layout.size, flight.layout.direction);
            flight.layout = row_layout(host, &flight.row.options, &icons, &snapshot, instance, room, direction);
            flight.looks = self.row_looks(&flight.row.options, &icons, &flight.layout);
            flight.icons = icons;
            flight.settle = None;
            let layout = &flight.layout;
            flight.row.configure(|destructive| layout.parameters(destructive), false);
            flight.follow_drag(reduces);
            let element = flight.element;
            self.row_flights.insert(at, flight);
            self.repaint(element);
        } else {
            self.row_flights.insert(at, flight);
        }
        Ok(relaid)
    }

    pub(super) fn row_timing(&self, now: f64) -> (Option<f64>, Option<f64>) {
        let (mut frames, mut cleanup) = (None, None);
        for row in &self.row_flights {
            if row.hosted {
                cleanup = cleanup.into_iter().chain(row.deadline()).reduce(f64::min);
            } else {
                let wait = if row.needs_frames() { Some(super::FRAME) } else { row.deadline().map(|due| (due - now).max(0.)) };
                frames = frames.into_iter().chain(wait).reduce(f64::min);
            }
        }
        (frames, cleanup)
    }

    /// Whether the last swiped row left since the last frame. It may be gone at once, without a frame
    /// on its way back, as under Reduce Motion, and then this frame has to draw it in its place.
    pub(super) fn swipes_left(&mut self) -> bool {
        std::mem::replace(&mut self.drew_swipe, !self.row_flights.is_empty()) && self.row_flights.is_empty()
    }

    pub(crate) fn tick_rows(&mut self, now: f64) {
        self.row_flights.retain_mut(|r| {
            let pending = r.drag_idle.is_some() && r.settle.is_none();
            let playing = r.settle.as_ref().is_some_and(|settle| settle.is_current(r.row.run.changes, now));
            if !pending && !playing || r.row.deadline().is_some_and(|deadline| now >= deadline) {
                r.row.tick(now);
            }
            r.row.run.motion.state() != SwipeState::Closed
        });
    }

    pub(super) fn row_flight(&self, e: u32) -> Option<&RowFlight> {
        self.row_flights.iter().find(|r| r.element == e)
    }
}

#[cfg(test)]
#[path = "row_swipe_tests.rs"]
mod swipe_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        binary::DecodeProfile,
        display::{Display, Grid, Stage},
        document::decode,
        layout::{box_model, engine::TextAnswer, tree::Kind},
        model::Trust,
    };

    struct Lines;

    impl TextHost for Lines {
        fn text(&mut self, item: TextItem<'_>, _: f64) -> TextAnswer {
            let size = box_model::Size { width: item.text.len() as f64 * 7.25, height: 16.0 };
            TextAnswer { size, reusable: true }
        }

        fn image(&mut self, _: &str) -> box_model::Size {
            box_model::Size::default()
        }
    }

    #[test]
    fn a_swiped_row_is_not_kept_while_the_list_scrolls() {
        let hex = include_str!("../../tests/fixtures/display-swipes.txt").trim();
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap();
        let bytes: Vec<u8> = (0..hex.len()).step_by(2).map(byte).collect();
        let viewport = box_model::Size { width: 420.0, height: 700.0 };
        let mut pages = [(); 2].map(|_| {
            let document = decode(&bytes, DecodeProfile::Bundled).unwrap();
            let session = Session::open(document, Trust::App).unwrap();
            (session, PageLayout::default(), Display::default())
        });
        let (mut swiped, mut kept, mut row) = (0, [0; 2], None);
        for turn in 0..130 {
            pages[1].2 = Display::default();
            let time = f64::from(turn) / 60.0;
            for (session, page, display) in &mut pages {
                let find = |page: &PageLayout, kind, at: f64| {
                    let elements = (0..session.instances().len()).filter_map(|i| page.element(i));
                    let mut found = elements.filter(|&e| page.layout.n(e).kind == kind);
                    found.find(|&e| page.layout.n(e).frame.y >= at)
                };
                if let Some(scroll) = find(page, Kind::Scroll, 0.0) {
                    page.scroll_by(scroll, 3.0);
                }
                if turn == 20 {
                    let e = find(page, Kind::HStack, 400.0).unwrap();
                    row = Some((page.instance_of(e), page.identity(e)));
                }
                let phase = match turn {
                    20 => Some((Phase::Began, 0.0)),
                    21..40 => Some((Phase::Changed, -2.0 * f64::from((turn - 20).min(40 - turn)))),
                    40 => Some((Phase::Ended, 0.0)),
                    _ => None,
                };
                if let Some((phase, translation)) = phase {
                    let (instance, identity) = row.unwrap();
                    let gesture =
                        Gesture { instance, identity, rtl: false, phase, direction: -1.0, translation, time, sampled: time };
                    page.track_row(gesture, session, &mut Lines, false, false).unwrap();
                }
                session.show(page, &mut Lines, viewport).unwrap();
                page.display_at(Stage::at(time), viewport, Grid::default(), display);
            }
            let [(.., kept_page, shown), (.., anew)] = &pages;
            assert_eq!(shown.layers, anew.layers, "{turn}");
            assert_eq!(shown.ops, anew.ops, "{turn}");
            let flights = |display: &Display| format!("{:?}", display.flight_groups());
            assert_eq!(flights(shown), flights(anew), "{turn}");
            if !kept_page.row_flights.is_empty() {
                assert_eq!(shown.kept_layers(), 0, "{turn}");
                swiped += usize::from(!shown.flight_groups().is_empty());
            } else if shown.kept_layers() > 0 {
                kept[usize::from(turn > 40)] += 1;
            }
        }
        assert!(swiped > 15 && kept[0] > 10 && kept[1] > 3, "{swiped} {kept:?}");
    }
}
