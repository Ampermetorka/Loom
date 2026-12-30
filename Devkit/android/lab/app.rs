include!("meter.rs");

#[path = "startup.rs"]
pub(crate) mod startup;
#[path = "fling.rs"]
mod fling;
#[path = "strokes.rs"]
mod strokes;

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
    fling::count(code);
    COUNTS.with_borrow_mut(|counts| counts[code] += 1);
}

pub fn reasons(why: &[frame_log::Why], retry: Option<bool>, producer: Option<u32>) {
    if METER.with_borrow(|meter| meter.start.is_some()) {
        let code = if why.is_empty() { "-".to_string() } else { frame_log::codes(why) };
        if retry.is_some() { fling::reason(producer.or_else(|| why.first().map(|w| *w as u32)).unwrap_or(0)); }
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
    Fling(bool, bool),
    AwaitHistory(u8),
    Finger(TouchPhase, f32, f32, u64, Option<Instant>),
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
            "app-list" | "app-start" => vec![Begin, Fling(false, false), Wait(1400)],
            "list-fling" | "history-fling" => {
                let chat = name == "history-fling";
                let mut plan = Vec::new();
                if chat {
                    plan.extend([Wait(1200), Tap(fling::FIRST_CHAT, 65), Wait(360), AwaitHistory(60), Wait(1350)]);
                }
                plan.push(Begin);
                for i in 0..strokes::COUNT {
                    plan.extend([Fling(chat, strokes::reverse(i)), Wait(975)]);
                }
                plan
            }
            "app-chat" => vec![
                Begin,
                Tap("cp7780000.7780000.", 65),
                Wait(560),
                Fling(true, false),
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
        if name.ends_with("-fling") {
            fling::visit(&visible, name == "history-fling");
            fling::finish(&mut stats, name == "history-fling");
        }
        if matches!(name, "app-list" | "app-start") {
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
        let phase = if self.result["setup"].is_null() { 0 } else { 1 + self.result["scenes"][name].as_array().map_or(0, Vec::len) };
        if name == "app-start" {
            let launch = startup::finish(["setup", "cold", "warm", "resume"][phase], self.rate);
            let previous = if phase < 2 { &self.result["setup"]["startup"]["pid"] }
                else { &self.result["scenes"][name][phase - 2]["startup"]["pid"] };
            if launch["first_ms"].is_null() || launch["rows_ms"].is_null()
                || (1..=2).contains(&phase) && previous == &launch["pid"]
                || phase == 3 && (previous != &launch["pid"] || launch["background_ms"].is_null())
            {
                stats["error"] = json!("invalid launch lifecycle or missing presentation");
            }
            stats["startup"] = launch;
        } else {
            log::info!("{name} {stats}");
        }
        let scenes = &mut self.result["scenes"];
        if scenes[name].is_null() {
            scenes[name] = json!([]);
        }
        if name == "app-start" && phase == 0 {
            self.result["setup"] = stats;
        } else {
            scenes[name].as_array_mut().unwrap().push(stats);
        }
        self.queue.pop_front();
        if name == "app-start" && phase < 3 {
            self.result["done"] = json!(false);
            self.save()?;
            if phase < 2 {
                fs::copy(self.files.join("result.json"), self.files.join("launch.json"))?;
            } else {
                startup::reset();
            }
            self.ready_by = Instant::now() + Duration::from_secs(15);
            if gpui_platform::lab_cycle().is_none() {
                return Err(io::Error::other("lifecycle helper unavailable"));
            }
            return Ok(());
        }
        self.ready_by = Instant::now() + Duration::from_secs(4);
        if self.queue.is_empty() {
            self.result["done"] = json!(true);
            self.save()?;
        }
        Ok(())
    }

    fn save(&self) -> io::Result<()> {
        let temp = self.files.join("result.tmp");
        fs::write(&temp, self.result.to_string())?;
        fs::rename(temp, self.files.join("result.json"))
    }

    fn gesture(&mut self, start: [f32; 2], end: [f32; 2], steps: u32, hold: u64) {
        let [x, y] = start;
        let touch = (steps > 0 && self.queue.front().is_some_and(|n| n.ends_with("-fling"))).then(Instant::now);
        let at = |i: u32| touch.map(|start| start + Duration::from_millis(u64::from(i) * hold));
        self.actions.push_front(Action::Finger(TouchPhase::Ended, end[0], end[1], 0, at(steps + 1)));
        for i in (1..=steps).rev() {
            let part = i as f32 / steps as f32;
            self.actions.push_front(Action::Finger(
                TouchPhase::Moved,
                x + part * (end[0] - x),
                y + part * (end[1] - y),
                hold, at(i),
            ));
        }
        self.actions.push_front(Action::Finger(TouchPhase::Started, x, y, hold, at(0)));
    }

    fn tick(&mut self) -> anyhow::Result<(Option<Duration>, Option<LabInput>)> {
        let Some(&name) = self.queue.front() else { return Ok((None, None)) };
        if self.actions.is_empty() {
            if name == "app-start" && !startup::rows_ready() && Instant::now() < self.ready_by {
                return Ok((Some(Duration::from_millis(12)), None));
            }
            self.initial = Targets::read();
            let missing = if name == "history-fling" { self.initial.find(fling::FIRST_CHAT).is_none() } else { self.initial.rows().is_empty() };
            if missing {
                if Instant::now() < self.ready_by {
                    return Ok((Some(Duration::from_millis(220)), None));
                }
                self.error = Some("chat list did not appear".into());
                self.begin();
                self.actions.push_back(Action::Finish);
            } else {
                self.plan(name);
                return Ok((Some(Duration::from_millis(if name == "app-start" { 0 } else if self.result["trial"].is_string() { 220 } else { 520 })), None));
            }
        }
        loop {
            let mut event = None;
            let wait = match self.actions.pop_front().unwrap() {
                Action::Begin => {
                    self.initial = Targets::read();
                    self.begin();
                    if name.ends_with("-fling") { fling::begin(); }
                    continue;
                }
                Action::Wait(delay) => delay,
                Action::Finger(phase, x, y, delay, sample) => {
                    if name == "app-start" && matches!(phase, TouchPhase::Started) { startup::gesture(); }
                    event = Some(LabInput::Input(PlatformInput::Touch(TouchEvent {
                        id: TouchId(0),
                        phase,
                        position: point(px(x), px(y)),
                        predicted_position: None,
                        force: None,
                        timestamp: Some(sample.unwrap_or_else(Instant::now)),
                    })));
                    sample.map_or(delay, |at| {
                        (at + Duration::from_millis(delay)).saturating_duration_since(Instant::now()).as_millis() as u64
                    })
                }
                Action::Tap(id, hold) => {
                    let next = (name == "history-fling" || !self.trace.is_empty()).then(Targets::read);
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
                Action::AwaitHistory(left) => {
                    let current = Targets::read();
                    if current.find("history.rows").is_some() && current.elements.iter().any(|(id, _)| strokes::message(id).is_some()) {
                        continue;
                    }
                    if left == 0 {
                        self.error = Some("history rows did not appear".into());
                        self.begin();
                        self.actions = [Action::Finish].into();
                    } else {
                        self.actions.push_front(Action::AwaitHistory(left - 1));
                    }
                    100
                }
                Action::Fling(chat, reverse) => {
                    let visible = (chat || name.ends_with("-fling")).then(Targets::read);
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
                    if name.ends_with("-fling") { fling::visit(targets, chat); }
                    let (start, end) = if reverse { (end, start) } else { (start, end) };
                    self.trace.push(json!(if chat { "history" } else { "list" }));
                    self.gesture([x, start], [x, end], 6, if name.ends_with("-fling") { 10 } else { 14 });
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
                    if run.queue.is_empty() || run.actions.is_empty() {
                        return (None, None);
                    }
                    run.begin();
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
        if let Some(name) = ["history-fling", "list-fling"].into_iter().find(|s| *s == word) {
            queue.push_back(name);
        }
        for name in NAMES {
            if (word == "all" || word == name) && !queue.contains(&name) {
                queue.extend(std::iter::repeat_n(name, if trial(&input).is_some() { 1 } else { 3 }));
            }
        }
    }
    let mut result = json!({"trial": trial(&input), "variant": option_env!("LAB_VARIANT").unwrap_or("app"), "scenes": {}});
    if input == "app-start" {
        queue.push_back("app-start");
    } else if matches!(input.as_str(), "app-start,cold,cached" | "app-start,warm,cached") {
        result = serde_json::from_slice(&fs::read(files.join("launch.json"))?)?;
        anyhow::ensure!(result["setup"].is_object() && result["scenes"]["app-start"].as_array().map(Vec::len)
            == Some(usize::from(input.contains(",warm,"))), "invalid launch order");
        queue.push_back("app-start");
        if input.contains(",warm,") { queue.push_back("app-start"); }
    }
    anyhow::ensure!(queue.len() == 1 || !queue.iter().any(|s| s.ends_with("-fling")), "send each fling by itself");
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
        result,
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
    gpui::observe_frame_stages(Some(|event| { startup::observe(&event); if matches!(event, FrameStageEvent::Presented { .. }) { fling::presented(); } observe(event); }));
    gpui_platform::observe_frames(Some(frame_log::source));
    gpui_platform::LAB_DRIVER.set(Some(tick));
    Ok(())
}
