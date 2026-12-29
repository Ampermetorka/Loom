use super::{guard, lend};
use loom_animation_clock::display;

control_calls! {
    fn loom_frames_interval(limit:f64) -> f64 = 0., display::interval(limit);
    fn loom_frames_ticks(interval:f64, rate:f64) -> f64 = rate, display::ticks(interval, rate);
    fn loom_frames_rate(intervals:*const f64, count:usize, top:f64) -> f64 = 60.,
        lend(intervals, count, |values| display::rate(values.unwrap_or_default(), top));
    fn loom_frames_model_time(host:f64, frame:f64) -> f64 = host, display::model_time(host, frame);
    fn loom_frames_due(last:f64, interval:f64, now:f64, elapsed:bool) -> bool = false,
        display::due(last, interval, now, elapsed);
    fn loom_frames_duration(last:f64, interval:f64, now:f64, vsync:f64, period:f64, elapsed:bool) -> f64 = period,
        display::duration(last, interval, now, vsync, period, elapsed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_list_uses_the_screen_and_an_unlimited_link_keeps_it() {
        assert_eq!(loom_frames_rate(std::ptr::null(), 0, 75.), 75.);
        let intervals = [loom_frames_interval(30.), loom_frames_interval(0.)];
        assert_eq!(loom_frames_rate(intervals.as_ptr(), 1, 120.), 30.);
        assert_eq!(loom_frames_rate(intervals.as_ptr(), 2, 120.), 120.);
    }
}
