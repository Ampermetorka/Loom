use super::guard;
use crate::navigation::{Header, header};
use loom_motion::pages::{Departure, HeaderDepartures};
use std::sync::{LazyLock, Mutex};

#[repr(C)]
#[derive(Default)]
struct HeaderDeparture {
    travel: f64,
    turn: u64,
    slide: bool,
    stop: bool,
}

fn headers() -> std::sync::MutexGuard<'static, HeaderDepartures> {
    static HEADERS: LazyLock<Mutex<HeaderDepartures>> = LazyLock::new(Default::default);
    HEADERS.lock().unwrap_or_else(|e| e.into_inner())
}

control_calls! {
    fn loom_nav_header(reserved:f64,bottom:f64,height:f64,real:f64,id:u64) -> Header = Default::default(),
        header(reserved, bottom, height, real, headers().keep(id));
    fn loom_nav_header_departure(id:u64,top:f64,height:f64,animated:bool,duration:f64,layer:bool) -> HeaderDeparture = Default::default(),
        match headers().dismiss(id, top, height, animated, duration, layer) {
            Departure::Remove { stop } => HeaderDeparture { stop, ..Default::default() },
            Departure::Slide { travel, turn } => HeaderDeparture { travel, turn, slide: true, stop: false },
        };
    fn loom_nav_header_done(id:u64,turn:u64) -> bool = false, headers().completed(id, turn);
}
