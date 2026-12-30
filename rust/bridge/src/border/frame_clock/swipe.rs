mod run;

use crate::border::{Number, guard, lend};
use crate::{find, scroll::SwipeMotionObject};
#[cfg(test)]
use crate::keep;
use loom_motion::{SwipeLayout, SwipeMetrics, SwipeMotion, SwipeParameters};
use loom_runtime::controls::{
    Point as HitPoint,
    reveal::{Delivery, Update as OptionUpdate},
    swipe,
};
use std::sync::Mutex;

#[repr(C)]
#[derive(Default)]
struct Delivered {
    action: u8,
    stop_tracking: bool,
    waiting: bool,
}

#[repr(C)]
#[derive(Default)]
struct Refresh {
    ended: bool,
    replace: bool,
    close: bool,
}

#[repr(C)]
#[derive(Default)]
struct Clock {
    frame_rate: f64,
    fill_hold: f64,
    update_timeout: f64,
}

#[repr(C)]
#[derive(Default)]
struct Distances {
    open: f64,
    confirmation: f64,
    armed: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Title {
    width: f64,
    icon: u8,
}

impl Number for Title {}

control_calls! {
    fn loom_swipe_order(direction:f64,count:usize,index:usize) -> usize = 0,
        swipe::drawing_order(direction, count).nth(index).unwrap_or_default();
    fn loom_swipe_accepts(x:f64,y:f64,left:f64,top:f64,width:f64,height:f64,opacity:f64,scale:f64) -> bool = false, {
        let frame = loom_runtime::model::Frame { x: left, y: top, width, height };
        swipe::accepts_button(HitPoint { x, y }, (frame, opacity, scale))
    };
    fn loom_swipe_hit_button(layout:u64,motion:u64,x:f64,y:f64) -> isize = -1, {
        find::<SwipeLayout>(layout).and_then(|layout| {
            let motion = find::<SwipeMotionObject>(motion)?;
            let active = motion.motion.lock().ok()?;
            swipe::hit_button(&layout, &active, HitPoint { x, y })
        }).map_or(-1, |index| index as isize)
    };
    fn loom_swipe_deliver(motion:u64,delivered:bool,waiting:bool,busy:bool,enabled:bool,fill:bool,close_on_update:bool) -> Delivered = Delivered::default(), {
        let filling = || find::<SwipeMotionObject>(motion)
            .is_some_and(|m| m.motion.lock().is_ok_and(|m| swipe::Motion::filling(&*m)));
        let Some(choice) = Delivery::choose(delivered, waiting, filling, busy, enabled, fill, close_on_update) else {
            return Delivered::default();
        };
        let action = match choice {
            Delivery::Fill => 1,
            Delivery::Update => 2,
            Delivery::Close => 3,
        };
        Delivered { action, stop_tracking: choice.stop_tracking(), waiting: choice.wait_for_update() }
    };
    fn loom_swipe_refresh(compatible:bool,equal:bool,active:bool,waiting:bool) -> Refresh = Refresh::default(), {
        let update = OptionUpdate::decide(compatible, equal, active, waiting);
        Refresh {
            ended: update == OptionUpdate::Ended,
            replace: matches!(update, OptionUpdate::Replace { .. }),
            close: matches!(update, OptionUpdate::Close | OptionUpdate::Replace { close: true }),
        }
    };
    fn loom_swipe_clock() -> Clock = Clock::default(), Clock {
        frame_rate: swipe::FRAME_RATE,
        fill_hold: swipe::FILL_HOLD,
        update_timeout: swipe::UPDATE_TIMEOUT,
    };
    fn loom_swipe_sideways(dx:f64,dy:f64) -> bool = false, loom_motion::is_sideways(dx, dy);
    fn loom_swipe_distances(p:SwipeParameters) -> Distances = Distances::default(), Distances {
        open: p.open_distance(),
        confirmation: p.confirmation_distance(),
        armed: p.armed_distance(),
    };
    fn loom_swipe_metrics(height:f64,icons:bool,scale:f64,line:f64) -> SwipeMetrics = SwipeMetrics::new(0.,false,0.,0.),
        SwipeMetrics::new(height, icons, scale, line);
    fn loom_swipe_fit(height:f64,titles:*const Title,count:usize,pills:bool,line:f64) -> SwipeMetrics = SwipeMetrics::new(0.,false,0.,0.),
        lend(titles, count, |titles| {
            let titles = titles.unwrap_or_default().iter().map(|t| (t.width, t.icon != 0));
            SwipeMetrics::fit_titles(height, titles, pills, line)
        });
}

#[test]
fn swipe_measurements_cover_titles() {
    let titles = [
        Title {
            width: 80.,
            icon: 1,
        },
        Title {
            width: 42.,
            icon: 0,
        },
    ];
    let fit = |pills| loom_swipe_fit(70., titles.as_ptr(), titles.len(), pills, 14.);
    let m = fit(false);
    assert_eq!(m.shape.width, 40.);
    assert_eq!(m.spacing, 26.);
    assert_eq!(m.edge_inset, 23.);
    assert_eq!(fit(true).shape.width, 87.);
    let empty = loom_swipe_fit(70., std::ptr::null(), 0, false, 14.);
    assert_eq!(empty, loom_swipe_metrics(70., false, 0.8, 14.));
}

#[test]
fn swipe_delivery_and_updates_share_the_row_transition() {
    let motion = SwipeMotionObject::keep(SwipeMotion::default(), None).id;
    let deliver = |busy, fill, close| {
        loom_swipe_deliver(motion, false, false, busy, true, fill, close)
    };
    assert_eq!(deliver(true, true, true).action, 0);
    let fill = deliver(false, true, true);
    assert_eq!(fill.action, 1);
    assert!(fill.stop_tracking && !fill.waiting);
    let update = deliver(false, false, true);
    assert_eq!(update.action, 2);
    assert!(!update.stop_tracking && update.waiting);
    let close = deliver(false, false, false);
    assert_eq!(close.action, 3);
    assert!(!close.stop_tracking && !close.waiting);
    find::<SwipeMotionObject>(motion)
        .unwrap()
        .motion
        .lock()
        .unwrap()
        .settle(300., 0., true, true);
    assert_eq!(deliver(false, true, false).action, 0);
    assert!(crate::free(motion));
    for active in [false, true] {
        for waiting in [false, true] {
            let changed = loom_swipe_refresh(true, false, active, waiting);
            assert!(changed.replace && !changed.ended);
            let same = loom_swipe_refresh(true, true, active, waiting);
            assert!(!same.replace && !same.ended);
            assert_eq!(changed.close, active && waiting);
            assert_eq!(same.close, active && waiting);
            let ended = loom_swipe_refresh(false, false, active, waiting);
            assert!(ended.ended && !ended.replace && !ended.close);
        }
    }
}
