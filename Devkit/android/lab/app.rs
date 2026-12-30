include!("meter.rs");

use super::{frame_log, window};
use gpui::{PlatformInput, TouchEvent, TouchId, TouchPhase, point, px};
use gpui_platform::LabInput;
use std::collections::VecDeque;

const NAMES: [&str; 7] = ["app-rest", "app-list", "app-chat", "app-menu", "app-modal", "app-settings", "app-tabs"];
const ROW: &str = "cp";
const CHATS: &str = "tabs.title.Chats";
const CONTACTS: &str = "tabs.title.Contacts";
const SETTINGS: &str = "tabs.title.Settings";

thread_local! {
    static RUN: RefCell<Option<Run>> = const { RefCell::new(None) };
    static SCREEN: RefCell<Screen> = RefCell::default();
    static COUNTS: RefCell<[u64; frame_log::SOURCES]> = const { RefCell::new([0; frame_log::SOURCES]) };
    static REASONS: RefCell<std::collections::BTreeMap<String, [u64; 3]>> = RefCell::default();
}

pub fn count(code: usize) {
    COUNTS.with_borrow_mut(|counts| counts[code] += 1);
}

pub fn reasons(why: &[frame_log::Why], retry: Option<bool>) {
    if METER.with_borrow(|meter| meter.start.is_some()) {
        let code = if why.is_empty() { "-".to_string() } else { frame_log::codes(why) };
        REASONS.with_borrow_mut(|all| all.entry(code).or_default()[retry.map_or(0, |retry| 1 + retry as usize)] += 1);
    }
}

pub fn swift(w: f32, h: f32) -> Timing {
    SCREEN.with_borrow_mut(|screen| {
        screen.size = [w, h];
        screen.pages.clear();
        screen.used = 0;
    });
    measure(SWIFT)
}

pub fn stage() -> Timing {
    measure(PREPARE)
}

pub fn child(name: &str, handle: u64) {
    let Some((parent, slot)) = name.strip_prefix('\u{1f}').and_then(|key| key.split_once(':')) else { return };
    let Ok(parent) = parent.parse() else { return };
    SCREEN.with_borrow_mut(|screen| {
        let i = screen.used;
        if i == screen.children.len() {
            screen.children.push((0, String::new(), 0));
        }
        let entry = &mut screen.children[i];
        if entry.1 != slot {
            slot.clone_into(&mut entry.1);
        }
        entry.0 = parent;
        entry.2 = handle;
        screen.used += 1;
    });
}

pub fn refilling() -> Timing { measure(RECORD) }

pub fn placed(handle: u64, x: f32, y: f32, zoom: f32, opacity: f64) -> Timing {
    if opacity > 0. {
        SCREEN.with_borrow_mut(|screen| screen.pages.push((handle, x, y, zoom)));
    }
    measure(RECORD)
}

#[derive(Default)]
struct Screen {
    size: [f32; 2],
    pages: Vec<(u64, f32, f32, f32)>,
    children: Vec<(u64, String, u64)>,
    used: usize,
}

#[derive(Default)]
struct Targets {
    size: [f32; 2],
    elements: Vec<(String, [f32; 4])>,
}

impl Targets {
    fn read() -> Self {
        SCREEN.with_borrow(|screen| {
            let [width, height] = screen.size;
            let mut elements = Vec::new();
            let mut pending = screen.pages.clone();
            let mut seen = Vec::new();
            while let Some((handle, x, y, zoom)) = pending.pop() {
                if seen.contains(&handle) {
                    continue;
                }
                seen.push(handle);
                let child = |name: &str| {
                    screen.children[..screen.used]
                        .iter()
                        .find(|(parent, slot, _)| *parent == handle && slot == name)
                        .map(|entry| entry.2)
                };
                let Some(targets) = loom_bridge::lab_targets(handle, child) else { continue };
                for (name, [left, top, w, h], nested) in targets {
                    let (l, t) = ((x + left * zoom).max(0.), (y + top * zoom).max(0.));
                    let (r, b) = ((x + (left + w) * zoom).min(width), (y + (top + h) * zoom).min(height));
                    if r > l && b > t {
                        if let Some(child) = nested {
                            pending.push((child, x + left * zoom, y + top * zoom, zoom));
                        } else {
                            elements.push((name, [l, t, r, b]));
                        }
                    }
                }
            }
            Self { size: screen.size, elements }
        })
    }

    fn find(&self, prefix: &str) -> Option<&(String, [f32; 4])> {
        self.elements
            .iter()
            .rev()
            .find(|(id, _)| id == prefix || ((prefix == ROW || prefix.ends_with('.')) && id.starts_with(prefix)))
    }

    fn ids(&self) -> Vec<&str> {
        self.elements.iter().map(|(s, _)| s.as_str()).take(180).collect()
    }

    fn rows(&self) -> Vec<&(String, [f32; 4])> {
        let mut rows = self
            .elements
            .iter()
            .filter(|(name, [_, t, _, b])| name.starts_with(ROW) && b - t > 35. && *t > 35. && *b < self.size[1] - 45.)
            .collect::<Vec<_>>();
        rows.sort_by(|a, b| a.1[1].total_cmp(&b.1[1]));
        rows
    }

    fn contact_form(&self) -> bool {
        ["firstName", "lastName", "nameIcon", "phoneIcon"].iter().any(|id| self.find(id).is_some())
    }
}

enum Action {
    Begin,
    Wait(u64),
    Tap(&'static str, u64),
    Fling(bool),
    Finger(TouchPhase, f32, f32, u64),
    Back,
    Check(&'static str),
    AwaitClose(u8),
    Finish,
}

struct Run {
    files: PathBuf,
    queue: VecDeque<&'static str>,
    actions: VecDeque<Action>,
    result: Value,
    trace: Vec<Value>,
    rate: f64,
    thermal: Option<f64>,
    ready_by: Instant,
    error: Option<String>,
    initial: Targets,
    started: Option<Duration>,
    offset: Option<f64>,
}

impl Run {
    fn plan(&mut self, name: &str) {
        use Action::*;
        self.actions = match name {
            "app-rest" => vec![Begin, Wait(15_000)],
            "app-list" => vec![Begin, Fling(false), Wait(1400)],
            "app-chat" => vec![
                Begin,
                Tap("cp7780000.7780000.", 65),
                Wait(560),
                Fling(true),
                Wait(750),
                Back,
                Wait(480),
                Check(ROW),
            ],
            "app-menu" => vec![Begin, Tap("header-compose", 65), Wait(380), Check("menu"), Back, Wait(350), Check(ROW)],
            "app-modal" => vec![
                Begin,
                Tap(CONTACTS, 65),
                Wait(510),
                Check("contacts"),
                Tap("header-contacts", 65),
                Wait(400),
                Tap("menu.0", 65),
                Wait(650),
                Check("modal"),
                Back,
                Wait(450),
                AwaitClose(18),
                Tap(CHATS, 65),
                Wait(560),
                Check(ROW),
            ],
            "app-settings" => {
                vec![Begin, Tap(SETTINGS, 65), Wait(510), Check("settings"), Tap(CHATS, 65), Wait(480), Check(ROW)]
            }
            "app-tabs" => vec![
                Begin,
                Tap(CONTACTS, 65),
                Wait(410),
                Check("contacts"),
                Tap(SETTINGS, 65),
                Wait(410),
                Check("settings"),
                Tap(CHATS, 65),
                Wait(440),
                Check(ROW),
            ],
            _ => unreachable!(),
        }
        .into();
        self.actions.push_back(Finish);
    }

    fn begin(&mut self) {
        let info = gpui_platform::lab_environment().unwrap_or_default();
        let mut values = info.split_whitespace().filter_map(|s| s.parse::<f64>().ok());
        self.rate = values.next().filter(|v| *v > 0.).unwrap_or_else(|| 1. / window::loom_host_refresh().max(0.001));
        self.thermal = values.next().filter(|v| v.is_finite());
        self.offset = window::lab_offset();
        self.started = Some(thread_time());
        COUNTS.replace([0; frame_log::SOURCES]);
        REASONS.take();
        METER.with_borrow_mut(Meter::begin);
    }

    fn finish(&mut self, name: &str) -> io::Result<()> {
        let idle = name == "app-rest";
        let elapsed_cpu = self.started.take().map(|start| milliseconds(thread_time().saturating_sub(start)));
        let mut counts = COUNTS.replace([0; frame_log::SOURCES]);
        let mut stats = METER.with_borrow_mut(|meter| {
            counts[1] = meter.times.len() as u64;
            let mut data = meter.finish(self.rate, false);
            if idle {
                let overrun: usize =
                    meter.times.iter().map(|s| (s.wall.iter().sum::<f64>() * self.rate / 1000.).floor() as usize).sum();
                data["missed"] = json!(overrun.min(data["missed"].as_u64().unwrap() as usize));
            }
            let mut accounted = 0.;
            for (key, stages) in [
                ("page_step", &[LAYOUT][..]),
                ("swift_frame", &[SWIFT][..]),
                ("draw", &[RENDER, ENCODE, STAGING, POLL][..]),
                ("submit_work", &[FINISH, QUEUE, PRESENT][..]),
                ("waiting", &[ACQUIRE][..]),
                ("record", &[RECORD][..]),
                ("prepare_other", &[PREPARE][..]),
                ("other", &[FRAME][..]),
            ] {
                let samples: Vec<f64> = meter.times.iter().map(|s| stages.iter().map(|&i| s.cpu[i]).sum()).collect();
                let total: f64 = samples.iter().sum();
                accounted += total;
                data["cpu_totals_ms"][key] = json!(total);
                data["cpu_ms"][key] = percentiles(samples);
            }
            data["cpu_totals_ms"]["outside_frames"] = json!(elapsed_cpu.map(|cpu| (cpu - accounted).max(0.)));
            data["cpu_ms"]["swift_inclusive"] = percentiles(meter.times.iter().map(|s| s.swift_cpu).collect());
            data["ms"]["swift_inclusive"] = percentiles(meter.times.iter().map(|s| s.swift_wall).collect());
            let called = meter.times.iter().filter(|s| s.swift_wall > 0.);
            data["cpu_ms"]["when_swift_ran"] = percentiles(called.clone().map(|s| s.swift_cpu).collect());
            data["ms"]["when_swift_ran"] = percentiles(called.map(|s| s.swift_wall).collect());
            data["ms"]["off_cpu"] = percentiles(
                meter.times.iter().map(|s| (s.wall.iter().sum::<f64>() - s.cpu.iter().sum::<f64>()).max(0.)).collect(),
            );
            data
        });
        let secs = stats["elapsed_ms"].as_f64().unwrap() / 1000.;
        stats["counts"]["particle_steps"] = json!(counts[115]);
        stats["reasons"] = json!({});
        for (code, [turns, swift, retries]) in REASONS.take() {
            stats["reasons"][code] = json!({"turns": turns, "swift": swift + retries, "retries": retries});
        }
        stats["cpu_total_ms"] = json!(elapsed_cpu);
        stats["thermal_headroom"] = json!(self.thermal);
        stats["cpu_khz"] = json!(cpu());
        stats["memory"] = memory();
        let mut pages = loom_bridge::lab_page_storage();
        if let Some(rows) = super::window::lab_rows() {
            pages.extend(rows);
        }
        stats["memory"]["page_storage"] = json!(pages);
        stats["viewport"] = json!(self.initial.size);
        stats["fps"] = json!(counts[1] as f64 / secs);
        let normalize = if idle { "per_second" } else { "per_100_frames" };
        let factor = if idle {
            1. / secs
        } else if counts[1] > 0 {
            100. / counts[1] as f64
        } else {
            f64::NAN
        };
        for (i, key) in [(2, "swift_frames"), (3, "stagings"), (4, "placements")] {
            stats["counts"][key] = json!(counts[i]);
            stats[normalize][key] = json!(counts[i] as f64 * factor);
        }
        for (i, n) in counts.into_iter().enumerate().skip(1) {
            if i <= 19 || n > 0 {
                stats["codes"][i.to_string()] = json!(n);
            }
        }
        if !idle && counts[1] == 0 {
            self.error.get_or_insert("no frames presented".into());
        }
        if name == "app-chat" && counts[frame_log::Why::Scroll as usize] == 0 {
            self.error.get_or_insert("no chat scroll request".into());
        }
        stats["error"] = json!(self.error.take());
        stats["input"] = json!(self.trace);
        self.trace.clear();
        let visible = Targets::read();
        if name == "app-list" {
            let distance = self.offset.zip(window::lab_offset()).map(|(start, end)| (end - start).abs());
            stats["initial_rows"] = json!(self.initial.rows().iter().map(|row| &row.0).collect::<Vec<_>>());
            stats["scroll_points"] = json!(distance);
            if !distance.is_some_and(|d| d > 100.) && visible.rows() == self.initial.rows() && stats["error"].is_null()
            {
                stats["error"] = json!("chat list did not scroll");
            }
        }
        for (key, prefix) in [
            ("typing", "chatlist-activity:"),
            ("avatars", "avatar-"),
            ("stories", "ring-"),
            ("online", "folder-drag-mark-online-"),
        ] {
            stats["start_content"][key] =
                json!(self.initial.elements.iter().filter(|(name, _)| name.starts_with(prefix)).count());
        }
        stats["rows"] = json!(visible.rows().iter().map(|row| &row.0).collect::<Vec<_>>());
        if stats["error"] != Value::Null || self.result["ids"].is_null() {
            stats["visible"] = json!(visible.ids());
            if self.result["ids"].is_null() {
                self.result["ids"] = json!(self.initial.ids());
            }
        }
        log::info!("{name} {stats}");
        let scenes = &mut self.result["scenes"];
        if scenes[name].is_null() {
            scenes[name] = json!([]);
        }
        scenes[name].as_array_mut().unwrap().push(stats);
        self.queue.pop_front();
        self.ready_by = Instant::now() + Duration::from_secs(4);
        if self.queue.is_empty() {
            self.result["done"] = json!(true);
            let temp = self.files.join("result.tmp");
            fs::write(&temp, self.result.to_string())?;
            fs::rename(temp, self.files.join("result.json"))?;
        }
        Ok(())
    }

    fn gesture(&mut self, start: [f32; 2], end: [f32; 2], steps: u32, hold: u64) {
        let [x, y] = start;
        self.actions.push_front(Action::Finger(TouchPhase::Ended, end[0], end[1], 0));
        for i in (1..=steps).rev() {
            let part = i as f32 / steps as f32;
            self.actions.push_front(Action::Finger(
                TouchPhase::Moved,
                x + part * (end[0] - x),
                y + part * (end[1] - y),
                14,
            ));
        }
        self.actions.push_front(Action::Finger(TouchPhase::Started, x, y, hold));
    }

    fn tick(&mut self) -> anyhow::Result<(Option<Duration>, Option<LabInput>)> {
        let Some(&name) = self.queue.front() else { return Ok((None, None)) };
        if self.actions.is_empty() {
            self.initial = Targets::read();
            if self.initial.rows().is_empty() {
                if Instant::now() < self.ready_by {
                    return Ok((Some(Duration::from_millis(220)), None));
                }
                self.error = Some("chat list did not appear".into());
                self.begin();
                self.actions.push_back(Action::Finish);
            } else {
                self.plan(name);
                return Ok((Some(Duration::from_millis(if self.result["trial"].is_string() { 220 } else { 520 })), None));
            }
        }
        loop {
            let mut event = None;
            let wait = match self.actions.pop_front().unwrap() {
                Action::Begin => {
                    self.initial = Targets::read();
                    self.begin();
                    continue;
                }
                Action::Wait(delay) => delay,
                Action::Finger(phase, x, y, delay) => {
                    event = Some(LabInput::Input(PlatformInput::Touch(TouchEvent {
                        id: TouchId(0),
                        phase,
                        position: point(px(x), px(y)),
                        predicted_position: None,
                        force: None,
                        timestamp: Some(Instant::now()),
                    })));
                    delay
                }
                Action::Tap(id, hold) => {
                    let next = (!self.trace.is_empty()).then(Targets::read);
                    let targets = next.as_ref().unwrap_or(&self.initial);
                    if id == "menu.0" && targets.contact_form() {
                        continue;
                    }
                    let Some((name, [l, t, r, b])) = targets.find(id) else { anyhow::bail!("missing {id}") };
                    let at = [(l + r) / 2., (t + b) / 2.];
                    self.trace.push(json!(name));
                    self.gesture(at, at, 0, hold);
                    continue;
                }
                Action::Fling(chat) => {
                    let visible = chat.then(Targets::read);
                    let targets = visible.as_ref().unwrap_or(&self.initial);
                    let (x, start, end) = if chat {
                        let (_, [l, t, r, b]) = targets
                            .find("history.rows")
                            .or_else(|| targets.find("history"))
                            .ok_or_else(|| anyhow::anyhow!("missing chat history"))?;
                        ((l + r) / 2., t + (b - t) * 0.2, b - (b - t) * 0.2)
                    } else {
                        let rows = targets.rows();
                        anyhow::ensure!(rows.len() >= 3, "not enough rows");
                        let [l, _, r, b] = rows.last().unwrap().1;
                        ((l + r) / 2., b - 15., rows[0].1[1] + 15.)
                    };
                    self.trace.push(json!(if chat { "history" } else { "list" }));
                    self.gesture([x, start], [x, end], 6, 14);
                    continue;
                }
                Action::Back => {
                    self.trace.push(json!("back"));
                    event = Some(LabInput::Back);
                    0
                }
                Action::AwaitClose(remaining) => {
                    let targets = Targets::read();
                    if targets.find("modal.root").is_some() || targets.contact_form() {
                        anyhow::ensure!(remaining > 0, "contact dialog did not close");
                        self.actions.push_front(Action::AwaitClose(remaining - 1));
                        100
                    } else {
                        self.trace.push(json!("closed"));
                        140
                    }
                }
                Action::Check(id) => {
                    let targets = Targets::read();
                    if id == ROW {
                        anyhow::ensure!(targets.find(ROW).is_some(), "back did not return to chats");
                    } else {
                        let added = targets
                            .ids()
                            .into_iter()
                            .filter(|id| self.initial.find(id).is_none())
                            .take(30)
                            .collect::<Vec<_>>();
                        self.trace.push(json!({id: added}));
                        let appeared = match id {
                            "menu" => targets.find("menu.0").is_some(),
                            "settings" => targets.find("account-edit").is_some(),
                            "contacts" => targets.find(ROW).is_none() && !added.is_empty(),
                            "modal" => targets.contact_form() && targets.find("modal.root").is_some(),
                            _ => !added.is_empty(),
                        };
                        if !appeared {
                            self.error = Some(format!("{id} did not appear"));
                        }
                    }
                    continue;
                }
                Action::Finish => {
                    self.finish(name)?;
                    170
                }
            };
            return Ok((Some(Duration::from_millis(wait)), event));
        }
    }
}

fn tick() -> (Option<Duration>, Option<LabInput>) {
    RUN.with_borrow_mut(|slot| {
        let run = slot.as_mut().unwrap();
        match run.tick() {
            Ok(result) => result,
            Err(err) => {
                log::error!("lab: {err}");
                if run.started.is_none() {
                    return (None, None);
                }
                run.error = Some(err.to_string());
                run.actions = [Action::Finish].into();
                (Some(Duration::ZERO), None)
            }
        }
    })
}

pub fn install() -> anyhow::Result<()> {
    let files = gpui_platform::app().internal_data_path().ok_or_else(|| anyhow::anyhow!("no files"))?;
    let input = fs::read_to_string(files.join("scene"))?;
    let mut queue = VecDeque::new();
    for word in input.split(|c: char| c.is_whitespace() || c == ',') {
        for name in NAMES {
            if (word == "all" || word == name) && !queue.contains(&name) {
                queue.extend(std::iter::repeat_n(name, if trial(&input).is_some() { 1 } else { 3 }));
            }
        }
    }
    anyhow::ensure!(!queue.is_empty(), "no app scenes requested");
    queue.make_contiguous().sort_by_key(|name| *name == "app-list");
    RUN.set(Some(Run {
        files,
        queue,
        rate: 0.,
        thermal: None,
        started: None,
        offset: None,
        error: None,
        result: json!({"trial": trial(&input), "variant": option_env!("LAB_VARIANT").unwrap_or("app"), "scenes": {}}),
        actions: VecDeque::new(),
        trace: Vec::new(),
        initial: Targets::default(),
        ready_by: Instant::now() + Duration::from_secs(20),
    }));
    loom_bridge::LAB_LAYOUT.set(Some(|enter| {
        METER.with_borrow_mut(|meter| {
            if enter {
                meter.enter(LAYOUT);
            } else {
                meter.leave();
            }
        })
    }));
    gpui::observe_frame_stages(Some(observe));
    gpui_platform::observe_frames(Some(frame_log::source));
    gpui_platform::LAB_DRIVER.set(Some(tick));
    Ok(())
}
