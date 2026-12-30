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
    fn reading(&self, status: i32) -> Option<i64> {
        i64::try_from(self.ri_instructions).ok().filter(|_| status == 0)
    }
}

#[cfg(target_os = "macos")]
pub(super) const MISSING: &str = "the counter read failed";

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub(super) fn instructions() -> Option<i64> {
    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut *mut std::ffi::c_void) -> i32;
    }

    let mut usage = RUsageInfoV6::default();
    let pid = std::process::id() as i32;
    let status = unsafe { proc_pid_rusage(pid, 6, (&raw mut usage).cast()) };
    usage.reading(status)
}

#[cfg(not(target_os = "macos"))]
pub(super) const MISSING: &str = "this command has no instruction counter";

#[cfg(not(target_os = "macos"))]
pub(super) fn instructions() -> Option<i64> {
    None
}

pub(super) fn delta(before: Option<i64>, after: Option<i64>) -> Option<i64> {
    Some(after? - before?).filter(|count| *count >= 0)
}

#[test]
fn reads_the_v6_instruction_counter_and_leaves_out_what_it_cannot_tell() {
    assert_eq!(size_of::<RUsageInfoV6>(), 464);
    assert_eq!(std::mem::offset_of!(RUsageInfoV6, ri_instructions), 248);
    let usage = |ri_instructions| RUsageInfoV6 {
        ri_instructions,
        ..Default::default()
    };
    assert_eq!(delta(Some(14), usage(56).reading(0)), Some(42));
    assert_eq!(usage(56).reading(-1), None);
    assert_eq!(usage(1 << 63).reading(0), None);
    assert_eq!(delta(Some(56), Some(14)), None);
    assert_eq!(delta(None, Some(1)), None);
    assert_eq!(delta(Some(1), None), None);
}
