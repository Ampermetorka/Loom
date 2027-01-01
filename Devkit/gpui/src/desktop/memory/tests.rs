use super::*;
use rustix::{
    io::{FdFlags, fcntl_getfd},
    net::{SendFlags, send},
};
use std::{
    cell::RefCell,
    collections::HashMap,
    net::{TcpListener, TcpStream},
    sync::{Arc, mpsc},
    thread::JoinHandle,
};

const EXAMPLES: &str = include_str!("examples.txt");
const SHORT: Duration = Duration::from_millis(20);
const LONG: Duration = Duration::from_secs(5);

fn unescaped(text: &str) -> Vec<u8> {
    let (mut bytes, mut found) = (text.bytes(), Vec::new());
    while let Some(byte) = bytes.next() {
        found.push(match (byte, (byte == b'\\').then(|| bytes.next()).flatten()) {
            (_, Some(b'n')) => b'\n',
            (_, Some(b'x')) => {
                let digits = [bytes.next().unwrap(), bytes.next().unwrap()];
                u8::from_str_radix(std::str::from_utf8(&digits).unwrap(), 16).unwrap()
            }
            (byte, _) => byte,
        });
    }
    found
}

fn replay(name: &str) {
    let title = format!("[{name}]");
    let lines = EXAMPLES.lines().skip_while(|line| *line != title).skip(1).take_while(|line| !line.starts_with('['));
    let (mut watch, mut files) = (Watch::new(false, LONG), HashMap::new());
    let (mut warned, mut paths, mut step) = (None, None, 0);
    for line in lines {
        if line.is_empty() {
            (watch, files) = (Watch::new(false, LONG), HashMap::new());
        } else if let Some(value) = line.strip_prefix("portal ") {
            warned = Some(value.parse().unwrap());
        } else if let Some(expected) = line.strip_prefix("reads ") {
            paths = Some(expected);
        } else if let Some(answer) = line.strip_prefix("-> ") {
            let reads = RefCell::new(Vec::new());
            let levels = match warned.take() {
                Some(value) => warning(value).map_or_else(Vec::new, |level| vec![level, Level::Calm]),
                None => Vec::from_iter(watch.read(|path| {
                    reads.borrow_mut().push(path.to_owned());
                    files.get(path).cloned()
                })),
            };
            let mut words: Vec<&str> = levels.iter().map(|level| ["calm", "warning", "critical"][*level as usize]).collect();
            if words.is_empty() {
                words.push("nothing");
            }
            step += 1;
            let slow = if watch.due.is_some() { "again" } else { "quiet" };
            assert_eq!(format!("{}, {slow}", words.join(" ")), answer, "step {step} of {name}");
            if let Some(expected) = paths.take() {
                let mut reads = reads.into_inner();
                reads.retain(|path| !path.starts_with("/proc/"));
                reads.sort();
                assert_eq!(reads.join(" | "), expected, "step {step} of {name}");
            }
        } else if let Some(path) = line.strip_suffix(" gone") {
            files.remove(path);
        } else if let Some(path) = line.strip_suffix(" empty") {
            files.insert(path.to_owned(), Vec::new());
        } else {
            let (path, text) = line.split_once(" = ").unwrap();
            files.insert(String::from_utf8(unescaped(path)).unwrap(), unescaped(text));
        }
    }
    assert!(step > 0, "{name}");
}

macro_rules! examples {
    ($($name:ident)*) => {
        $(
            #[test]
            fn $name() {
                replay(stringify!($name));
            }
        )*

        #[test]
        fn every_example_is_replayed() {
            let names: Vec<&str> = EXAMPLES.lines().filter_map(|line| line.strip_prefix('[')?.strip_suffix(']')).collect();
            assert_eq!(names, [$(stringify!($name)),*]);
        }
    };
}

examples! {
    stalls_have_a_level
    the_worse_of_the_system_and_the_app_counts
    a_stall_of_another_program_does_not_count_while_half_of_the_memory_is_available
    the_limit_of_the_app_counts_even_when_the_system_has_memory
    local_limit_events_without_stall_files
    shared_limits_above_the_app_without_stall_files
    a_shared_limit_is_visible_in_either_mount_order
    stalls_and_events_of_the_app_can_use_different_mounts
    equal_mount_roots_share_one_counter_history
    only_local_events_through_the_visible_mount_root_count
    the_legacy_memory_controller_without_stalls
    legacy_counters_follow_the_group_across_mounts
    legacy_files_can_use_different_mounts
    legacy_counters_skip_invalid_readings_and_duplicate_paths
    another_legacy_group_or_hierarchy_at_the_same_mount_starts_new_counters
    unified_stalls_count_beside_unchanged_legacy_counters
    a_legacy_group_out_of_memory_counts_from_the_first_reading
    another_group_starts_new_counters_and_stronger_stalls_win
    an_unreadable_amount_of_memory_does_not_hide_a_stall
    malformed_stalls_change_nothing
    half_a_line_and_unusual_spacing_are_read_as_far_as_they_go
    a_malformed_file_does_not_end_a_shortage
    the_root_group_holds_the_stalls_of_every_program
    the_group_of_the_app_is_found_only_inside_the_control_groups
    the_path_of_a_mount_is_unescaped
    a_mount_that_does_not_fit_is_left_out
    counters_of_any_size_are_compared
    a_warning_of_the_portal_has_a_level
    the_portal_and_the_files_can_report_the_same_shortage
}

fn stall(share: &str) -> Vec<u8> {
    format!("some avg10={share} avg60=0.00 avg300=0.00 total=1\n").into_bytes()
}

struct Desk {
    calls: Option<UnixStream>,
    share: Arc<Mutex<&'static str>>,
    levels: mpsc::Receiver<Level>,
    work: JoinHandle<()>,
}

impl Desk {
    fn new(trigger: Option<OwnedFd>, share: &'static str) -> Self {
        let (calls, heard) = UnixStream::pair().unwrap();
        let (tell, levels) = mpsc::channel();
        let share = Arc::new(Mutex::new(share));
        let current = share.clone();
        let read = move |path: &str| (path == "/proc/pressure/memory").then(|| stall(*current.lock().unwrap()));
        let watch = Watch::new(trigger.is_none(), SHORT);
        let work = thread::spawn(move || watch.follow(heard, trigger, read, |level| tell.send(level).unwrap()));
        Self { calls: Some(calls), share, levels, work }
    }

    fn set(&self, share: &'static str) {
        *self.share.lock().unwrap() = share;
    }

    fn call(&mut self) {
        self.calls.as_mut().unwrap().write_all(&[0]).unwrap();
    }

    fn level(&self) -> Level {
        self.levels.recv_timeout(LONG).unwrap()
    }

    fn is_quiet(&self) -> bool {
        self.levels.recv_timeout(SHORT * 5).is_err()
    }

    fn stop(mut self) {
        self.calls.take();
        self.work.join().unwrap();
    }
}

fn stalls_of_a_test() -> (TcpStream, OwnedFd) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let kernel = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    (kernel, listener.accept().unwrap().0.into())
}

#[test]
fn a_stall_reads_the_files_and_the_pause_only_runs_while_memory_is_short() {
    let (kernel, trigger) = stalls_of_a_test();
    let mut desk = Desk::new(Some(trigger), "20.00");
    assert_eq!([desk.level(), desk.level(), desk.level()], [Level::Warning; 3]);
    desk.set("0.00");
    while desk.level() != Level::Calm {}
    assert!(desk.is_quiet());
    desk.set("20.00");
    assert!(desk.is_quiet());
    send(&kernel, &[1], SendFlags::OOB).unwrap();
    assert_eq!(desk.level(), Level::Warning);
    desk.call();
    desk.stop();
}

#[test]
fn without_a_trigger_the_files_are_read_after_every_pause() {
    let desk = Desk::new(None, "0.00");
    assert_eq!([desk.level(), desk.level(), desk.level()], [Level::Calm; 3]);
    desk.set("20.00");
    while desk.level() != Level::Warning {}
    desk.stop();
}

#[test]
fn another_observer_has_the_files_read_at_once() {
    let (_kernel, trigger) = stalls_of_a_test();
    let mut desk = Desk::new(Some(trigger), "0.00");
    assert_eq!(desk.level(), Level::Calm);
    assert!(desk.is_quiet());
    desk.call();
    assert_eq!(desk.level(), Level::Calm);
    assert!(desk.is_quiet());
    desk.stop();
}

#[test]
fn a_trigger_that_ends_leaves_the_watch_to_its_calls() {
    let (kernel, trigger) = stalls_of_a_test();
    let mut desk = Desk::new(Some(trigger), "0.00");
    assert_eq!(desk.level(), Level::Calm);
    drop(kernel);
    assert!(desk.is_quiet());
    desk.call();
    assert_eq!(desk.level(), Level::Calm);
    desk.stop();
}

#[test]
fn a_stopped_watch_reads_nothing_more_and_ends() {
    let desk = Desk::new(None, "20.00");
    assert_eq!(desk.level(), Level::Warning);
    let Desk { calls, levels, work, .. } = desk;
    drop(calls);
    work.join().unwrap();
    assert!(levels.iter().all(|level| level == Level::Warning));
}

#[test]
fn a_trigger_is_refused_quietly_and_is_not_inherited() {
    assert!(trigger("/nonexistent/memory.pressure").is_none());
    assert!(trigger("/proc/self/status").is_none());
    if let Some(trigger) = stalls() {
        assert!(fcntl_getfd(&trigger).unwrap().contains(FdFlags::CLOEXEC));
    }
}

#[test]
fn the_files_of_this_computer_are_readable() {
    assert!(Watch::new(false, LONG).read(|path| fs::read(path).ok()).is_some());
}
