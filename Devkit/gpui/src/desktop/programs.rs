use super::process_usage::read;
use safer_ffi::prelude::*;
use std::{env, path::Path, sync::LazyLock};
use x11rb::{
    connection::Connection,
    errors::ReplyError,
    protocol::xproto::{Atom, AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, Window},
    rust_connection::RustConnection,
};

const FROM_THE_APP: u32 = 1;
const FROM_THE_USER: u32 = 2;
const LIST_LIMIT: u32 = 4096;
const RUNNING: &str = "RSDTtWPI";

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LoomProcess {
    started: i64,
    window: u64,
    process: u32,
}

struct Programs {
    connection: RustConnection,
    root: Window,
    active: Atom,
    stacking: Atom,
    process: Atom,
}

static PROGRAMS: LazyLock<Option<Programs>> = LazyLock::new(|| {
    let elsewhere = env::var_os("WAYLAND_DISPLAY").is_some_and(|display| !display.is_empty()) || Path::new("/.flatpak-info").exists();
    if elsewhere { None } else { Programs::connect() }
});

impl Programs {
    fn connect() -> Option<Self> {
        let (connection, index) = RustConnection::connect(None).ok()?;
        let root = connection.setup().roots.get(index)?.root;
        let atom = |name: &[u8]| Some(connection.intern_atom(false, name).ok()?.reply().ok()?.atom);
        let (active, stacking, process) = (atom(b"_NET_ACTIVE_WINDOW")?, atom(b"_NET_CLIENT_LIST_STACKING")?, atom(b"_NET_WM_PID")?);
        Some(Self { connection, root, active, stacking, process })
    }

    fn values(&self, window: Window, property: Atom, kind: AtomEnum) -> Result<Vec<u32>, ReplyError> {
        let reply = self.connection.get_property(false, window, property, kind, 0, LIST_LIMIT)?.reply()?;
        Ok(reply.value32().map(Iterator::collect).unwrap_or_default())
    }

    fn process(&self, window: Window) -> Option<i32> {
        let process = *self.values(window, self.process, AtomEnum::CARDINAL).ok()?.first()?;
        process.try_into().ok().filter(|process| *process > 0)
    }

    fn frontmost(&self) -> Option<i32> {
        let window = *self.values(self.root, self.active, AtomEnum::WINDOW).ok()?.first()?;
        self.process(window)
    }

    fn window(&self, process: i32) -> Option<Window> {
        let windows = self.values(self.root, self.stacking, AtomEnum::WINDOW).ok()?;
        windows.into_iter().rev().find(|window| self.process(*window) == Some(process))
    }

    fn activate(&self, window: Window, source: u32, time: u32) -> Result<(), ReplyError> {
        let request = ClientMessageEvent::new(32, window, self.active, [source, time, 0, 0, 0]);
        let mask = EventMask::SUBSTRUCTURE_NOTIFY | EventMask::SUBSTRUCTURE_REDIRECT;
        self.connection.send_event(false, self.root, mask, request)?.check()
    }
}

pub fn raise(window: Window, time: u32) {
    if let Some(programs) = Programs::connect() {
        _ = programs.activate(window, FROM_THE_APP, time);
    }
}

fn started(stat: &str) -> Option<i64> {
    let mut fields = stat.rsplit_once(')')?.1.split_whitespace();
    let state = fields.next().filter(|state| state.len() == 1)?;
    fields.nth(18)?.parse().ok().filter(|_| RUNNING.contains(state))
}

fn program(process: i32) -> Option<LoomProcess> {
    let started = started(&read(&format!("/proc/{process}/stat")))?;
    Some(LoomProcess { started, window: 0, process: process.try_into().ok()? })
}

fn is_running(program: LoomProcess) -> bool {
    program.process.try_into().ok().and_then(self::program) == Some(program)
}

fn activation(program: LoomProcess) -> Option<(&'static Programs, Window)> {
    let programs = PROGRAMS.as_ref().filter(|_| is_running(program))?;
    Some((programs, programs.window(program.process.try_into().ok()?)?))
}

#[ffi_export]
pub fn loom_process_foreground() -> LoomProcess {
    PROGRAMS.as_ref().and_then(Programs::frontmost).and_then(program).unwrap_or_default()
}

#[ffi_export]
pub fn loom_process_running(program: LoomProcess) -> bool {
    is_running(program)
}

#[ffi_export]
pub fn loom_process_can_activate(program: LoomProcess) -> bool {
    activation(program).is_some()
}

#[ffi_export]
pub fn loom_process_activate(program: LoomProcess) {
    if let Some((programs, window)) = activation(program) {
        _ = programs.activate(window, FROM_THE_USER, x11rb::CURRENT_TIME);
    }
}

#[cfg(test)]
mod tests {
    use super::{FROM_THE_APP, FROM_THE_USER, LoomProcess, Programs, is_running, program, raise, started};
    use std::{env, process};
    use x11rb::{
        connection::Connection,
        protocol::{
            Event,
            xproto::{AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, CreateWindowAux, EventMask, PropMode, WindowClass},
        },
        wrapper::ConnectionExt as _,
    };

    fn stat(state: &str, start: &str) -> String {
        format!("42 (a ) (test) b) {state} 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 {start} 20\n")
    }

    #[test]
    fn a_program_runs_from_its_start_until_it_is_dead() {
        for state in ["R", "S", "D", "T", "t"] {
            assert_eq!(started(&stat(state, "500")), Some(500), "{state}");
        }
        for ended in [&stat("Z", "500"), &stat("X", "500"), &stat("SD", "500"), &stat("S", "soon"), "42 (incomplete) S 1", ""] {
            assert_eq!(started(ended), None, "{ended}");
        }
    }

    #[test]
    fn a_number_used_again_is_another_program() {
        let own = program(process::id().cast_signed()).unwrap();
        assert_eq!(own.process, process::id());
        assert!(is_running(own));
        assert!(!is_running(LoomProcess { started: own.started - 1, ..own }));
        assert!(!is_running(LoomProcess::default()));
        for missing in [-1, 0, i32::MAX] {
            assert_eq!(program(missing), None);
        }
    }

    #[test]
    #[ignore = "requires a private X11 server and GPUI_TEST_ISOLATED_DISPLAY=$DISPLAY"]
    fn windows_belong_to_their_processes() {
        assert_eq!(env::var("GPUI_TEST_ISOLATED_DISPLAY").unwrap(), env::var("DISPLAY").unwrap());
        let (manager, programs) = (Programs::connect().unwrap(), Programs::connect().unwrap());
        let window = |process: Option<u32>| {
            let id = manager.connection.generate_id().unwrap();
            let class = WindowClass::INPUT_OUTPUT;
            manager.connection.create_window(0, id, manager.root, 0, 0, 10, 10, 0, class, 0, &CreateWindowAux::new()).unwrap().check().unwrap();
            if let Some(process) = process {
                manager.connection.change_property32(PropMode::REPLACE, id, manager.process, AtomEnum::CARDINAL, &[process]).unwrap().check().unwrap();
            }
            id
        };
        let set = |property, windows: &[u32]| {
            manager.connection.change_property32(PropMode::REPLACE, manager.root, property, AtomEnum::WINDOW, windows).unwrap().check().unwrap();
        };
        let (lower, unnamed, upper, broken) = (window(Some(70)), window(None), window(Some(70)), window(Some(u32::MAX)));
        assert_eq!((programs.frontmost(), programs.window(70)), (None, None));

        set(manager.stacking, &[lower, unnamed, upper, broken]);
        assert_eq!((programs.window(70), programs.window(71), programs.window(-1)), (Some(upper), None, None));
        for (active, process) in [(upper, Some(70)), (unnamed, None), (broken, None), (0, None)] {
            set(manager.active, &[active]);
            assert_eq!(programs.frontmost(), process);
        }

        let events = ChangeWindowAttributesAux::new().event_mask(EventMask::SUBSTRUCTURE_NOTIFY);
        manager.connection.change_window_attributes(manager.root, &events).unwrap().check().unwrap();
        programs.activate(lower, FROM_THE_USER, x11rb::CURRENT_TIME).unwrap();
        raise(upper, 4123456);
        for (window, source, time) in [(lower, FROM_THE_USER, 0), (upper, FROM_THE_APP, 4123456)] {
            let Event::ClientMessage(request) = manager.connection.wait_for_event().unwrap() else { panic!("no request") };
            assert_eq!((request.window, request.type_, request.data.as_data32()), (window, manager.active, [source, time, 0, 0, 0]));
        }
    }
}
