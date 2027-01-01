use rustix::param::clock_ticks_per_second;
use safer_ffi::prelude::*;
use std::{collections::HashMap, fs};

#[derive_ReprC]
#[repr(C)]
pub struct LoomProcessUsage {
    seconds: f64,
    memory: u64,
    timed: bool,
    measured: bool,
}

fn seconds(stat: &str, ticks: u64) -> Option<f64> {
    let (_, fields) = stat.rsplit_once(')')?;
    let mut fields = fields.split_whitespace().skip(11).map(|field| field.parse::<u64>().ok());
    let (user, system) = (fields.next()??, fields.next()??);
    Some((user as f64 + system as f64) / ticks as f64)
}

fn bytes(status: &str) -> Option<i64> {
    let mut kilobytes = HashMap::new();
    for line in status.split('\n') {
        let words: Vec<&str> = line.split_whitespace().collect();
        if let [name, amount, "kB"] = words[..]
            && let Some(amount) = amount.parse::<i64>().ok().filter(|amount| *amount >= 0)
        {
            kilobytes.insert(name, amount);
        }
    }
    let resident = kilobytes.get("RssAnon:").or_else(|| kilobytes.get("VmRSS:"))?;
    resident.checked_add(kilobytes.get("VmSwap:").copied().unwrap_or(0))?.checked_mul(1024)
}

pub(super) fn read(file: &str) -> String {
    fs::read(file).map_or_else(|_| String::new(), |bytes| String::from_utf8_lossy(&bytes).into_owned())
}

#[ffi_export]
pub fn loom_process_usage() -> LoomProcessUsage {
    let time = seconds(&read("/proc/self/stat"), clock_ticks_per_second());
    let memory = bytes(&read("/proc/self/status")).map(i64::cast_unsigned);
    LoomProcessUsage { seconds: time.unwrap_or_default(), memory: memory.unwrap_or_default(), timed: time.is_some(), measured: memory.is_some() }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAT: &str = "42 (Telegram) S 1 42 42 0 -1 4194304 900 0 3 0 1250 250 7 8 20 0 12 0 99 1000 200\n";

    #[test]
    fn processor_time_adds_user_and_system_ticks() {
        assert_eq!(seconds(STAT, 100), Some(15.));
    }

    #[test]
    fn processor_time_uses_the_tick_rate_of_the_kernel() {
        assert_eq!(seconds(STAT, 250), Some(6.));
    }

    #[test]
    fn a_process_name_with_spaces_and_brackets_does_not_shift_the_fields() {
        assert_eq!(seconds("42 (a) b (c) S 1 42 42 0 -1 4194304 900 0 3 0 100 50 7 8 20 0 12 0 99 1000 200\n", 100), Some(1.5));
    }

    #[test]
    fn memory_counts_anonymous_and_swapped_pages() {
        let status = "Name:\tTelegram\nVmRSS:\t  9000 kB\nRssAnon:\t  2000 kB\nRssFile:\t  7000 kB\nVmSwap:\t    48 kB\n";
        assert_eq!(bytes(status), Some(2048 * 1024));
    }

    #[test]
    fn an_old_kernel_reports_all_resident_pages() {
        assert_eq!(bytes("Name:\tTelegram\nVmRSS:\t  9000 kB\n"), Some(9000 * 1024));
    }

    #[test]
    fn missing_and_broken_files_give_no_value() {
        for stat in ["", "42 (Telegram) S 1 42", "42 Telegram S", "1 (a) S 1 2 3 4 5 6 7 8 9 10 11", "1 (a) S 1 2 3 4 5 6 7 8 9 10 11 -12", "1 (a) S 1 2 3 4 5 6 7 8 9 10 18446744073709551616 12"] {
            assert_eq!(seconds(stat, 100), None, "{stat}");
        }
        for status in ["", "RssAnon:\t-1 kB\nVmSwap:\t10 kB\n", "RssAnon:\t9223372036854775807 kB\nVmSwap:\t10 kB\n", "RssAnon:\t9007199254740992 kB\n", "RssAnon:\t10\n", "RssAnon:\t10 MB\n"] {
            assert_eq!(bytes(status), None, "{status}");
        }
    }

    #[test]
    fn the_kernel_reports_this_process() {
        let usage = loom_process_usage();
        assert!(usage.timed && usage.measured && usage.memory > 1 << 20);
    }
}
