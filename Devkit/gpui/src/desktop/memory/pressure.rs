use std::collections::{HashMap, HashSet};

const STALL: f64 = 5.;

type Counters = HashMap<String, u64>;
type Read<'a> = &'a dyn Fn(&str) -> Option<Vec<u8>>;

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Calm,
    Warning,
    Critical,
}

#[derive(Clone, Copy)]
struct Stall {
    some: f64,
    full: f64,
}

impl Stall {
    fn level(self) -> Level {
        if self.full >= STALL {
            Level::Critical
        } else if self.some >= STALL {
            Level::Warning
        } else {
            Level::Calm
        }
    }
}

struct Directory {
    id: String,
    paths: Vec<String>,
}

impl Directory {
    fn first<T>(&self, read: impl Fn(&str) -> Option<T>) -> Option<T> {
        self.paths.iter().find_map(|path| read(path))
    }
}

pub struct Groups<'a> {
    pub unified: Option<&'a str>,
    legacy: Option<(&'a str, &'a str)>,
}

impl<'a> Groups<'a> {
    pub fn of(text: &'a str) -> Self {
        let (mut unified, mut legacy) = (None, None);
        for line in lines(text) {
            let mut fields = line.splitn(3, ':');
            let (Some(hierarchy), Some(controllers), Some(path)) = (fields.next(), fields.next(), fields.next()) else {
                continue;
            };
            if !path.starts_with('/') || path.split('/').any(|name| name == "..") {
                continue;
            }
            if hierarchy == "0" && controllers.is_empty() {
                unified = Some(path);
            }
            let has_memory = controllers.split(',').any(|name| name == "memory");
            if has_memory && path != "/" && hierarchy.parse::<u32>().is_ok_and(|number| number > 0) {
                legacy = Some((path, line));
            }
        }
        Self { unified, legacy }
    }
}

fn lines(text: &str) -> impl Iterator<Item = &str> {
    parts(text, '\n')
}

fn parts(text: &str, separator: char) -> impl Iterator<Item = &str> {
    text.split(separator).filter(|part| !part.is_empty())
}

fn unescaped(field: &str) -> String {
    field.replace("\\040", " ").replace("\\011", "\t").replace("\\012", "\n").replace("\\134", "\\")
}

fn directories(group: &str, mounts: &[&str], legacy: Option<&str>) -> Vec<Directory> {
    let names: Vec<&str> = parts(group, '/').collect();
    let mut points = vec![Vec::new(); names.len() + 1];
    let (kind, usual) = if legacy.is_some() { ("cgroup", "/sys/fs/cgroup/memory") } else { ("cgroup2", "/sys/fs/cgroup") };
    if mounts.is_empty() {
        points[0].push(usual.to_owned());
    }
    for mount in mounts {
        let fields: Vec<&str> = parts(mount, ' ').collect();
        let [_, _, _, root, point, _, .., "-", system, _, options] = fields[..] else {
            continue;
        };
        if system != kind || legacy.is_some() && !options.split(',').any(|option| option == "memory") {
            continue;
        }
        let root = unescaped(root);
        if root == "/" || group.strip_prefix(&root).is_some_and(|rest| rest.is_empty() || rest.starts_with('/')) {
            points[parts(&root, '/').count()].push(unescaped(point));
        }
    }
    let (mut found, mut paths, mut id) = (Vec::new(), Vec::new(), "0::".to_owned());
    for (depth, mut mounted) in points.into_iter().enumerate() {
        if let Some(name) = depth.checked_sub(1).map(|index| names[index]) {
            for path in paths.iter_mut().chain([&mut id]) {
                *path += "/";
                *path += name;
            }
        }
        mounted.sort();
        mounted.append(&mut paths);
        let mut seen = HashSet::new();
        mounted.retain(|path| seen.insert(path.clone()));
        paths = mounted;
        if !paths.is_empty() && (legacy.is_none() || depth == names.len()) {
            found.push(Directory { id: legacy.unwrap_or(&id).to_owned(), paths: paths.clone() });
        }
    }
    found
}

struct Files<'a>(Read<'a>);

impl Files<'_> {
    fn text(&self, path: &str) -> String {
        (self.0)(path).map_or_else(String::new, |bytes| String::from_utf8_lossy(&bytes).into_owned())
    }

    fn stall(&self, path: &str) -> Option<Stall> {
        let (mut some, mut full) = (None, None);
        for line in lines(&self.text(path)) {
            let mut words = parts(line, ' ');
            let (kind, share) = (words.next(), words.next().and_then(|word| word.strip_prefix("avg10=")?.parse::<f64>().ok()));
            let Some(share) = share.filter(|share| (0. ..=100.).contains(share)) else {
                continue;
            };
            match kind {
                Some("some") => some = Some(share),
                Some("full") => full = Some(share),
                _ => {}
            }
        }
        some.map(|some| Stall { some, full: full.unwrap_or(0.) })
    }

    fn pairs(&self, path: &str) -> Option<Counters> {
        let mut found = Counters::new();
        for line in lines(&self.text(path)) {
            let words: Vec<&str> = line.split_whitespace().collect();
            if let [name, count] = words[..] {
                match count.parse() {
                    Ok(count) => found.insert(name.to_owned(), count),
                    Err(_) => found.remove(name),
                };
            }
        }
        (!found.is_empty()).then_some(found)
    }

    fn legacy_counters(&self, directory: &Directory) -> Option<Counters> {
        let mut found = Counters::new();
        if let Some(count) = directory.first(|path| lines(&self.text(&format!("{path}/memory.failcnt"))).next()?.parse().ok()) {
            found.insert("failcnt".into(), count);
        }
        for path in &directory.paths {
            let Some(control) = self.pairs(&format!("{path}/memory.oom_control")) else {
                continue;
            };
            for (name, limit) in [("under_oom", 1), ("oom_kill", u64::MAX)] {
                if let Some(&count) = control.get(name).filter(|&&count| count <= limit) {
                    found.entry(name.into()).or_insert(count);
                }
            }
            if found.contains_key("under_oom") && found.contains_key("oom_kill") {
                break;
            }
        }
        (!found.is_empty()).then_some(found)
    }

    fn mostly_available(&self) -> bool {
        let (mut total, mut available) = (None, None);
        for line in lines(&self.text("/proc/meminfo")) {
            let mut words = parts(line, ' ');
            let (name, Some(amount)) = (words.next(), words.next().map(|word| word.parse::<f64>().ok())) else {
                continue;
            };
            match name {
                Some("MemTotal:") => total = amount,
                Some("MemAvailable:") => available = amount,
                _ => {}
            }
        }
        total.zip(available).is_some_and(|(total, available)| available > total / 2.)
    }
}

#[derive(Default)]
pub struct Pressure {
    counters: HashMap<String, Counters>,
}

impl Pressure {
    pub fn read(&mut self, read: Read) -> Option<Level> {
        let files = Files(read);
        let (groups, mounts) = (files.text("/proc/self/cgroup"), files.text("/proc/self/mountinfo"));
        let groups = Groups::of(&groups);
        let mounts: Vec<&str> = lines(&mounts).filter(|line| line.contains(" - cgroup")).collect();
        let unified = groups.unified.map_or_else(Vec::new, |group| directories(group, &mounts, None));
        let legacy = groups.legacy.map_or_else(Vec::new, |(group, id)| directories(group, &mounts, Some(id)));

        let own = unified.last().and_then(|directory| directory.first(|path| files.stall(&format!("{path}/memory.pressure"))));
        let system = files.stall("/proc/pressure/memory");
        let (system, app) = if groups.unified == Some("/") { ([system, own], None) } else { ([system, None], own) };
        let event = if legacy.is_empty() {
            self.event(unified, |directory| directory.first(|path| files.pairs(&format!("{path}/memory.events.local"))))
        } else {
            self.event(legacy, |directory| files.legacy_counters(directory))
        };

        let system = system.into_iter().flatten().map(Stall::level).max();
        if app.is_none() && system.is_none() && self.counters.is_empty() {
            return None;
        }
        let system = system.filter(|_| !files.mostly_available());
        [system, app.map(Stall::level), Some(event)].into_iter().flatten().max()
    }

    fn event(&mut self, directories: Vec<Directory>, count: impl Fn(&Directory) -> Option<Counters>) -> Level {
        let (mut level, mut current) = (Level::Calm, HashMap::new());
        for directory in directories {
            let Some(counters) = count(&directory) else {
                continue;
            };
            let old = self.counters.get(&directory.id);
            let grew = |name: &&str| old.and_then(|old| old.get(*name)).zip(counters.get(*name)).is_some_and(|(old, new)| new > old);
            if counters.get("under_oom") == Some(&1) || ["oom", "oom_kill"].iter().any(grew) {
                level = Level::Critical;
            } else if ["failcnt", "high", "max"].iter().any(grew) {
                level = level.max(Level::Warning);
            }
            current.insert(directory.id, counters);
        }
        self.counters = current;
        level
    }
}
