use crate::swift::{max, min};

pub fn interval(limit: f64) -> f64 {
    if limit.is_finite() && limit > 0. {
        1. / limit
    } else {
        0.
    }
}

pub fn ticks(interval: f64, rate: f64) -> f64 {
    rate / max(1., (rate * interval * 0.9 - 1e-9).ceil())
}

pub fn rate(intervals: &[f64], top: f64) -> f64 {
    if !top.is_finite() || top <= 0. {
        return 60.;
    }
    if intervals.is_empty() || intervals.iter().any(|v| !v.is_finite() || *v <= 0.) {
        return top;
    }
    let wanted: Vec<_> = intervals.iter().map(|&v| ticks(v, top)).collect();
    let fastest = wanted.iter().copied().fold(0., max);
    if !fastest.is_finite() || fastest <= 0. {
        return top;
    }
    let limit = (top / fastest).ceil().clamp(1., 4096.) as u32;
    for divisor in (2..=limit).rev() {
        let rate = top / f64::from(divisor);
        if intervals
            .iter()
            .zip(&wanted)
            .all(|(&interval, &needed)| ticks(interval, rate) >= needed - 1e-9)
        {
            return rate;
        }
    }
    top
}

pub fn model_time(host: f64, frame: f64) -> f64 {
    if frame > 0. && (host - frame).abs() < 0.25 {
        frame
    } else {
        host
    }
}

pub fn due(last: f64, interval: f64, now: f64, elapsed: bool) -> bool {
    if last > 0. {
        (interval <= 0. || now - last >= interval * 0.9) && (!elapsed || now > last)
    } else {
        true
    }
}

pub fn duration(last: f64, interval: f64, now: f64, vsync: f64, period: f64, elapsed: bool) -> f64 {
    if elapsed && last > 0. {
        min(now - last, interval + 0.1)
    } else if interval > 0. {
        interval
    } else if elapsed && vsync > 0. {
        vsync
    } else {
        period
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_use_a_slower_rate_if_all_links_keep_their_ticks() {
        assert_eq!(rate(&[1. / 25.], 120.), 24.);
        assert_eq!(rate(&[1. / 25.], 60.), 20.);
        assert_eq!(rate(&[1. / 60., 1. / 30.], 120.), 60.);
        assert_eq!(rate(&[1. / 60., 1. / 25.], 120.), 120.);
        for top in [24., 59.94, 60., 90., 120., 144., 240.] {
            for fps in 1..=165 {
                let intervals = [1. / f64::from(fps), 1. / f64::from(fps + 13)];
                let actual = rate(&intervals, top);
                for dt in intervals {
                    assert!(ticks(dt, actual) >= ticks(dt, top) - 1e-9);
                }
            }
        }
    }

    #[test]
    fn a_bad_link_or_an_unknown_refresh_never_stops_the_clock() {
        assert_eq!(rate(&[], 90.), 90.);
        for limit in [0., -1., f64::INFINITY, f64::NAN] {
            assert_eq!(interval(limit), 0.);
            assert_eq!(rate(&[limit, 1. / 60.], 120.), 120.);
            assert_eq!(rate(&[1. / 60.], limit), 60.);
        }
        assert_eq!(rate(&[1e20], 120.), 120. / 4096.);
        assert_eq!(rate(&[f64::MAX], 120.), 120.);
        assert_eq!(rate(&[1. / 60., 86400.], 120.), 60.);
    }

    #[test]
    fn nominal_and_elapsed_links_disagree_only_on_repeated_or_late_ticks() {
        assert!(due(0., 0., 0., true));
        assert!(!due(10., 0., 10., true));
        assert!(due(10., 0., 10., false));
        assert!(!due(1., 0.01, 1.008, true));
        assert!(due(1., 0.01, 1.0091, true));
        assert_eq!(duration(0., 0., 2., 0.015, 0.02, true), 0.015);
        assert_eq!(duration(0., 0., 2., 0., 0.02, true), 0.02);
        assert_eq!(duration(0., 0., 2., 0.015, 0.02, false), 0.02);
        assert_eq!(duration(1., 0.05, 3., 0.015, 0.02, false), 0.05);
        assert_eq!(duration(1., 0.05, 3., 0.015, 0.02, true), 0.05 + 0.1);
        assert_eq!(duration(1., 0.05, 1.125, 0.015, 0.02, true), 0.125);
    }

    #[test]
    fn a_recent_frame_supplies_model_time() {
        assert_eq!(model_time(2., 2.125), 2.125);
        assert_eq!(model_time(2., 1.75), 2.);
        assert_eq!(model_time(0.1, 0.), 0.1);
    }
}
