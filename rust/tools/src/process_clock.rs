use std::time::Duration;

#[cfg(all(target_pointer_width = "64", target_os = "linux"))]
type ClockId = std::ffi::c_int;
#[cfg(all(target_pointer_width = "64", target_os = "macos"))]
type ClockId = std::ffi::c_uint;

#[cfg(all(
    target_pointer_width = "64",
    any(target_os = "linux", target_os = "macos")
))]
#[repr(C)]
struct Timespec {
    seconds: std::ffi::c_long,
    nanoseconds: std::ffi::c_long,
}

#[cfg(windows)]
#[repr(C)]
#[derive(Default)]
struct FileTime {
    low: u32,
    high: u32,
}

#[cfg_attr(windows, link(name = "kernel32"))]
unsafe extern "system" {
    #[cfg(all(
        target_pointer_width = "64",
        any(target_os = "linux", target_os = "macos")
    ))]
    fn clock_gettime(clock: ClockId, time: *mut Timespec) -> std::ffi::c_int;

    #[cfg(windows)]
    fn GetCurrentProcess() -> *mut std::ffi::c_void;
    #[cfg(windows)]
    fn GetProcessTimes(
        process: *mut std::ffi::c_void,
        created: *mut FileTime,
        exited: *mut FileTime,
        kernel: *mut FileTime,
        user: *mut FileTime,
    ) -> i32;
    #[cfg(target_os = "macos")]
    fn proc_pid_rusage(
        pid: std::ffi::c_int,
        flavor: std::ffi::c_int,
        usage: *mut *mut std::ffi::c_void,
    ) -> std::ffi::c_int;
}

#[cfg(all(
    target_pointer_width = "64",
    any(target_os = "linux", target_os = "macos")
))]
pub(crate) fn process_cpu_time() -> Option<Duration> {
    #[cfg(target_os = "linux")]
    const PROCESS_CPU_CLOCK: ClockId = 2;
    #[cfg(target_os = "macos")]
    const PROCESS_CPU_CLOCK: ClockId = 12;

    let mut time = Timespec {
        seconds: 0,
        nanoseconds: 0,
    };
    if unsafe { clock_gettime(PROCESS_CPU_CLOCK, &mut time) } != 0 {
        return None;
    }
    let seconds = u64::try_from(time.seconds).ok()?;
    let nanoseconds = u32::try_from(time.nanoseconds).ok()?;
    (nanoseconds < 1_000_000_000).then(|| Duration::new(seconds, nanoseconds))
}

#[cfg(windows)]
pub(crate) fn process_cpu_time() -> Option<Duration> {
    let [mut created, mut exited, mut kernel, mut user] =
        std::array::from_fn(|_| FileTime::default());
    if unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    } == 0
    {
        return None;
    }
    let ticks = |time: FileTime| (u64::from(time.high) << 32) | u64::from(time.low);
    let nanoseconds = ticks(kernel).checked_add(ticks(user))?.checked_mul(100)?;
    Some(Duration::from_nanos(nanoseconds))
}

#[cfg(not(any(
    windows,
    all(
        target_pointer_width = "64",
        any(target_os = "linux", target_os = "macos")
    )
)))]
pub(crate) fn process_cpu_time() -> Option<Duration> {
    None
}

#[cfg(windows)]
pub fn windows_system_directory() -> Option<std::path::PathBuf> {
    let path = std::fs::canonicalize(r"\\?\GLOBALROOT\SystemRoot\System32").ok()?;
    let directory = path.to_str()?.strip_prefix(r"\\?\").map(std::path::PathBuf::from)?;
    directory.is_absolute().then_some(directory)
}

#[cfg(any(target_os = "macos", test))]
#[repr(C)]
#[derive(Default)]
struct RUsageInfoV6 {
    prefix: [u64; 31],
    ri_instructions: u64,
    suffix: [u64; 26],
}

#[cfg(any(target_os = "macos", test))]
impl RUsageInfoV6 {
    fn reading(&self, status: std::ffi::c_int) -> Option<i64> {
        i64::try_from(self.ri_instructions).ok().filter(|_| status == 0)
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn process_instructions() -> Option<i64> {
    let mut usage = RUsageInfoV6::default();
    let pid = i32::try_from(std::process::id()).ok()?;
    let status = unsafe { proc_pid_rusage(pid, 6, (&raw mut usage).cast()) };
    usage.reading(status)
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn process_instructions() -> Option<i64> {
    None
}

#[test]
fn reads_the_v6_instruction_counter_and_leaves_out_what_it_cannot_tell() {
    assert_eq!(size_of::<RUsageInfoV6>(), 464);
    assert_eq!(std::mem::offset_of!(RUsageInfoV6, ri_instructions), 248);
    let usage = |ri_instructions| RUsageInfoV6 {
        ri_instructions,
        ..Default::default()
    };
    assert_eq!(usage(56).reading(0), Some(56));
    assert_eq!(usage(56).reading(-1), None);
    assert_eq!(usage(1 << 63).reading(0), None);
}
