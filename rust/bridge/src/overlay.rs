use crate::scroll::ControlRect;
use loom_runtime::page::effects::{Flight, Options, Plan};
use loom_runtime::session::packet;

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct LoomOverlayFlight {
    ax: f64,
    ay: f64,
    bx: f64,
    by: f64,
    elevation: f64,
    scale: f64,
}

impl From<Flight> for LoomOverlayFlight {
    fn from(value: Flight) -> Self {
        let Flight { from: [ax, ay], to: [bx, by], elevation, scale } = value;
        Self { ax, ay, bx, by, elevation, scale }
    }
}

#[derive(Default)]
#[repr(C)]
pub struct LoomOverlayPlan {
    frame: ControlRect,
    duration: f64,
    flight: LoomOverlayFlight,
}

pub fn prepare(bytes: &[u8], start: ControlRect, target: ControlRect, flies: bool, rtl: bool) -> Option<LoomOverlayPlan> {
    let options = packet::page(bytes, Options::from_host)??;
    let plan = if flies {
        Plan::fly(start.into(), target.into(), &options)
    } else {
        Plan::play(target.into(), &options, rtl)
    }?;
    Some(LoomOverlayPlan {
        frame: plan.frame.into(),
        duration: plan.duration,
        flight: plan.flight.map(Into::into).unwrap_or_default(),
    })
}
