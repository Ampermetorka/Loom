use loom_motion::{ButtonLabel, Point, Size, SwipeIcon, SwipeLayout, SwipeMetrics, SwipeMotion, swipe_scene::Scene};

pub fn swipes() -> Vec<String> {
    let mut lines = Vec::new();
    for i in 0..96 {
        let size = Size { width: (260 + i) as f64, height: (60 + i % 11) as f64 };
        let icon = SwipeIcon { size: Size { width: 24., height: 24. }, offset: 0., fits: true };
        let title = |j| Size { width: (25 + j) as f64, height: 13. };
        let buttons: Vec<_> =
            (0..i % 5).map(|j| ButtonLabel { title: title(j), icon: (i % 3 != 0).then_some(icon) }).collect();
        let layout = SwipeLayout {
            metrics: SwipeMetrics::fitting(size.height, &buttons, i % 2 == 0, 14.),
            buttons,
            direction: if i % 2 == 0 { 1. } else { -1. },
            size,
            scale: if i % 3 == 0 { 1. } else { 2. },
        };
        let scene = Scene {
            layout: &layout,
            row: i & 1 == 0,
            surface: i & 2 == 0,
            strip_follows: i & 4 == 0,
            surface_follows: i & 8 == 0,
            origin: Point { x: 5., y: 7. },
        };
        let mut motion = SwipeMotion::default();
        motion.configure(layout.parameters(false));
        motion.settle(motion.parameters().open_distance(), i as f64, true, false);
        let icons = (0..layout.buttons.len()).collect::<Vec<_>>();
        let result = scene.simulate(motion, [0, 10, 600][i % 3], &icons, &vec![false; icons.len()]);
        lines.push(format!("{i} {} {}", result.steps, result.tracks.len()));
        for (step, value) in result.tracks.iter().flat_map(|track| track.keyframes()) {
            lines.push(format!("{step} {:x} {:x}", value.components[0].to_bits(), value.components[1].to_bits()));
        }
        lines.extend(result.changes.iter().map(|(step, icon, plays)| format!("{step} {icon} {}", u8::from(*plays))));
    }
    lines
}
