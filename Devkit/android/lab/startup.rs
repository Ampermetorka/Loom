use super::{FrameStage, FrameStageEvent, Targets, Value, gpu, json};
use rustix::time::{ClockId, clock_gettime};
use std::sync::{Mutex, atomic::{AtomicBool, Ordering}};

static ACTIVE: AtomicBool = AtomicBool::new(false);
static TRACE: Mutex<Vec<Value>> = Mutex::new(Vec::new());

#[derive(Default)]
struct Launch {
    first: Option<f64>,
    rows: Option<f64>,
    gesture: Option<f64>,
    frame: Option<(f64, f64)>,
    presented: Vec<(f64, f64, f64)>,
    awaiting: bool,
    background: bool,
    resumed: bool,
}

thread_local! {
    static STEP: std::cell::Cell<Option<(f64, f64)>> = const { std::cell::Cell::new(None) };
    static LAUNCH: std::cell::RefCell<Launch> = Default::default();
}

fn clock(id: ClockId) -> f64 {
    let time = clock_gettime(id);
    time.tv_sec as f64 * 1000. + time.tv_nsec as f64 / 1e6
}

fn stamp() -> f64 {
    clock(ClockId::Boottime)
}

pub fn begin() {
    ACTIVE.store(true, Ordering::Relaxed);
    let _ = gpu::STARTUP.set(mark);
    let _ = gpu::STEP.set(step);
    let _ = loom_bridge::LAB_OPEN.set(mark);
    mark("android_main");
}

fn step(name: &str, enter: bool) {
    if !ACTIVE.load(Ordering::Relaxed) { return; }
    let at = stamp();
    let cpu = clock(ClockId::ThreadCPUTime);
    if enter {
        STEP.set(Some((at, cpu)));
    } else if let Some((begin, start)) = STEP.take() && at - begin >= 8. {
        let event = json!({"name": name, "at": begin, "elapsed": at - begin, "thread_ms": cpu - start});
        if let Ok(mut log) = TRACE.lock() && log.len() < 1536 { log.push(event); }
    }
}

pub fn mark(name: &str) {
    if !ACTIVE.load(Ordering::Relaxed) { return; }
    let at = stamp();
    let cpu = clock(ClockId::ThreadCPUTime);
    let total = clock(ClockId::ProcessCPUTime);
    let mut event = json!({"name": name, "at": at, "thread": format!("{:?}", std::thread::current().id()),
                           "cpu_ms": cpu, "process_ms": total});
    if !name.starts_with("gpu.") && !name.starts_with("page.") {
        if let Ok(fields) = std::fs::read_to_string("/proc/self/io") {
            for line in fields.lines() {
                if let Some((k, v)) = line.split_once(':') && matches!(k, "read_bytes" | "rchar" | "write_bytes") {
                    event[k] = json!(v.trim().parse::<u64>().ok());
                }
            }
        }
    }
    if name == "Activity.Pause" {
        LAUNCH.with_borrow_mut(|p| p.background = true);
    } else if name == "Activity.Resume" {
        LAUNCH.with_borrow_mut(|p| p.resumed = p.background);
    }
    if let Ok(mut log) = TRACE.lock() && log.len() < 1536 { log.push(event); }
}

pub fn rows_ready() -> bool {
    LAUNCH.with_borrow(|p| p.rows.is_some())
}

pub fn reset() {
    LAUNCH.replace(Launch { awaiting: true, ..Default::default() });
    ACTIVE.store(true, Ordering::Relaxed);
}

pub fn gesture() {
    LAUNCH.with_borrow_mut(|p| p.gesture = Some(stamp()));
    mark("touch.begin");
}

pub fn observe(event: &FrameStageEvent<'_>) {
    if !ACTIVE.load(Ordering::Relaxed) { return; }
    LAUNCH.with_borrow_mut(|p| {
        match event {
            FrameStageEvent::Entered(FrameStage::Frame) => p.frame = Some((stamp(), clock(ClockId::ThreadCPUTime))),
            FrameStageEvent::Presented { .. } => {
                if p.awaiting && !p.resumed { return; }
                let now = stamp();
                let (begin, cpu) = p.frame.take().unwrap_or((now, clock(ClockId::ThreadCPUTime)));
                if p.presented.len() < 1024 {
                    p.presented.push((now, now - begin, clock(ClockId::ThreadCPUTime) - cpu));
                }
                if p.first.is_none() {
                    p.first = Some(now);
                    mark("frame.presented");
                }
                if p.rows.is_none() && Targets::read().rows().len() >= 3 {
                    p.rows = Some(now);
                    mark("rows.presented");
                }
            }
            _ => {}
        }
    });
}

pub fn finish(phase: &str, hz: f64) -> Value {
    mark("scroll.end");
    ACTIVE.store(false, Ordering::Relaxed);
    let fields: Vec<f64> = gpui_platform::lab_clock().unwrap_or_default().split_whitespace().filter_map(|s| s.parse().ok()).collect();
    let [process, created, created_cpu, resumed, resumed_cpu, stopped, pid] = fields.as_slice() else { return Value::Null };
    let background = phase == "resume";
    let start = if background { resumed / 1e6 } else { *process };
    let mut events = std::mem::take(&mut *TRACE.lock().unwrap());
    for e in &mut events {
        e["at"] = json!(e["at"].as_f64().unwrap() - start);
    }
    events.retain(|e| e["at"].as_f64().unwrap() >= 0.);
    let relative = |at: f64| at - start;
    LAUNCH.with_borrow(|p| {
        let frames: Vec<_> = p.presented.iter().filter(|&&(at, _, _)| at >= start).map(|&(at, ms, cpu)| (relative(at), ms, cpu)).collect();
        let budget = 1000. / hz;
        let smooth = frames.windows(5).find(|group| {
            group[0].0 >= p.gesture.map(relative).unwrap_or(f64::INFINITY)
                && group[4].0 <= p.gesture.map(relative).unwrap_or(0.) + 1000.
                && group.windows(2).all(|pair| pair[1].0 - pair[0].0 <= budget * 1.25)
        }).map(|group| group[4].0);
        json!({"phase": phase, "pid": pid, "origin_ms": start, "activity_ms": relative(created / 1e6),
               "activity_cpu_ms": created_cpu / 1e6, "resume_ms": relative(resumed / 1e6),
               "resume_cpu_ms": resumed_cpu / 1e6, "background_ms": (background && p.resumed && *stopped > 0. && stopped < resumed).then(|| (resumed - stopped) / 1e6),
               "first_ms": p.first.map(relative), "rows_ms": p.rows.map(relative), "gesture_ms": p.gesture.map(relative),
               "smooth_ms": smooth, "frames": frames, "events": events})
    })
}
