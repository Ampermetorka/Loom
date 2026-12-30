use super::{find, frame::Writer, input::*, interaction::scalar};
use crate::scroll::SwipeMotionObject;
use loom_runtime::{
    controls::{
        Point,
        actions::Tap,
        batch::{Change, Input as Control, TimedInput},
        reveal::{RowIcon, RowState},
        row_wheel::RowWheelEvent,
        swipe::{Held, HeldKind, Report},
        swipe_wheel::EventPhase,
    },
    identity::InstanceId,
    layout::tree::Kind,
    page::{Page, Scroll, Snapshot},
    session::{Input, Session},
};

pub(super) struct Call {
    row: (InstanceId, u32),
    reply: Reply,
}

enum Reply {
    Drag(Report),
    Swipe(i32),
}

fn place(session: &Session<'_>, instance: u32) -> Option<(InstanceId, u32)> {
    session.instances().get(instance as usize).map(|i| (i.identity, i.node.0))
}

pub(super) fn call(session: &Session<'_>, change: &Change) -> Option<Call> {
    let (instance, reply) = match *change {
        Change::SwipeDrag { instance, report } => (instance, Reply::Drag(report)),
        Change::Swipe { instance, direction, .. } => (instance, Reply::Swipe(direction)),
        _ => return None,
    };
    Some(Call { row: place(session, instance)?, reply })
}

pub(super) struct KeyCall {
    control: (InstanceId, u32),
    does: KeyAct,
}

enum KeyAct {
    Press,
    Pick(i64),
    Adjust(bool),
}

pub(super) fn key_call(session: &Session<'_>, change: &Change) -> Option<KeyCall> {
    let (instance, does) = match *change {
        Change::Activate { instance, .. } => (instance, KeyAct::Press),
        Change::Pick { instance, index } => (instance, KeyAct::Pick(index.try_into().ok()?)),
        Change::Adjust { instance, direction } => (instance, KeyAct::Adjust(direction > 0)),
        _ => return None,
    };
    Some(KeyCall { control: place(session, instance)?, does })
}

pub(super) fn without_argument(control: (InstanceId, u32)) -> KeyCall {
    KeyCall { control, does: KeyAct::Press }
}

pub(super) fn write_keys(w: &mut Writer, calls: Vec<KeyCall>) -> Option<()> {
    w.count(calls.len())?;
    for KeyCall { control, does } in calls {
        w.open(3)?;
        w.place(control)?;
        match does {
            KeyAct::Press => w.byte(0)?,
            KeyAct::Pick(index) => w.whole(index)?,
            KeyAct::Adjust(up) => w.flag(up)?,
        }
    }
    Some(())
}

impl Writer {
    fn open(&mut self, count: usize) -> Option<()> {
        self.byte(6)?;
        self.count(count)
    }

    fn whole(&mut self, n: i64) -> Option<()> {
        self.byte(3)?;
        self.put(&n.to_le_bytes())
    }

    fn real(&mut self, n: f64) -> Option<()> {
        self.byte(4)?;
        self.floats(&[n])
    }

    fn flag(&mut self, on: bool) -> Option<()> {
        self.byte(if on { 2 } else { 1 })
    }

    fn place(&mut self, (identity, node): (InstanceId, u32)) -> Option<()> {
        self.whole(identity.0 as i64)?;
        self.whole(node.into())
    }

    fn samples(&mut self, samples: &[(f64, f64)]) -> Option<()> {
        self.open(samples.len() * 2)?;
        samples.iter().try_for_each(|&(time, x)| {
            self.real(time)?;
            self.real(x)
        })
    }
}

pub(super) fn write(w: &mut Writer, session: &Session<'_>, rows: Vec<RowState>, held: Option<Held>, calls: Vec<Call>) -> Option<()> {
    let rows = rows
        .into_iter()
        .filter_map(|row| {
            let instance = session.instances().iter().find(|i| i.identity == row.identity)?;
            Some((instance.node.0, row))
        })
        .collect::<Vec<_>>();
    w.count(3)?;
    w.open(rows.len())?;
    for (node, row) in rows {
        w.open(15)?;
        w.place((row.identity, node))?;
        w.flag(row.active)?;
        w.flag(row.rtl)?;
        w.real(row.direction)?;
        w.real(row.time)?;
        let motion = SwipeMotionObject::keep(row.motion, Some(row.sides));
        w.whole(motion.id as i64)?;
        w.flag(row.awaits_update)?;
        w.flag(row.delivered)?;
        w.flag(row.tracking)?;
        w.whole(row.pressed.map_or(-1, |index| index as i64))?;
        w.flag(row.highlighted)?;
        match row.deadline {
            Some(time) => w.real(time)?,
            None => w.byte(0)?,
        }
        w.samples(&row.samples)?;
        w.flag(row.needs_icons)?;
    }
    match held.and_then(|held| Some((place(session, held.instance)?, held))) {
        Some((at, held)) => {
            w.open(5)?;
            w.whole(match held.kind {
                HeldKind::Row => 0,
                HeldKind::Drag => 1,
                HeldKind::View => 2,
            })?;
            w.place(at)?;
            w.real(held.moved)?;
            w.samples(&held.samples)?;
        }
        None => w.open(0)?,
    }
    w.open(calls.len())?;
    for Call { row, reply } in calls {
        w.open(3)?;
        w.place(row)?;
        match reply {
            Reply::Drag(report) => {
                w.open(4)?;
                w.byte(5)?;
                w.string(report.phase)?;
                w.real(report.progress)?;
                w.real(report.translation)?;
                w.real(report.velocity)?;
            }
            Reply::Swipe(direction) => w.whole(direction.into())?,
        }
    }
    Some(())
}

pub(super) fn read(row: Input<'_>) -> Option<RowState> {
    let &[
        Input::Int(identity),
        Input::Int(_),
        Input::Bool(active),
        Input::Bool(rtl),
        direction,
        time,
        Input::Int(motion),
        Input::Bool(awaits_update),
        Input::Bool(delivered),
        Input::Bool(tracking),
        Input::Int(pressed),
        Input::Bool(highlighted),
        deadline,
        Input::List(samples),
        Input::List(icons),
    ] = list(row)?
    else {
        return None;
    };
    let object = find::<SwipeMotionObject>(motion as u64)?;
    let motion = object.motion.lock().ok()?.clone();
    Some(RowState {
        identity: InstanceId(identity as u64),
        sides: object.sides.clone()?,
        active,
        rtl,
        direction: scalar(direction)?,
        time: scalar(time)?,
        motion,
        awaits_update,
        delivered,
        tracking,
        pressed: usize::try_from(pressed).ok(),
        highlighted,
        deadline: match deadline {
            Input::Null => None,
            time => Some(scalar(time)?),
        },
        samples: samples
            .chunks_exact(2)
            .map(|pair| Some((scalar(pair[0])?, scalar(pair[1])?)))
            .collect::<Option<Vec<_>>>()?,
        icons: icons.iter().map(|&row| icon(row)).collect::<Option<Vec<_>>>()?,
        needs_icons: false,
    })
}

fn icon(row: Input<'_>) -> Option<Option<RowIcon>> {
    if matches!(row, Input::Null) {
        return Some(None);
    }
    let &[Input::Text(name), width, height, offset, Input::Bool(flipped)] = list(row)? else {
        return None;
    };
    let size = loom_motion::Size { width: scalar(width)?, height: scalar(height)? };
    Some(Some(RowIcon { name: name.into(), size, offset: scalar(offset)?, flipped }))
}

pub(super) fn wheel(page: &mut Page<'_>, event: &[Input<'_>], slide: Option<(u32, f64)>) -> Option<u8> {
    let &[
        x,
        y,
        dx,
        dy,
        phase,
        momentum,
        Input::Bool(horizontal_start),
        Input::Bool(inverted),
        Input::Bool(trailing),
        Input::Bool(leading),
        sampled,
    ] = event
    else {
        return None;
    };
    let point = match x {
        Input::Null => None,
        x => Some(Point { x: scalar(x)?, y: scalar(y)? }),
    };
    let answer = page.wheel_rows(RowWheelEvent {
        point,
        delta: Point { x: scalar(dx)?, y: scalar(dy)? },
        phase: EventPhase(integer(phase)?),
        momentum: EventPhase(integer(momentum)?),
        horizontal_start,
        inverted,
        refused: [trailing, leading],
        sampled: scalar(sampled)?,
    }, slide.map(|(instance, distance)| Scroll { instance, distance })).ok()?;
    let flags = [answer.used, answer.turns, answer.claims, answer.starts, answer.holds, answer.replays, answer.rests];
    Some(flags.into_iter().enumerate().fold(0, |bits, (at, on)| bits | u8::from(on) << at))
}

pub(super) fn write_settles(w: &mut Writer, page: Snapshot<'_, '_>, rows: Vec<loom_runtime::display::RowSettling>) -> Option<()> {
    for row in rows {
        w.floats(&[row.start, row.duration])?;
        w.count(row.offsets.len())?;
        w.floats(&row.offsets)?;
        let layout = page.layout;
        let media: Vec<_> = page.session.instances().iter().enumerate().filter(|(i, item)| {
            item.kind == Kind::Media as u8 && layout.element(*i).is_some_and(|e| e == row.element || layout.is_inside(e, row.element))
        }).map(|(_, item)| item.identity.0).collect();
        w.count(media.len())?;
        for identity in media {
            w.u64(identity)?;
        }
    }
    Some(())
}

pub(super) fn give_icons(live: &mut super::LivePage, icons: &[Input<'_>]) -> Option<()> {
    let icons = icons.iter().map(|&row| icon(row)).collect::<Option<Vec<_>>>()?;
    live.page.give_row_icons(icons, &mut live.metrics).ok()?;
    Some(())
}

pub(super) fn step_rows(live: &mut super::LivePage, now: f64) -> Option<()> {
    let steps = live.page.take_row_steps();
    let inputs: Vec<_> = steps.into_iter().map(|step| TimedInput { time: now, event: Control::StepRow(step) }).collect();
    step(live, now, &inputs)
}

pub(super) fn close_rows(live: &mut super::LivePage, now: f64, animated: bool, drops: bool) -> Option<()> {
    step(live, now, &[TimedInput { time: now, event: Control::CloseRows { animated, drops } }])?;
    if drops {
        live.page.drop_row_wheel();
    }
    Some(())
}

fn step(live: &mut super::LivePage, now: f64, inputs: &[TimedInput<'_>]) -> Option<()> {
    let surface = super::Surface { now, ..live.surface };
    live.page.step_inputs(&[], inputs, surface, &mut live.metrics, |_, _, _| Tap::default()).ok()?;
    live.surface = surface;
    Some(())
}

#[cfg(test)]
mod tests {
    use super::super::{queries::query, stage::{Reply, Stage}};
    use loom_runtime::session::Input::*;

    const PAGE: &str = r##"
        ZStack(alignment: .topLeading) {
            Rect().fill(.card).frame(width: 200, height: 62)
                .reveal(leading: [["id": "read", "title": "Read"]], trailing: [["id": "pin", "title": "Pin"], ["id": "archive", "title": "Archive", "fill": true]]) { emit("reveal", action) }.id("row")
        }.fillWidth().fillHeight()
    "##;
    const BEGAN: i64 = 1;
    const CHANGED: i64 = 4;
    const ENDED: i64 = 8;

    struct Row(Stage);

    impl Row {
        fn open() -> Self {
            Self(Stage::ready(PAGE))
        }

        fn wheel(&mut self, dx: f64, dy: f64, phase: i64, momentum: i64) -> (u8, Vec<String>) {
            self.0.time += 0.016;
            let [x, y] = [100., 31.].map(Double);
            let flags = query(self.0.id, &[Text("rowWheel"), x, y, Double(dx), Double(dy), Int(phase), Int(momentum), Bool(false), Bool(true), Bool(false), Bool(false), Double(self.0.time), Null, Double(0.)]).unwrap()[0];
            let emitted = if flags & 2 != 0 { Reply(&self.0.ask(&[Text("stepRows"), Double(self.0.time)])).emitted() } else { Vec::new() };
            (flags, emitted)
        }

        fn shown(&self) -> u8 {
            query(self.0.id, &[Text("openRow")]).unwrap()[0]
        }

        fn swipe(&mut self, distance: f64) -> Vec<String> {
            self.wheel(0., 0., BEGAN, 0);
            for _ in 0..10 {
                self.wheel(distance / 10., 0., CHANGED, 0);
                self.0.time += 0.05;
            }
            self.wheel(0., 0., ENDED, 0).1
        }
    }

    #[test]
    fn the_speed_of_a_swipe_is_taken_from_the_clock_of_its_events() {
        // The same short way, told as a flick and as a slow pull: only the flick opens the row.
        for (step, open) in [(0.016, 4), (0.2, 0)] {
            let mut row = Row::open();
            let mut emitted = Vec::new();
            for (at, (dx, phase)) in [(0., BEGAN), (-10., CHANGED), (-20., CHANGED), (-20., CHANGED), (0., ENDED)].into_iter().enumerate() {
                row.0.time += 0.3;
                let sampled = 100. + at as f64 * step;
                let flags = query(row.0.id, &[Text("rowWheel"), Double(100.), Double(31.), Double(dx), Double(0.), Int(phase), Int(0), Bool(false), Bool(true), Bool(false), Bool(false), Double(sampled), Null, Double(0.)]).unwrap()[0];
                if flags & 2 != 0 {
                    emitted.extend(Reply(&row.0.ask(&[Text("stepRows"), Double(row.0.time)])).emitted());
                }
            }
            assert!(emitted.is_empty(), "{emitted:?}");
            assert_eq!(row.shown() & 4, open, "{step}");
        }
    }

    #[test]
    fn closing_the_rows_cancels_a_drag_of_the_apps_own() {
        let mut row = Row(Stage::ready(&PAGE.replace(r#".reveal(leading: [["id": "read", "title": "Read"]], trailing: [["id": "pin", "title": "Pin"], ["id": "archive", "title": "Archive", "fill": true]]) { emit("reveal", action) }"#, r#".onSwipeDrag(trailing: true) { emit("drag", phase) }"#)));
        row.wheel(0., 0., BEGAN, 0);
        row.wheel(-20., 0., CHANGED, 0);
        assert_eq!(row.wheel(-20., 0., CHANGED, 0).1, ["drag changed"]);
        assert_eq!(row.shown(), 0);
        row.0.time += 0.016;
        assert_eq!(Reply(&row.0.ask(&[Text("closeRows"), Double(row.0.time), Bool(true), Bool(false)])).emitted(), ["drag cancelled"]);
    }

    #[test]
    fn a_row_that_closes_at_once_is_painted_back_in_its_place() {
        // Under Reduce Motion the lift ends the swipe in the same step, with no frame on the row's way back.
        let mut row = Row::open();
        row.0.reduces_motion = true;
        row.0.draw(row.0.time, &[]);
        row.0.page(|live| {
            live.surface.renders_frames = false;
            live.page.set_exits(loom_runtime::display::Exits::Hosted);
        });
        crate::page::motion_tests::hosted(row.0.id);
        row.swipe(-130.);
        assert!(crate::mac_display::painted_shifts(row.0.id).contains(&-130.));
        // Back to two points from the place, and let go.
        row.wheel(0., 0., BEGAN, 0);
        row.wheel(64., 0., CHANGED, 0);
        row.0.time += 0.05;
        row.wheel(64., 0., CHANGED, 0);
        assert!(crate::mac_display::painted_shifts(row.0.id).contains(&-2.));
        row.0.time += 0.05;
        row.wheel(0., 0., ENDED, 0);
        assert_eq!(row.shown(), 0);
        assert_eq!(crate::mac_display::painted_shifts(row.0.id), Vec::<f64>::new());
    }

    #[test]
    fn a_swipe_of_another_row_closes_the_open_one() {
        let two = PAGE.replace("ZStack(alignment: .topLeading) {", "ZStack(alignment: .topLeading) { VStack(alignment: .leading, spacing: 0) {")
            .replace(r#".id("row")"#, r#".id("row")
            Rect().fill(.card).frame(width: 200, height: 62).reveal(trailing: [["id": "pin"]]) { emit("reveal", action) } }"#);
        let mut row = Row(Stage::ready(&two));
        let rows = |row: &Row| row.0.page(|live| live.page.swiped_rows().iter().map(|r| r.motion.body().target).collect::<Vec<_>>());
        let swipe = |row: &mut Row, y: f64, step: f64| {
            for (dx, phase) in [(0., BEGAN), (step, CHANGED), (step, CHANGED), (step, CHANGED), (0., ENDED)] {
                row.0.time += 0.05;
                let flags = query(row.0.id, &[Text("rowWheel"), Double(100.), Double(y), Double(dx), Double(0.), Int(phase), Int(0), Bool(false), Bool(true), Bool(false), Bool(false), Double(row.0.time), Null, Double(0.)]).unwrap()[0];
                if flags & 2 != 0 {
                    row.0.ask(&[Text("stepRows"), Double(row.0.time)]);
                }
            }
        };
        swipe(&mut row, 31., -36.);
        assert_eq!(rows(&row).len(), 1);
        assert!(rows(&row)[0] != 0.);
        swipe(&mut row, 93., -20.);
        let targets = rows(&row);
        assert_eq!(targets.len(), 2, "the open row closes with its way instead of being dropped: {targets:?}");
        assert_eq!(targets.iter().filter(|&&target| target == 0.).count(), 1, "{targets:?}");
        row.0.time += 5.;
        row.0.ask(&[Text("stepRows"), Double(row.0.time)]);
        row.0.draw(row.0.time, &[]);
        assert_eq!(rows(&row).len(), 1);
    }

    #[test]
    fn an_open_row_says_whether_it_starts_swipes_at_its_sides_only() {
        for (page, edged) in [(PAGE.to_owned(), 0), (PAGE.replace("]) { emit", "], edge: 150) { emit"), 32)] {
            let mut row = Row(Stage::ready(&page));
            row.swipe(-130.);
            assert_eq!(row.shown() & 39, 1 | 2 | 4 | edged);
        }
    }

    #[test]
    fn a_wheel_swipe_opens_the_row_and_its_momentum_is_swallowed() {
        let mut row = Row::open();
        assert_eq!(row.shown(), 0);
        assert_eq!(row.wheel(0., 0., BEGAN, 0).0, 1 | 16);
        assert_eq!(row.wheel(-30., 0., CHANGED, 0).0, 1 | 2 | 4 | 8);
        assert_eq!(row.shown() & 15, 1 | 2 | 4 | 8);
        for _ in 0..4 {
            row.0.time += 0.05;
            row.wheel(-25., 0., CHANGED, 0);
        }
        row.0.time += 0.2;
        assert!(row.wheel(0., 0., ENDED, 0).1.is_empty());
        assert_eq!(row.shown() & 15, 1 | 2 | 4);
        assert_eq!(row.wheel(-20., 0., 0, BEGAN).0 & 3, 1);
    }

    #[test]
    fn a_vertical_swipe_is_left_to_the_list_and_closes_the_open_row() {
        let mut row = Row::open();
        assert_eq!(row.wheel(0., -12., BEGAN, 0).0 & 3, 0);
        row.swipe(-130.);
        assert_eq!(row.shown() & 7, 1 | 2 | 4);
        row.0.time += 1.;
        assert_eq!(row.wheel(0., -12., BEGAN, 0).0, 2);
        assert_eq!(row.shown() & 4, 0);
    }

    #[test]
    fn a_full_swipe_runs_the_first_action_and_clicks() {
        let mut row = Row::open();
        row.wheel(0., 0., BEGAN, 0);
        for _ in 0..8 {
            row.0.time += 0.05;
            row.wheel(-30., 0., CHANGED, 0);
        }
        assert_eq!(row.shown() & 16, 16);
        row.0.time += 0.2;
        assert_eq!(row.wheel(0., 0., ENDED, 0).1, ["reveal archive"]);
    }

    #[test]
    fn an_open_row_paints_its_titles_for_the_mac() {
        let mut row = Row::open();
        row.swipe(-130.);
        let painted = crate::mac_display::painted_names(row.0.id);
        for (kind, name) in [(9, "Pin"), (9, "Archive")] {
            assert!(painted.contains(&(kind, name.to_owned())), "{name} {painted:?}");
        }
    }

    #[test]
    fn a_click_on_a_button_of_the_open_row_runs_it() {
        let mut row = Row::open();
        row.swipe(-130.);
        row.0.time += 2.;
        row.0.draw(row.0.time, &[]);
        let on = |x, y| query(row.0.id, &[Text("onOpenRow"), Double(x), Double(y), Null, Double(0.)]).unwrap()[0];
        assert_eq!([on(110., 31.), on(110., 150.)], [1, 0]);
        let emitted: Vec<_> = [row.0.press([110., 31.]), row.0.release([110., 31.])].concat();
        assert_eq!(emitted, ["reveal pin"]);
    }

    #[test]
    fn a_let_go_row_is_handed_to_the_host_once_and_asks_for_no_frames() {
        let mut row = Row::open();
        // As on a Mac: the window draws no frames of its own, and the host plays the loops.
        row.0.page(|live| {
            live.surface.renders_frames = false;
            live.page.set_exits(loom_runtime::display::Exits::Hosted);
        });
        crate::page::motion_tests::hosted(row.0.id);
        row.swipe(-60.);
        let motion = || {
            let answer = crate::page::motion(row.0.id);
            let bytes = crate::find::<Vec<u8>>(answer.id).unwrap().to_vec();
            assert!(crate::free(answer.id));
            (bytes[0] & 1, f64::from_le_bytes(bytes[1..9].try_into().unwrap()), bytes[0] >> 7)
        };
        let (moving, due, cleans_up) = motion();
        assert_eq!((moving, cleans_up), (0, 1), "{due}");
        assert!(due > row.0.time + 0.2 && due < row.0.time + 5.);
        let tracks = crate::mac_display::painted_tracks(row.0.id);
        for path in [0, 5, 20, 21] {
            assert!(tracks.contains(&path), "{path} {tracks:?}");
        }
        row.0.ask(&[Text("stepRows"), Double(due + 0.01)]);
        assert!(crate::mac_display::painted_tracks(row.0.id).is_empty());
        assert_eq!(row.shown() & 15, 1 | 2 | 4);
    }

    #[test]
    fn a_new_swipe_takes_a_settling_row_from_where_it_is_now() {
        let mut row = Row::open();
        row.swipe(-60.);
        let shown = |row: &Row| row.0.page(|live| live.page.swiped_rows()[0].motion.body().value);
        let lifted = shown(&row);
        row.0.time += 0.1;
        row.wheel(0., 0., BEGAN, 0);
        row.wheel(-1., 0., CHANGED, 0);
        let taken = shown(&row);
        assert!(taken > lifted + 10., "{lifted} {taken}");
    }

    #[test]
    fn a_live_view_in_the_row_is_told_the_way_the_row_settles() {
        let mut row = Row(Stage::ready(&PAGE.replace("Rect().fill(.card).frame(width: 200, height: 62)", r#"ZStack { Media("clip").frame(width: 20, height: 20) }.frame(width: 200, height: 62)"#)));
        row.0.page(|live| {
            live.surface.renders_frames = false;
            live.page.set_exits(loom_runtime::display::Exits::Hosted);
        });
        crate::page::motion_tests::hosted(row.0.id);
        row.swipe(-60.);
        let bytes = query(row.0.id, &[Text("rowSettles")]).unwrap();
        let number = |at: usize| f64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
        let count = u32::from_le_bytes(bytes[16..20].try_into().unwrap()) as usize;
        let media = u32::from_le_bytes(bytes[20 + 8 * count..24 + 8 * count].try_into().unwrap());
        assert!(number(8) > 0.2 && count > 24, "{} {count}", number(8));
        assert!(number(20).abs() > 10. && number(12 + 8 * count).abs() < 0.5);
        assert_eq!(media, 1);
    }

    #[test]
    fn the_host_icons_take_the_place_of_the_named_ones() {
        let mut row = Row::open();
        row.swipe(-130.);
        let asked = |row: &Row| query(row.0.id, &[Text("openRow"), Bool(true)]).unwrap().len() > query(row.0.id, &[Text("openRow")]).unwrap().len();
        assert!(asked(&row));
        row.0.ask(&[Text("rowIcons"), List(&[List(&[Text("swipe:1:pin"), Double(40.), Double(40.), Double(0.), Bool(false)]), Null])]);
        assert!(!asked(&row));
        row.0.ask(&[Text("stepRows"), Double(row.0.time)]);
        assert!(crate::mac_display::painted_names(row.0.id).contains(&(10, "swipe:1:pin".to_owned())));
    }

    #[test]
    fn a_pressed_button_fades_its_shade_in() {
        let mut row = Row::open();
        row.0.page(|live| {
            live.surface.renders_frames = false;
            live.page.set_exits(loom_runtime::display::Exits::Hosted);
        });
        crate::page::motion_tests::hosted(row.0.id);
        row.swipe(-130.);
        row.0.ask(&[Text("stepRows"), Double(row.0.time + 3.)]);
        row.0.time += 3.;
        assert!(crate::mac_display::painted_tracks(row.0.id).is_empty());
        row.0.press([110., 31.]);
        row.0.page(|live| {
            live.surface.renders_frames = false;
            live.page.set_exits(loom_runtime::display::Exits::Hosted);
        });
        crate::page::motion_tests::hosted(row.0.id);
        row.0.ask(&[Text("stepRows"), Double(row.0.time)]);
        assert_eq!(crate::mac_display::painted_tracks(row.0.id), [0]);
    }

    #[test]
    fn closing_from_the_host_ends_the_row() {
        let mut row = Row::open();
        row.swipe(-130.);
        row.0.ask(&[Text("closeRows"), Double(row.0.time), Bool(true), Bool(false)]);
        assert_eq!(row.shown() & 7, 1 | 2);
        row.0.ask(&[Text("closeRows"), Double(row.0.time), Bool(false), Bool(true)]);
        assert_eq!(row.shown(), 0);
    }
}
