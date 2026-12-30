#![forbid(unsafe_code)]

use loom_glass::frame_grid::FrameGrid;
use loom_glass::lens::{LensState, SegmentedLens};
use loom_glass::rect_ops;
use loom_glass::segments::{SegmentSize, SegmentedLayout};
use loom_glass::spring::{Spring, SpringValue};

const REFRESH: f64 = 0.00625;
const THREE_TITLES: [f64; 3] = [24.81298828125, 24.6796875, 35.12158203125];

#[derive(Clone, Copy)]
struct Frame {
    timestamp: f64,
    target: f64,
    refresh: f64,
}

fn recorded() -> Vec<Frame> {
    let numbers: Vec<f64> = include_str!("../../../Tests/Fixtures/display-link-160hz.json")
        .split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .filter_map(|s| s.parse().ok())
        .collect();
    numbers
        .chunks_exact(2)
        .map(|pair| Frame {
            timestamp: pair[0],
            target: pair[1],
            refresh: REFRESH,
        })
        .collect()
}

fn synthetic(start: f64, rate: f64, count: usize) -> Vec<Frame> {
    let first = (start * 24e6).round();
    (0..count)
        .map(|i| {
            let timestamp = (first + (i as f64 * 24e6 / rate).round()) * (1.0 / 24e6);
            Frame {
                timestamp,
                target: timestamp + 1.0 / rate,
                refresh: 1.0 / rate,
            }
        })
        .collect()
}

#[derive(Default)]
struct Display {
    grid: Option<FrameGrid>,
    frame_time: f64,
    host: f64,
    log: Vec<Frame>,
}

impl Display {
    fn deliver(&mut self, f: Frame) {
        self.host = f.timestamp + 0.00005;
        self.log.push(f);
        self.grid
            .get_or_insert_with(|| FrameGrid::new(f.target, f.refresh))
            .note_frame(f.target, f.timestamp, Some(f.refresh), 512);
        self.frame_time = f.target;
    }

    fn deliver_all(&mut self, frames: &[Frame]) {
        frames.iter().for_each(|&f| self.deliver(f));
    }

    fn timer_step(&mut self) {
        self.grid = None;
        self.frame_time = self.host;
    }

    fn model_time(&self) -> f64 {
        if self.frame_time > 0.0 && (self.host - self.frame_time).abs() < 0.25 {
            self.frame_time
        } else {
            self.host
        }
    }
}

struct Control(SegmentedLens);

impl Control {
    fn new() -> Self {
        let layout = SegmentedLayout::new(&THREE_TITLES, SegmentSize::ExtraLarge);
        Self(SegmentedLens::new(layout, 0))
    }

    fn middle(&self, i: usize) -> f64 {
        rect_ops::mid_x(self.0.layout().pill_frames[i])
    }

    fn receipt(&mut self, display: &Display) -> f64 {
        self.0.set_frame_grid(display.grid.clone());
        display.host
    }

    fn state(&mut self, display: &Display) -> LensState {
        self.0.set_frame_grid(display.grid.clone());
        self.0.state(display.model_time())
    }

    fn press(&mut self, display: &Display, i: usize) {
        let (time, x) = (self.receipt(display), self.middle(i));
        self.0.mouse_down(x, 18.0, time);
    }

    fn drag(&mut self, display: &Display, x: f64) {
        let time = self.receipt(display);
        self.0.mouse_dragged(x, 18.0, time);
    }

    fn release(&mut self, display: &Display, i: usize) -> Option<usize> {
        if !self.0.pressing() {
            return None;
        }
        let (time, x) = (self.receipt(display), self.middle(i));
        self.0.mouse_up(x, 18.0, time);
        Some(self.0.released_selection().unwrap_or(self.0.selected()))
    }

    fn hover(&mut self, display: &Display, i: Option<usize>) {
        let time = self.receipt(display);
        match i {
            Some(i) => {
                let x = self.middle(i);
                self.0.pointer_moved(x, time);
            }
            None => {
                self.0.pointer_exited(time);
            }
        }
    }

    fn play(
        &mut self,
        display: &mut Display,
        frames: &[Frame],
        read: impl Fn(LensState) -> f64,
    ) -> Vec<(Frame, f64)> {
        frames
            .iter()
            .map(|&f| {
                display.deliver(f);
                (f, read(self.state(display)))
            })
            .collect()
    }
}

fn steps(spring: Spring, remaining: f64) -> Option<usize> {
    let mut sample = SpringValue::new(1.0, Spring::DROP);
    sample.retarget(0.0, spring, 0.0, 0.0);
    let mut misses: Vec<(usize, f64)> = (0..400)
        .map(|n| {
            let value = sample.displacement((n as f64 + 0.5) / 300.0).abs();
            (n, (value - remaining).abs())
        })
        .collect();
    misses.sort_by(|a, b| a.1.total_cmp(&b.1));
    (misses[0].1 < 0.05 * misses[1].1).then_some(misses[0].0)
}

#[derive(Default)]
struct Tally {
    frames: usize,
    boundary: usize,
    link_matches: usize,
    boundary_target_matches: usize,
}

fn score(observed: &[(Frame, f64)], start: Frame, spring: Spring) -> Tally {
    let mut tally = Tally::default();
    for &(f, remaining) in observed {
        if !(f.target > start.target && remaining > 1e-4) {
            continue;
        }
        let link = (f.timestamp - start.timestamp) * 300.0;
        let got = steps(spring, remaining).unwrap_or_else(|| panic!("no step gives {remaining}"));
        let on_link = got == link.floor() as usize;
        let on_target = got == ((f.target - start.target) * 300.0).floor() as usize;
        let boundary = (link - link.round()).abs() < 0.001;
        tally.frames += 1;
        tally.link_matches += usize::from(on_link);
        tally.boundary += usize::from(boundary);
        tally.boundary_target_matches += usize::from(boundary && on_target);
        assert!(on_link, "{got} at +{link} steps");
    }
    assert!(tally.frames > 20);
    tally
}

fn update_frame(log: &[Frame], receipt: f64, n: usize) -> Frame {
    let vsync = log[log.len() - 1].refresh;
    let first = log
        .iter()
        .find(|f| f.timestamp >= receipt - 0.001 && f.target - f.timestamp < 1.5 * f.refresh)
        .unwrap();
    let wanted = first.target + n as f64 * vsync;
    *log.iter().find(|f| f.target > wanted - vsync / 2.0).unwrap()
}

fn under(limit: f64, observed: &[(Frame, f64)]) -> Vec<(Frame, f64)> {
    observed.iter().copied().filter(|o| o.1 < limit).collect()
}

#[test]
fn a_press_and_a_release_count_link_steps_on_every_phase() {
    let recording = recorded();
    let mut display = Display::default();
    let mut total = Tally::default();
    for phase in 0..8 {
        let mut c = Control::new();
        display.log.clear();
        let k = 6 + phase;
        display.deliver_all(&recording[0..=k]);
        display.host = recording[k].timestamp + 0.0006;
        let down = display.host;
        c.press(&display, 1);
        let lift = c.play(&mut display, &recording[k + 1..=k + 180], |s| 1.0 - s.p);
        display.host = recording[k + 180].timestamp + 0.0006;
        let up = display.host;
        assert_eq!(c.release(&display, 1), Some(1));
        let drop = c.play(&mut display, &recording[k + 181..=k + 330], |s| s.p);
        for t in [
            score(&lift, update_frame(&display.log, down, 2), Spring::MOVE),
            score(
                &under(1.0, &drop),
                update_frame(&display.log, up, 2),
                Spring::DROP,
            ),
        ] {
            total.frames += t.frames;
            total.boundary += t.boundary;
            total.link_matches += t.link_matches;
            total.boundary_target_matches += t.boundary_target_matches;
        }
    }
    assert_eq!(total.link_matches, total.frames);
    assert!(total.boundary > 40);
    assert!(total.boundary_target_matches < total.boundary);
}

#[test]
fn a_first_press_after_idle_starts_on_the_new_links_frames() {
    let recording = recorded();
    let mut display = Display::default();
    for (gap, warmup) in [(5.0, 1), (7.3, 1), (31.0, 4)] {
        let mut c = Control::new();
        display.log.clear();
        display.deliver_all(&synthetic(
            recording[0].timestamp - gap - 0.0021,
            160.0,
            12,
        ));
        display.log.clear();
        display.host = recording[0].timestamp - 0.004;
        let down = display.host;
        c.press(&display, 0);
        let lift = c.play(&mut display, &recording[warmup - 1..warmup + 150], |s| {
            1.0 - s.p
        });
        let vsync = recording[0].target;
        let start = *display
            .log
            .iter()
            .find(|f| f.target > vsync + 2.0 * REFRESH - 0.003)
            .unwrap();
        assert!(start.target > down);
        assert_eq!(c.0.press_transaction_time(), start.target);
        score(&lift, start, Spring::LIFT);
    }
}

#[test]
fn a_first_event_of_a_process_resolves_once_a_link_runs() {
    let recording = recorded();
    let layout = SegmentedLayout::new(&THREE_TITLES[..2], SegmentSize::ExtraLarge);
    let mut lens = SegmentedLens::new(layout, 0);
    lens.mouse_down(20.0, 18.0, recording[4].timestamp + 0.0006);
    let mut grid = FrameGrid::new(recording[5].target, REFRESH);
    for f in &recording[5..=40] {
        grid.note_frame(f.target, f.timestamp, Some(REFRESH), 512);
        lens.set_frame_grid(Some(grid.clone()));
        lens.state(f.target);
    }
    assert_eq!(lens.press_transaction_time(), recording[6].target);
}

#[test]
fn a_hover_after_idle_shows_on_the_first_new_frame() {
    let mut display = Display::default();
    for phase in 0..8 {
        let mut c = Control::new();
        display.log.clear();
        let before = synthetic(100.0, 160.0, 20);
        display.deliver_all(&before);
        let idle = before[19].timestamp + 1.0 + f64::from(phase) * 0.00078125;
        display.host = idle - 0.003;
        c.hover(&display, Some(0));
        let layers = |s: LensState| s.pill_layers as f64;
        let shown = c.play(&mut display, &synthetic(idle, 160.0, 6), layers);
        assert_eq!(
            shown.iter().map(|o| o.1).collect::<Vec<_>>(),
            [2.0; 6],
            "phase {phase}"
        );
        display.host = display.log[display.log.len() - 1].timestamp + 0.0006;
        c.hover(&display, None);
        let gone = c.play(&mut display, &synthetic(idle + 6.0 / 160.0, 160.0, 3), layers);
        assert_eq!(gone.last().unwrap().1, 1.0);
    }
}

fn stretches(display: &mut Display, list: &[Frame]) -> Vec<f64> {
    let mut c = Control::new();
    display.log.clear();
    display.deliver_all(&list[0..10]);
    c.press(display, 0);
    display.deliver_all(&list[10..80]);
    let mut out = Vec::new();
    for (i, &f) in list[80..].iter().enumerate() {
        if i < 20 {
            c.drag(display, 24.5 + (f.timestamp - list[80].timestamp) * 600.0);
        }
        display.deliver(f);
        out.push(c.state(display).lens_scale.width);
    }
    out
}

#[test]
fn a_drag_updates_the_stretch_once_per_delivered_frame() {
    let mut display = Display::default();
    let all = synthetic(200.0, 160.0, 120);
    let full = stretches(&mut display, &all);
    assert!(full.iter().any(|&w| w > 1.03));
    assert!(full.iter().any(|&w| w < 0.98));
    let mut thinned = all.clone();
    thinned.remove(90);
    assert_ne!(stretches(&mut display, &thinned).last(), full.last());
}

#[test]
fn a_press_under_a_throttled_link_uses_the_displays_period() {
    let recording = recorded();
    let mut display = Display::default();
    let mut c = Control::new();
    for i in (0..=9).step_by(3) {
        display.deliver(Frame {
            timestamp: recording[i].timestamp,
            target: recording[i + 2].target,
            refresh: REFRESH,
        });
    }
    assert_eq!(display.grid.as_ref().unwrap().period, REFRESH);
    display.host = recording[9].timestamp + 0.0085;
    c.press(&display, 1);
    let lift = c.play(&mut display, &recording[11..=160], |s| 1.0 - s.p);
    assert_eq!(c.0.press_transaction_time(), recording[13].target);
    score(&lift, recording[13], Spring::MOVE);
}

#[test]
fn steps_stay_on_the_link_across_a_period_change() {
    let mut display = Display::default();
    for (before, after) in [(160.0, 60.0), (60.0, 160.0), (120.0, 60.0), (60.0, 120.0)] {
        let mut c = Control::new();
        display.log.clear();
        let first = synthetic(628_300.0, before, 14);
        display.deliver_all(&first);
        display.host = first[13].timestamp + 0.0006;
        let down = display.host;
        c.press(&display, 2);
        let mut frames = synthetic(first[13].target, before, 9);
        let next = synthetic(frames[8].target + 0.0013, after, 90);
        frames.extend(next);
        let lift = c.play(&mut display, &frames, |s| 1.0 - s.p);
        assert_eq!(display.grid.as_ref().unwrap().period, 1.0 / after);
        let heard = display
            .log
            .iter()
            .find(|f| f.timestamp >= down - 0.001)
            .unwrap();
        let start = heard.target + 2.0 / before;
        let frame = *display
            .log
            .iter()
            .find(|f| (f.target - start).abs() < 1e-4)
            .unwrap();
        score(&lift, frame, Spring::MOVE);
    }
}

#[test]
fn a_skipped_start_frame_moves_the_start_to_the_next_callback() {
    let recording = recorded();
    let mut display = Display::default();
    let mut c = Control::new();
    display.deliver_all(&recording[0..=8]);
    display.host = recording[8].timestamp + 0.0006;
    c.press(&display, 1);
    let mut frames = vec![recording[9]];
    frames.extend_from_slice(&recording[13..=160]);
    let lift = c.play(&mut display, &frames, |s| 1.0 - s.p);
    assert_eq!(c.0.press_transaction_time(), recording[13].target);
    score(&lift, recording[13], Spring::MOVE);
}

#[test]
fn a_frame_lost_after_the_release_is_counted_once() {
    let recording = recorded();
    let mut display = Display::default();
    for lost in [None, Some(202)] {
        let mut c = Control::new();
        display.log.clear();
        display.deliver_all(&recording[0..=8]);
        display.host = recording[8].timestamp + 0.0006;
        c.press(&display, 0);
        c.play(&mut display, &recording[9..=200], |s| s.p);
        display.host = recording[200].timestamp + 0.0015;
        c.release(&display, 0);
        let kept: Vec<Frame> = (201..=230)
            .filter(|i| Some(*i) != lost)
            .map(|i| recording[i])
            .collect();
        let drop = c.play(&mut display, &kept, |s| s.p);
        let first = drop.iter().find(|o| o.1 < 0.995).unwrap();
        assert_eq!(first.0.target, recording[204].target, "lost {lost:?}");
    }
}

#[test]
fn a_cancel_and_an_animated_selection_start_on_frames() {
    let recording = recorded();
    let mut display = Display::default();
    let mut c = Control::new();
    display.deliver_all(&recording[0..=8]);
    display.host = recording[8].timestamp + 0.0006;
    c.press(&display, 0);
    c.play(&mut display, &recording[9..=170], |s| s.p);
    display.host = recording[170].timestamp + 0.003;
    let time = c.receipt(&display);
    c.0.cancel(time);
    let drop = c.play(&mut display, &recording[171..=300], |s| s.p);
    score(&under(1.0, &drop), recording[171], Spring::DROP);
    display.host = recording[300].timestamp + 0.003;
    let from = rect_ops::min_x(c.0.layout().pill_frames[0]);
    let to = rect_ops::min_x(c.0.layout().pill_frames[2]);
    let time = c.receipt(&display);
    let frames = c.0.latency.animated_selection_frames;
    c.0.set_selected(2, true, time, Some(frames));
    let slide = c.play(&mut display, &recording[301..=400], |s| {
        (to - rect_ops::min_x(s.rect)) / (to - from)
    });
    let moving: Vec<_> = slide
        .iter()
        .copied()
        .filter(|o| o.1 > 0.02 && o.1 < 1.0)
        .collect();
    score(&moving, recording[302], Spring::MOVE);
}

#[test]
fn a_timer_fallback_keeps_the_fixed_latencies() {
    let recording = recorded();
    let mut display = Display::default();
    let mut c = Control::new();
    display.deliver_all(&recording[0..=8]);
    display.host = recording[8].timestamp + 0.01;
    display.timer_step();
    assert!(display.grid.is_none());
    assert_eq!(display.model_time(), display.host);
    let down = display.host;
    c.press(&display, 1);
    for i in 1..=60 {
        display.host = down + f64::from(i) / 60.0;
        display.timer_step();
        c.state(&display);
    }
    assert_eq!(c.0.press_transaction_time(), down + c.0.latency.press);
    assert!((c.state(&display).p - 1.0).abs() <= 1e-3);
}

#[test]
fn a_repeated_or_earlier_target_replaces_the_history_and_it_stays_bounded() {
    let mut grid = FrameGrid::new(1.0, 0.01);
    grid.note_frame(1.03, 1.0, Some(0.01), 512);
    grid.note_frame(1.03, 1.02, Some(0.01), 512);
    assert_eq!(grid.link_times, [1.02]);
    grid.note_frame(1.02, 1.01, Some(0.01), 512);
    assert_eq!(grid.known, [1.02]);
    for i in 0..2000 {
        grid.note_frame(2.0 + f64::from(i) * 0.01, 1.99 + f64::from(i) * 0.01, Some(0.01), 512);
    }
    assert_eq!(grid.known.len(), 512);
    assert_eq!(grid.link_times.len(), 512);
}
