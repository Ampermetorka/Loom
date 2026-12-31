#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::screen_locked;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub use windows::watch_sleep;

type Event = extern "C" fn(u32, u64, i32, u64);

const SLEEPING: u32 = 0;
#[cfg(target_os = "linux")]
const SCREEN_SAVER: u32 = 1;
const ACTIVE: u32 = 2;
const LOCKED: u32 = 3;
const DISPLAYS_ASLEEP: u32 = 4;
#[cfg(target_os = "linux")]
const SERVICE_LOST: [u32; 3] = [5, 6, 7];
#[cfg(target_os = "windows")]
const NOTIFICATION_LOST: u32 = 8;
