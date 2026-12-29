#![forbid(unsafe_code)]

use std::{fs, path::Path, process::Command};

fn run_loom_test(folder: &Path, page: &str, test: &str, settings: &[(&str, &str)]) -> String {
    let path = folder.join("page.loom");
    fs::write(&path, page).unwrap();
    fs::write(path.with_extension("test.loom"), test).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_loom-tools"));
    for name in ["LOOM_LOCALE", "LOOM_CLOCK_LOCALE", "LOOM_TIMEZONE", "TZFILE", "TZ"] {
        command.env_remove(name);
    }
    let output = command
        .arg("test")
        .arg(&path)
        .envs(settings.iter().copied())
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap()
}

fn temp_folder(name: &str) -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!("loom-{name}-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn durations_read_the_same_and_handle_negative_and_default_style() {
    let folder = temp_folder("localized-durations");
    let cases: &[(&str, &[(&str, &str)])] = &[
        (
            "en_US",
            &[
                ("0", "\"0s\""),
                ("59.9", "\"59s\""),
                ("3605", "\"1h 5s\""),
                ("3689", "\"1h 1m\""),
                ("3690", "\"1h 2m\""),
                ("7199", "\"2h\""),
                ("86399", "\"1d\""),
                ("89999", "\"1d 1h\""),
                ("90061", "\"1d 1h\""),
                ("0, \"full\"", "\"0 seconds\""),
                ("65, \"full\"", "\"1 minute, 5 seconds\""),
                ("119.9, \"full\"", "\"1 minute, 59 seconds\""),
                ("3599, \"full\"", "\"59 minutes, 59 seconds\""),
                ("90061, \"full\"", "\"25 hours, 1 minute, 1 second\""),
                ("-1, \"full\"", "nil"),
            ],
        ),
        (
            "ru_RU",
            &[
                ("3690", "\"1 ч 2 мин\""),
                ("65, \"full\"", "\"1 минута 5 секунд\""),
                ("7200, \"full\"", "\"2 часа\""),
            ],
        ),
        ("es_ES", &[("65, \"full\"", "\"1 minuto y 5 segundos\"")]),
    ];
    for &(locale, checks) in cases {
        let mut body = String::from("test \"durations\" {\n");
        for &(args, expected) in checks {
            body.push_str(&format!("    expect(formatDuration({args}) == {expected})\n"));
        }
        if locale == "en_US" {
            body.push_str("    expect(formatDuration(3665) == formatDuration(3665, nil))\n");
        }
        body.push_str("}\n");
        let output = run_loom_test(
            &folder,
            "Text(\"\")\n",
            &body,
            &[("LOOM_LOCALE", locale), ("LOOM_TIMEZONE", "UTC")],
        );
        assert_eq!(output.trim(), "1 passed, 0 failed", "{locale}: {output}");
    }
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn full_durations_spell_units_out_across_locales() {
    let folder = temp_folder("localized-full-durations");
    let cases: &[(&str, &[(i64, &str)])] = &[
        (
            "en_US",
            &[
                (1, "1 second"),
                (59, "59 seconds"),
                (60, "1 minute"),
                (65, "1 minute, 5 seconds"),
                (3599, "59 minutes, 59 seconds"),
                (3600, "1 hour"),
                (3601, "1 hour, 1 second"),
                (3661, "1 hour, 1 minute, 1 second"),
                (7325, "2 hours, 2 minutes, 5 seconds"),
                (90061, "25 hours, 1 minute, 1 second"),
            ],
        ),
        (
            "ru_RU",
            &[
                (1, "1 секунда"),
                (59, "59 секунд"),
                (60, "1 минута"),
                (65, "1 минута 5 секунд"),
                (3599, "59 минут 59 секунд"),
                (3600, "1 час"),
                (3601, "1 час 1 секунда"),
                (3661, "1 час, 1 минута, 1 секунда"),
                (7325, "2 часа, 2 минуты, 5 секунд"),
                (90061, "25 часов, 1 минута, 1 секунда"),
            ],
        ),
        (
            "de_DE",
            &[
                (1, "1 Sekunde"),
                (59, "59 Sekunden"),
                (60, "1 Minute"),
                (65, "1 Minute, 5 Sekunden"),
                (3599, "59 Minuten, 59 Sekunden"),
                (3600, "1 Stunde"),
                (3601, "1 Stunde, 1 Sekunde"),
                (3661, "1 Stunde, 1 Minute und 1 Sekunde"),
                (7325, "2 Stunden, 2 Minuten und 5 Sekunden"),
                (90061, "25 Stunden, 1 Minute und 1 Sekunde"),
            ],
        ),
        (
            "ja_JP",
            &[
                (1, "1 秒"),
                (59, "59 秒"),
                (60, "1 分"),
                (65, "1 分 5 秒"),
                (3599, "59 分 59 秒"),
                (3600, "1 時間"),
                (3601, "1 時間 1 秒"),
                (3661, "1 時間 1 分 1 秒"),
                (7325, "2 時間 2 分 5 秒"),
                (90061, "25 時間 1 分 1 秒"),
            ],
        ),
    ];
    for &(locale, checks) in cases {
        let mut body = String::from("test \"full\" {\n");
        for &(seconds, expected) in checks {
            body.push_str(&format!(
                "    expect(formatDuration({seconds}, \"full\") == \"{expected}\")\n"
            ));
        }
        body.push_str("}\n");
        let output = run_loom_test(
            &folder,
            "Text(\"\")\n",
            &body,
            &[("LOOM_LOCALE", locale), ("LOOM_TIMEZONE", "UTC")],
        );
        assert_eq!(output.trim(), "1 passed, 0 failed", "{locale}: {output}");
    }
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn date_time_seconds_matches_medium_date_and_seconds_across_locales_and_zones() {
    let folder = temp_folder("localized-date-time-seconds");
    let cases: &[(&str, &str, &[(i64, &str)])] = &[
        (
            "en_US",
            "UTC",
            &[
                (1_700_000_000, "Nov 14, 2023 at 10:13:20\u{202f}PM"),
                (1_791_626_405, "Oct 10, 2026 at 10:00:05\u{202f}AM"),
                (946_684_799, "Dec 31, 1999 at 11:59:59\u{202f}PM"),
            ],
        ),
        (
            "en_US",
            "GMT+4",
            &[
                (1_700_000_000, "Nov 15, 2023 at 2:13:20\u{202f}AM"),
                (1_791_626_405, "Oct 10, 2026 at 2:00:05\u{202f}PM"),
                (946_684_799, "Jan 1, 2000 at 3:59:59\u{202f}AM"),
            ],
        ),
        (
            "en_US",
            "GMT-7",
            &[
                (1_700_000_000, "Nov 14, 2023 at 3:13:20\u{202f}PM"),
                (1_791_626_405, "Oct 10, 2026 at 3:00:05\u{202f}AM"),
                (946_684_799, "Dec 31, 1999 at 4:59:59\u{202f}PM"),
            ],
        ),
        (
            "de_DE",
            "UTC",
            &[
                (1_700_000_000, "14.11.2023, 22:13:20"),
                (1_791_626_405, "10.10.2026, 10:00:05"),
                (946_684_799, "31.12.1999, 23:59:59"),
            ],
        ),
        (
            "ru_RU",
            "GMT+4",
            &[
                (1_700_000_000, "15 нояб. 2023\u{202f}г., 02:13:20"),
                (1_791_626_405, "10 окт. 2026\u{202f}г., 14:00:05"),
                (946_684_799, "1 янв. 2000\u{202f}г., 03:59:59"),
            ],
        ),
        (
            "ja_JP",
            "GMT-7",
            &[
                (1_700_000_000, "2023/11/14 15:13:20"),
                (1_791_626_405, "2026/10/10 3:00:05"),
                (946_684_799, "1999/12/31 16:59:59"),
            ],
        ),
    ];
    for &(locale, zone, checks) in cases {
        let mut body = String::from("test \"dateTimeSeconds\" {\n");
        for &(timestamp, expected) in checks {
            body.push_str(&format!(
                "    expect(formatDate({timestamp}, \"dateTimeSeconds\") == \"{expected}\")\n"
            ));
        }
        body.push_str("}\n");
        let output = run_loom_test(
            &folder,
            "Text(\"\")\n",
            &body,
            &[("LOOM_LOCALE", locale), ("LOOM_TIMEZONE", zone)],
        );
        assert_eq!(output.trim(), "1 passed, 0 failed", "{locale} {zone}: {output}");
    }
    fs::remove_dir_all(folder).unwrap();
}
