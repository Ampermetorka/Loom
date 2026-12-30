use super::{Instant, Duration, Value, json, STAGES, METER, Targets, gpu, milliseconds, strokes, thread_time};
use std::{cell::RefCell, collections::BTreeMap};

pub const FIRST_CHAT: &str = "cp8597704993.8597704993.";

#[derive(Default)]
struct Gap {
    at: f64,
    wall: f64,
    cpu: f64,
    sources: BTreeMap<usize, usize>,
    swift: Vec<u32>,
    work: BTreeMap<&'static str, (usize, f64, f64, f64)>,
}

struct Flight {
    start: Instant,
    present: (Instant, Duration),
    operation: Option<(Instant, Duration)>,
    frames: Vec<Gap>,
    current: Gap,
    first: BTreeMap<u32, usize>,
    visited: Vec<Vec<String>>,
}

thread_local! {
    static FLIGHT: RefCell<Option<Flight>> = const { RefCell::new(None) };
}

pub fn begin() {
    let start = Instant::now();
    FLIGHT.replace(Some(Flight {
        start, present: (start, thread_time()), operation: None, frames: Vec::new(),
        current: Gap::default(), first: BTreeMap::new(), visited: Vec::new(),
    }));
    let _ = gpu::STEP.set(step);
}

fn step(label: &str, entering: bool) {
    let kind = match label {
        "main.poll" => "android_poll",
        "main.task" => "runnable",
        "main.receive" => "input",
        "main.update" => "window",
        _ => return,
    };
    FLIGHT.with_borrow_mut(|slot| {
        let Some(f) = slot else { return };
        let now = Instant::now();
        let cpu = thread_time();
        if entering {
            f.operation = Some((now, cpu));
        } else if let Some((start, used)) = f.operation.take() {
            let elapsed = milliseconds(now.duration_since(start));
            let entry = f.current.work.entry(kind).or_default();
            entry.0 += 1;
            entry.1 += elapsed;
            entry.2 += milliseconds(cpu.saturating_sub(used));
            entry.3 = entry.3.max(elapsed);
        }
    });
}

pub fn count(code: usize) {
    if code >= 20 {
        FLIGHT.with_borrow_mut(|slot| {
            if let Some(f) = slot { *f.current.sources.entry(code).or_default() += 1; }
        });
    }
}

pub fn reason(first: u32) {
    FLIGHT.with_borrow_mut(|slot| {
        if let Some(f) = slot {
            *f.first.entry(first).or_default() += 1;
            f.current.swift.push(first);
        }
    });
}

pub fn presented() {
    FLIGHT.with_borrow_mut(|slot| {
        let Some(f) = slot else { return };
        let now = Instant::now();
        let cpu = thread_time();
        let mut gap = std::mem::take(&mut f.current);
        gap.at = milliseconds(now - f.start);
        gap.wall = milliseconds(now - f.present.0);
        gap.cpu = milliseconds(cpu.saturating_sub(f.present.1));
        f.present = (now, cpu);
        f.frames.push(gap);
    });
}

pub(super) fn visit(targets: &Targets, chat: bool) {
    FLIGHT.with_borrow_mut(|slot| {
        let Some(f) = slot else { return };
        let ids = if chat {
            targets.elements.iter().filter_map(|(id, _)| strokes::message(id).map(|n| n.to_string())).collect()
        } else {
            targets.rows().into_iter().map(|r| r.0.clone()).collect()
        };
        f.visited.push(ids);
    });
}

pub fn finish(stats: &mut Value, chat: bool) {
    let Some(flight) = FLIGHT.take() else { return };
    let gaps: Vec<_> = flight.frames.iter().map(|g| g.wall).collect();
    let mut draws = BTreeMap::<u32, usize>::new();
    for code in flight.frames.iter().filter_map(|frame| frame.swift.first()) {
        *draws.entry(*code).or_default() += 1;
    }
    let entered = draws.values().sum::<usize>();
    stats["counts"]["swift_draws"] = json!(entered);
    stats["per_100_frames"]["swift_draws"] = json!(entered as f64 * 100. / flight.frames.len() as f64);
    stats["swift_draw_first"] = json!(draws);
    stats["swift_first"] = json!(flight.first);
    stats["checkpoints"] = json!(flight.visited);
    let changes = flight.visited.windows(2).filter(|p| p[0] != p[1]).count();
    stats["moved_strokes"] = json!(changes);
    if chat {
        let ids: Vec<_> = flight.visited.iter().flatten().filter_map(|s| s.parse::<u32>().ok()).collect();
        stats["row_key_range"] = json!([ids.iter().min(), ids.iter().max()]);
    }
    if stats["error"].is_null() && chat && !strokes::crossed(&flight.visited) {
        stats["error"] = json!("did not traverse the initial history window in both directions");
    }
    if stats["error"].is_null() && (changes < 2 || flight.visited.len() != strokes::COUNT + 1
        || flight.visited.iter().any(Vec::is_empty)
        || flight.visited[..=strokes::COUNT / 2].windows(2).all(|p| p[0] == p[1])
        || flight.visited[strokes::COUNT / 2..].windows(2).all(|p| p[0] == p[1])
        || flight.frames.len() != stats["presented"].as_u64().unwrap_or_default() as usize)
    {
        stats["error"] = json!("incomplete fling or presentation sequence");
    }
    stats["gaps"] = METER.with_borrow(|meter| {
        let mut spans = Vec::new();
        for index in strokes::longest(&gaps) {
            let gap = &flight.frames[index];
            let Some(sample) = meter.times.get(index) else { continue };
            let mut stages = json!({});
            for (i, name) in STAGES.iter().enumerate() {
                if sample.wall[i] > 0.001 {
                    stages[*name] = json!([sample.wall[i], sample.cpu[i]]);
                }
            }
            let cpu = sample.cpu.iter().sum::<f64>();
            let wall = sample.wall.iter().sum::<f64>();
            spans.push(json!({"frame": index + 1, "at_ms": gap.at, "gap_ms": gap.wall, "cpu_ms": gap.cpu,
                "off_cpu_ms": (gap.wall-gap.cpu).max(0.), "outside_frame_ms": (gap.wall-wall).max(0.),
                "outside_frame_cpu_ms": (gap.cpu-cpu).max(0.), "stages": stages,
                "other_work": gap.work, "swift": gap.swift, "sources": gap.sources}));
        }
        json!(spans)
    });
}
