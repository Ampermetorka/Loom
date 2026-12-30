mod run;

use crate::border::{Number, guard, lend};
use loom_motion::{SwipeMetrics, SwipeParameters};

#[repr(C)]
#[derive(Clone, Copy)]
struct Title {
    width: f64,
    icon: u8,
}

impl Number for Title {}

control_calls! {
    fn loom_swipe_sideways(dx:f64,dy:f64) -> bool = false, loom_motion::is_sideways(dx, dy);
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
