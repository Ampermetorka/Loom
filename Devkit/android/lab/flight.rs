pub(in crate::desktop) fn prime(at: Point<Pixels>) {
    interrupt();
    super::begin(at, true);
}

pub(in crate::desktop) fn fling(at: Point<Pixels>, time: f64) -> Option<f64> {
    let (flight, scene) = launch(at, 4400., time)?;
    let seconds = flight.motion.end_time() - time;
    INPUT.with_borrow_mut(|input| input.release = Some((flight, scene)));
    released(at).then_some(seconds)
}

pub(in crate::desktop) fn stop_lab() {
    interrupt();
}
