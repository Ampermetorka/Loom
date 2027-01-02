use super::{LivePage, PageHandle, Surface, find, frame::Writer, input::number};
use loom_motion::TimingCurve;
use loom_runtime::{page::row_pins::{Follow, Transition, HOP_CURVE}, session::Input};
pub(super) use loom_runtime::page::row_pins::RowPins as Pins;

fn write(pins: &mut Pins, page: &loom_runtime::page::Page<'_>, native: bool, slide: Option<f64>, scroll_changed: bool, w: &mut Writer) -> Option<()> {
    let previous = pins.previous_tracks.take().filter(|old| old != &pins.tracks);
    let due = pins.schedule().1;
    let motions = native && !pins.motions.is_empty();
    w.byte(u8::from(previous.is_some()) | u8::from(pins.departing) << 1 | u8::from(due.is_finite()) << 2
        | u8::from(scroll_changed) << 3 | u8::from(pins.pending_release()) << 4 | u8::from(pins.moved) << 5
        | u8::from(motions) << 7)?;
    if scroll_changed { w.u32(pins.scroll.unwrap_or(u32::MAX))?; }
    if due.is_finite() { w.floats(&[due])?; }
    if !native { return Some(()) }
    let plan = page.pin_scroll()?;
    w.floats(&[plan.offset])?;
    if previous.is_some() {
        let items = page.session().instances();
        w.count(pins.tracks.layers.len())?;
        for &(at, id, _) in &pins.tracks.layers {
            w.u64(id.0)?;
            w.u32(crate::mac_display::name(items, at as usize))?;
            w.u32(items.get(at as usize)?.node.0)?;
            w.floats(&[*plan.local.get(&id)?])?;
            w.byte(plan.fixed(id) as u8)?;
        }
    }
    if motions {
        w.count(pins.motions.len())?;
        for (&id, motion) in &pins.motions {
            w.u64(id.0)?;
            w.floats(&[*plan.local.get(&id)?])?;
            w.byte(plan.fixed(id) as u8)?;
            if let Some((distance, duration)) = motion.hop {
                w.floats(&[distance, duration])?;
                w.floats(&HOP_CURVE)?;
            } else {
                w.floats(&[0.])?;
            }
            let shared = motion.begin_offset == 0. && matches!(motion.release.as_slice(),
                [(0., y), _] if slide.is_some_and(|distance| (y - distance).abs() < 0.01));
            w.byte(shared as u8)?;
            if !shared {
                w.count(motion.release.len())?;
                if !motion.release.is_empty() {
                    w.floats(&[motion.begin_offset])?;
                    for &(time, y) in &motion.release { w.floats(&[time, y])?; }
                }
            }
        }
    }
    Some(())
}

fn finite(value: Input<'_>) -> Option<f64> {
    number(value).filter(|n| n.is_finite())
}

pub(super) fn render(live: &mut LivePage, surface: Surface, settings: &[Input<'_>], w: &mut Writer) -> Option<()> {
    let &[Input::Int(source), Input::Bool(holding), transition, presentation] = settings else { return None };
    let release = match transition {
        Input::Null => None,
        Input::List(&[duration, a, b, c, d]) => Some(Transition {
            start: surface.now, duration: finite(duration).filter(|&d| d > 0.)?,
            timing: TimingCurve::new([finite(a)?, finite(b)?, finite(c)?, finite(d)?]),
        }),
        _ => return None,
    };
    let mut follow = Follow {
        source: source as u64, holding, release, native: matches!(presentation, Input::List(_)), native_offset: None,
        suppress_hop: false, keep_departing: false, path: Vec::new(), flight_end: None,
    };
    let mut times = Vec::new();
    let mut slide = None;
    if let Input::List(&[Input::Int(instance), offset, Input::Bool(suppress_hop), keep, Input::List(glide_times), Input::List(glide_offsets)]) = presentation {
        if glide_times.len() != glide_offsets.len() || glide_offsets.len() > 4096 { return None }
        follow.native_offset = Some((u32::try_from(instance).ok()?, finite(offset)?));
        follow.suppress_hop = suppress_hop;
        follow.keep_departing = match keep {
            Input::Bool(flag) => flag,
            _ => { slide = Some(finite(keep)?); true }
        };
        times = glide_times.iter().copied().map(finite).collect::<Option<Vec<_>>>()?;
        follow.flight_end = times.last().copied();
        follow.path = glide_offsets.iter().copied().map(finite).collect::<Option<Vec<_>>>()?;
    } else if !matches!(presentation, Input::Null | Input::List(&[])) { return None }
    let pins = live.pins.get_or_insert_default();
    let previous = pins.scroll;
    let notices = {
        let handle = find::<PageHandle>(follow.source);
        let mut locked = match &handle { Some(h) => Some(h.try_lock().ok()?), None => None };
        let source = locked.as_deref_mut().and_then(Option::as_mut).map(|live| &mut live.page);
        pins.read(&live.page, source, &mut follow, surface).ok()?
    };
    pins.render(&mut live.page, &follow, surface, &mut live.metrics, notices, |turns| {
        crate::scroll::crossed(&times, &follow.path, follow.native_offset.map_or(0., |(_, y)| y), turns).unwrap_or_default()
    }).ok()?;
    super::effects::sync(&mut live.page);
    let scroll_changed = previous != pins.scroll;
    write(pins, &live.page, follow.native, slide, scroll_changed, w)
}
