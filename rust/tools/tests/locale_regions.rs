#![forbid(unsafe_code)]

use std::{fs, process::Command};

fn shown(name: &str, page: &str, test: &str, settings: &[(&str, &str)]) -> String {
    let folder = std::env::temp_dir().join(format!("loom-locale-{name}-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("page.loom");
    fs::write(&path, page).unwrap();
    fs::write(path.with_extension("test.loom"), test).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_loom-tools"));
    for key in [
        "LOOM_LOCALE",
        "LOOM_CLOCK_LOCALE",
        "LOOM_TIMEZONE",
        "TZFILE",
        "TZ",
    ] {
        command.env_remove(key);
    }
    let output = command
        .arg("test")
        .arg(&path)
        .envs(settings.iter().copied())
        .output()
        .unwrap();
    fs::remove_dir_all(&folder).unwrap();
    String::from_utf8(output.stdout).unwrap() + &String::from_utf8(output.stderr).unwrap()
}

#[test]
fn a_language_with_a_region_reads_dates_and_numbers_as_foundation_does() {
    let page = r#"import format
VStack {
    Text(formatDate(-4861728000, ["style": "medium"], "ru-US", "UTC")).id("birthday")
    Text(formatDate(1710498030, ["style": "short"], "ru-US", "UTC")).id("short")
    Text(formatDate(1710498030, ["style": "long"], "ru-US", "UTC")).id("long")
    Text(datePattern("MMMd", "ru_US")).id("pattern")
    Text(shortTime(13, 5, "ru_US")).id("clock")
    Text(formatPercent(12.34, 0, "ru_US")).id("percent")
    Text(formatNumber(1234567, 0)).id("integer")
    Text(formatNumber(1234567.5, 2)).id("decimal")
}
"#;
    let test = r#"test "regions" {
    expect(element("birthday").text == "10 дек. 1815 г.")
    expect(element("short").text == "3/15/24")
    expect(element("long").text == "15 марта 2024 г.")
    expect(element("pattern").text == "d MMM")
    expect(element("clock").text == "1:05 PM")
    expect(element("percent").text == "1,234 %")
    expect(element("integer").text == "1,234,567")
    expect(element("decimal").text == "1,234,567.5")
}
"#;
    let output = shown("ru-us", page, test, &[("LOOM_LOCALE", "ru_US")]);
    assert!(output.contains("1 passed"), "{output}");
}

#[test]
fn regions_change_order_and_separators_while_the_language_gives_words() {
    let page = r#"import format
VStack {
    Text(formatDate(1710498030, ["style": "medium"], "de_US", "UTC")).id("de_us_medium")
    Text(formatDate(1710498030, ["style": "long"], "de_US", "UTC")).id("de_us_long")
    Text(formatDate(1710498030, ["style": "short"], "de_GB", "UTC")).id("de_gb_short")
    Text(formatDate(1710498030, ["style": "medium"], "ru_DE", "UTC")).id("ru_de_medium")
    Text(formatDate(1710498030, ["style": "long"], "ru_DE", "UTC")).id("ru_de_long")
    Text(formatDate(1710498030, ["style": "short"], "ru_UA", "UTC")).id("ru_ua_short")
    Text(formatDate(1710498030, ["style": "medium"], "es_US", "UTC")).id("es_us_medium")
    Text(formatDate(1710498030, ["style": "medium"], "ja_US", "UTC")).id("ja_us_medium")
    Text(formatDate(1710498030, ["style": "medium"], "zh_DE", "UTC")).id("zh_de_medium")
    Text(formatDate(1710498030, ["style": "medium"], "en_DE", "UTC")).id("en_de_medium")
    Text(formatDate(1710498030, ["style": "short"], "en_UA", "UTC")).id("en_ua_short")
    Text(shortTime(13, 5, "de_US")).id("de_us_clock")
    Text(shortTime(13, 5, "de_GB")).id("de_gb_clock")
    Text(formatPercent(12.34, 0, "de_US")).id("de_us_percent")
    Text(formatPercent(12.34, 0, "es_US")).id("es_us_percent")
    Text(formatPercent(12.34, 0, "en_DE")).id("en_de_percent")
    Text(formatPercent(12.34, 0, "en_UA")).id("en_ua_percent")
    Text(formatPercent(12.34, 0, "ru_UA")).id("ru_ua_percent")
    Text(shortTime(10, 25, "es_US")).id("es_us_clock")
    Text(datePattern("yMd", "ru_US")).id("ru_us_date_pattern")
    Text(datePattern("yMd", "ru_DE")).id("ru_de_date_pattern")
    Text(datePattern("yMd", "en_UA")).id("en_ua_date_pattern")
}
"#;
    let test = r#"test "regions" {
    expect(element("de_us_medium").text == "3/15/24")
    expect(element("de_us_long").text == "15. März 2024")
    expect(element("de_gb_short").text == "15/03/2024")
    expect(element("ru_de_medium").text == "15.03.2024")
    expect(element("ru_de_long").text == "15 марта 2024 г.")
    expect(element("ru_ua_short").text == "15.03.2024")
    expect(element("es_us_medium").text == "mar 15, 2024")
    expect(element("ja_us_medium").text == "3/15/24")
    expect(element("zh_de_medium").text == "15.03.2024")
    expect(element("en_de_medium").text == "15. Mar 2024")
    expect(element("en_ua_short").text == "15.03.2024")
    expect(element("de_us_clock").text == "1:05 PM")
    expect(element("de_gb_clock").text == "13:05")
    expect(element("de_us_percent").text == "1,234 %")
    expect(element("es_us_percent").text == "1,234%")
    expect(element("en_de_percent").text == "1.234 %")
    expect(element("en_ua_percent").text == "1 234%")
    expect(element("ru_ua_percent").text == "1234 %")
    expect(element("ru_us_date_pattern").text == "M/d/y")
    expect(element("ru_de_date_pattern").text == "d.M.y")
    expect(element("en_ua_date_pattern").text == "d/M/y")
}
"#;
    let output = shown("regions", page, test, &[]);
    assert!(output.contains("1 passed"), "{output}");
}

#[test]
fn an_unknown_region_is_refused() {
    let page =
        r#"VStack { Text(formatDate(1710498030, ["style": "short"], "ru_AU", "UTC")).id("date") }"#;
    let test = r#"test "refused" { expect(element("date").text == "") }"#;
    let output = shown("unknown", page, test, &[]);
    assert!(output.contains("locale formatter"), "{output}");
}

#[test]
fn swedish_document_numbers_group_with_a_nonbreaking_space() {
    let page = r#"import format
VStack {
    Text(formatNumber(1234567, 0)).id("integer")
    Text(formatNumber(1234567.5, 2)).id("decimal")
    Text(formatPercent(12.34, 0, "sv_SE")).id("percent")
}
"#;
    let test = r#"test "swedish" {
    expect(element("integer").text == "1 234 567")
    expect(element("decimal").text == "1 234 567,5")
    expect(element("percent").text == "1 234 %")
}
"#;
    let output = shown("sv", page, test, &[("LOOM_LOCALE", "sv_SE")]);
    assert!(output.contains("1 passed"), "{output}");
}

#[test]
fn date_patterns_of_a_foreign_region_read_as_foundation_does() {
    let cells = [
        ("yMMMMd", "es_US", "d 'de' MMMM 'de' y"),
        ("MMMMd", "es_US", "d 'de' MMMM"),
        ("yMMMM", "es_US", "MMMM 'de' y"),
        ("yMMMd", "es_US", "MMM d, y"),
        ("H", "es_US", "HH"),
        ("Hm", "es_US", "HH:mm"),
        ("j", "ja_US", "ah時"),
        ("j", "ja_GB", "H時"),
        ("jm", "ja_US", "ah:mm"),
        ("j", "zh_US", "ah时"),
        ("jm", "zh_US", "ah:mm"),
        ("j", "zh_GB", "H時"),
        ("h", "zh_GB", "ah時"),
        ("hm", "zh_GB", "ah:mm"),
        ("j", "zh_DE", "H时"),
        ("h", "zh_DE", "ah时"),
    ];
    let mut page = String::from("VStack {\n");
    let mut test = String::from("test \"patterns\" {\n");
    for (index, (template, locale, expected)) in cells.iter().enumerate() {
        page.push_str(&format!(
            "    Text(datePattern(\"{template}\", \"{locale}\") ?? \"nil\").id(\"c{index}\")\n"
        ));
        test.push_str(&format!(
            "    expect(element(\"c{index}\").text == \"{expected}\")\n"
        ));
    }
    page.push_str("}\n");
    test.push_str("}\n");
    let output = shown("patterns", &page, &test, &[]);
    assert!(output.contains("1 passed"), "{output}");
}

#[test]
fn short_durations_read_as_foundation_does_in_every_language() {
    let page = r#"import format
VStack {
    Text(formatDuration(5)).id("seconds")
    Text(formatDuration(65)).id("minute")
    Text(formatDuration(3660)).id("hour")
    Text(formatDuration(90000)).id("day")
    Text(formatDuration(180000)).id("days")
}
"#;
    for (locale, expected) in [
        ("en_US", ["5s", "1m 5s", "1h 1m", "1d 1h", "2d 2h"]),
        ("ru_RU", ["5 с", "1 мин 5 с", "1 ч 1 мин", "1 д. 1 ч", "2 д. 2 ч"]),
        ("de_DE", ["5s", "1min 5s", "1h 1min", "1d 1h", "2d 2h"]),
        ("es_ES", ["5 s", "1 min 5 s", "1 h 1 min", "1 d 1 h", "2 d 2 h"]),
        ("it_IT", ["5 s", "1 min 5 s", "1 h 1 min", "1 g 1 h", "2 g 2 h"]),
        ("pt_BR", ["5s", "1min 5s", "1h 1min", "1 dia 1h", "2 dias 2h"]),
        ("nl_NL", ["5 s", "1 m, 5 s", "1 u, 1 m", "1 d, 1 u", "2 d, 2 u"]),
        ("uk_UA", ["5\u{202f}с", "1\u{202f}хв 5\u{202f}с", "1\u{202f}г 1\u{202f}хв", "1\u{202f}д 1\u{202f}г", "2\u{202f}д 2\u{202f}г"]),
        ("hu_HU", ["5 mp", "1 p 5 mp", "1 ó 1 p", "1 nap 1 ó", "2 nap 2 ó"]),
        ("fr_FR", ["5s", "1min 5s", "1h 1min", "1j 1h", "2j 2h"]),
        ("fr_CA", ["5s", "1m 5s", "1h 1m", "1j 1h", "2j 2h"]),
        ("ja_JP", ["5秒", "1分5秒", "1時間1分", "1日1時間", "2日2時間"]),
        ("ko_KR", ["5초", "1분 5초", "1시간 1분", "1일 1시간", "2일 2시간"]),
        ("zh_CN", ["5秒", "1分钟5秒", "1小时1分钟", "1天1小时", "2天2小时"]),
        ("sv_SE", ["5\u{202f}s", "1\u{202f}m 5\u{202f}s", "1\u{202f}h 1\u{202f}m", "1\u{202f}d 1\u{202f}h", "2\u{202f}d 2\u{202f}h"]),
    ] {
        let mut test = String::from("test \"duration\" {\n");
        for (id, text) in ["seconds", "minute", "hour", "day", "days"].into_iter().zip(expected) {
            test += &format!("    expect(element(\"{id}\").text == \"{text}\")\n");
        }
        test += "}\n";
        let output = shown(&format!("duration-{locale}"), page, &test, &[("LOOM_LOCALE", locale)]);
        assert_eq!(output.trim(), "1 passed, 0 failed", "{locale}: {output}");
    }
}

#[test]
fn relative_dates_read_as_foundation_does_in_every_language() {
    let page = r#"import format
VStack {
    Text(relativeDate(1699992800, 1700000000)).id("hoursAgo")
    Text(relativeDate(1700007200, 1700000000)).id("inHours")
    Text(relativeDate(1699999940, 1700000000)).id("minuteAgo")
    Text(relativeDate(1700001260, 1700000000)).id("inMinutes")
    Text(relativeDate(1700000000, 1700000000)).id("now")
    Text(relativeDate(1699568000, 1700000000)).id("daysAgo")
    Text(relativeDate(1700604800, 1700000000)).id("inWeek")
}
"#;
    for (locale, expected) in [
        ("es_ES", ["hace 2 horas", "dentro de 2 horas", "hace 1 minuto", "dentro de 21 minutos", "dentro de 0 segundos", "hace 5 días", "dentro de 1 semana"]),
        ("it_IT", ["2 ore fa", "tra 2 ore", "1 minuto fa", "tra 21 minuti", "tra 0 secondi", "5 giorni fa", "tra 1 settimana"]),
        ("pt_BR", ["há 2 horas", "em 2 horas", "há 1 minuto", "em 21 minutos", "em 0 segundo", "há 5 dias", "em 1 semana"]),
        ("nl_NL", ["2 uur geleden", "over 2 uur", "1 minuut geleden", "over 21 minuten", "over 0 seconden", "5 dagen geleden", "over 1 week"]),
        ("uk_UA", ["2 години тому", "через 2 години", "1 хвилину тому", "через 21 хвилину", "через 0 секунд", "5 днів тому", "через 1 тиждень"]),
        ("hu_HU", ["2 órával ezelőtt", "2 óra múlva", "1 perccel ezelőtt", "21 perc múlva", "0 másodperc múlva", "5 nappal ezelőtt", "1 hét múlva"]),
        ("ko_KR", ["2시간 전", "2시간 후", "1분 전", "21분 후", "0초 후", "5일 전", "1주 후"]),
        ("zh_CN", ["2小时前", "2小时后", "1分钟前", "21分钟后", "0秒钟后", "5天前", "1周后"]),
        ("sv_SE", ["för 2 timmar sedan", "om 2 timmar", "för 1 minut sedan", "om 21 minuter", "om 0 sekunder", "för 5 dagar sedan", "om 1 vecka"]),
    ] {
        let mut test = String::from("test \"relative\" {\n");
        for (id, text) in ["hoursAgo", "inHours", "minuteAgo", "inMinutes", "now", "daysAgo", "inWeek"]
            .into_iter()
            .zip(expected)
        {
            test += &format!("    expect(element(\"{id}\").text == \"{text}\")\n");
        }
        test += "}\n";
        let output = shown(&format!("relative-{locale}"), page, &test, &[("LOOM_LOCALE", locale)]);
        assert_eq!(output.trim(), "1 passed, 0 failed", "{locale}: {output}");
    }
}

#[test]
fn canadian_english_reads_numbers_and_durations_as_foundation_does() {
    let page = r#"import format
VStack {
    Text(formatNumber(1234567)).id("number")
    Text(formatNumber(-1234.5)).id("negative")
    Text(formatPercent(12.34, 0)).id("percent")
    Text(formatDuration(65)).id("short")
    Text(formatDuration(3660)).id("hour")
    Text(formatDuration(3661, "full")).id("full")
    Text(formatFileSize(2500000)).id("size")
    Text(relativeDate(1699992800, 1700000000)).id("past")
    Text(relativeDate(1700001260, 1700000000)).id("future")
    Text(formatDate(1710498030, "short")).id("date")
}
"#;
    let test = r#"test "canada" {
    expect(element("number").text == "1,234,567")
    expect(element("negative").text == "-1,234.5")
    expect(element("percent").text == "1,234%")
    expect(element("short").text == "1min 5s")
    expect(element("hour").text == "1h 1min")
    expect(element("full").text == "1 hour, 1 minute, 1 second")
    expect(element("size").text == "2.5 MB")
    expect(element("past").text == "2 hours ago")
    expect(element("future").text == "in 21 minutes")
    expect(element("date").text == "2024-03-15")
}
"#;
    for locale in ["en_CA", "en-CA"] {
        let output = shown(&format!("canada-{locale}"), page, test, &[("LOOM_LOCALE", locale)]);
        assert_eq!(output.trim(), "1 passed, 0 failed", "{locale}: {output}");
    }
}

#[test]
fn durations_group_hours_and_days_by_region() {
    let page = r#"import format
VStack {
    Text(formatDuration(4442400, "full")).id("hours")
    Text(formatDuration(106617600)).id("days")
    Text(formatDuration(61, "full")).id("minute")
}
"#;
    for (locale, hours, days, minute) in [
        ("en_DE", "1.234 hours", "1.234d", "1 minute, 1 second"),
        ("en-UA", "1\u{a0}234 hours", "1\u{a0}234d", "1 minute, 1 second"),
        ("en_RU.UTF-8", "1\u{a0}234 hours", "1\u{a0}234d", "1 minute, 1 second"),
        ("ru_US", "1,234 часа", "1,234 д.", "1 минута 1 секунда"),
        ("fr_DE", "1.234\u{a0}heures", "1.234j", "1 minute et 1\u{a0}seconde"),
        ("es_ES", "1234 horas", "1234 d", "1 minuto y 1 segundo"),
    ] {
        let test = format!(
            r#"test "duration" {{
    expect(element("hours").text == "{hours}")
    expect(element("days").text == "{days}")
    expect(element("minute").text == "{minute}")
}}
"#
        );
        let output = shown(&format!("regional-time-{locale}"), page, &test, &[("LOOM_LOCALE", locale)]);
        assert_eq!(output.trim(), "1 passed, 0 failed", "{locale}: {output}");
    }
}

#[test]
fn file_sizes_use_the_byte_forms_and_decimal_separator_of_the_page() {
    let page = r#"import format
VStack {
    Text(formatFileSize(0)).id("zero")
    Text(formatFileSize(1)).id("one")
    Text(formatFileSize(2)).id("two")
    Text(formatFileSize(11)).id("eleven")
    Text(formatFileSize(21)).id("twentyOne")
    Text(formatFileSize(2500000)).id("size")
}
"#;
    for (locale, zero, one, two, eleven, twenty_one, mb) in [
        ("sv_SE", "byte", "byte", "byte", "byte", "byte", "MB"),
        ("it-IT", "byte", "byte", "byte", "byte", "byte", "MB"),
        ("nl_NL", "byte", "byte", "byte", "byte", "byte", "MB"),
        ("es_ES", "bytes", "byte", "bytes", "bytes", "bytes", "MB"),
        ("pt_BR", "byte", "byte", "bytes", "bytes", "bytes", "MB"),
        ("uk_UA", "байтів", "байт", "байти", "байтів", "байт", "МБ"),
        ("en_RU", "bytes", "byte", "bytes", "bytes", "bytes", "MB"),
    ] {
        let test = format!(
            r#"test "size" {{
    expect(element("zero").text == "0 {zero}")
    expect(element("one").text == "1 {one}")
    expect(element("two").text == "2 {two}")
    expect(element("eleven").text == "11 {eleven}")
    expect(element("twentyOne").text == "21 {twenty_one}")
    expect(element("size").text == "2,5 {mb}")
}}
"#
        );
        let output = shown(&format!("size-{locale}"), page, &test, &[("LOOM_LOCALE", locale)]);
        assert_eq!(output.trim(), "1 passed, 0 failed", "{locale}: {output}");
    }
}

#[test]
fn file_sizes_keep_the_language_of_the_unit_and_the_region_of_the_number() {
    let page = r#"import format
VStack {
    Text(formatFileSize(2)).id("bytes")
    Text(formatFileSize(2500000)).id("size")
    Text(formatFileSize(12345500000000000000.0)).id("large")
}
"#;
    for (locale, bytes, size, large) in [
        ("en_DE", "2 bytes", "2,5 MB", "12.345,5 PB"),
        ("en-UA", "2 bytes", "2,5 MB", "12\u{a0}345,5 PB"),
        ("ru_US.UTF-8", "2 байта", "2.5 МБ", "12,345.5 ПБ"),
        ("es_US", "2 bytes", "2.5 MB", "12,345.5 PB"),
        ("fr_DE", "2\u{a0}octets", "2,5\u{202f}Mo", "12.345,5\u{202f}Po"),
    ] {
        let test = format!(
            r#"test "size" {{
    expect(element("bytes").text == "{bytes}")
    expect(element("size").text == "{size}")
    expect(element("large").text == "{large}")
}}
"#
        );
        let output = shown(&format!("regional-size-{locale}"), page, &test, &[("LOOM_LOCALE", locale)]);
        assert_eq!(output.trim(), "1 passed, 0 failed", "{locale}: {output}");
    }
}

#[test]
fn negative_numbers_carry_the_minus_sign_of_foundation() {
    let page = r#"import format
VStack {
    Text(formatNumber(-5)).id("small")
    Text(formatNumber(-12345.5)).id("grouped")
    Text(formatNumber(12345)).id("positive")
}
"#;
    for (locale, expected) in [
        ("en_US", ["-5", "-12,345.5", "12,345"]),
        ("de_DE", ["-5", "-12.345,5", "12.345"]),
        ("fr_FR", ["-5", "-12\u{202f}345,5", "12\u{202f}345"]),
        ("ru_RU", ["-5", "-12\u{a0}345,5", "12\u{a0}345"]),
        ("sv_SE", ["−5", "−12\u{a0}345,5", "12\u{a0}345"]),
        ("sv_US", ["−5", "−12,345.5", "12,345"]),
        ("fa_IR", ["\u{200e}−۵", "\u{200e}−۱۲٬۳۴۵٫۵", "۱۲٬۳۴۵"]),
    ] {
        let mut test = String::from("test \"minus\" {\n");
        for (id, text) in ["small", "grouped", "positive"].into_iter().zip(expected) {
            test += &format!("    expect(element(\"{id}\").text == \"{text}\")\n");
        }
        test += "}\n";
        let output = shown(&format!("minus-{locale}"), page, &test, &[("LOOM_LOCALE", locale)]);
        assert_eq!(output.trim(), "1 passed, 0 failed", "{locale}: {output}");
    }
}

#[test]
fn persian_keeps_its_separators_in_a_foreign_region() {
    let page = r#"import format
VStack {
    Text(formatNumber(1234567.5)).id("number")
    Text(formatNumber(-12345)).id("negative")
}
"#;
    let test = r#"test "persian" {
    expect(element("number").text == "۱٬۲۳۴٬۵۶۷٫۵")
    expect(element("negative").text == "\u{200e}−۱۲٬۳۴۵")
}
"#
    .replace("\\u{200e}", "\u{200e}");
    for locale in ["fa_IR", "fa_US", "fa_GB", "fa_DE", "fa_RU", "fa_UA"] {
        let output = shown(&format!("persian-{locale}"), page, &test, &[("LOOM_LOCALE", locale)]);
        assert_eq!(output.trim(), "1 passed, 0 failed", "{locale}: {output}");
    }
}

#[test]
fn a_date_with_its_time_reads_as_foundation_does_in_a_foreign_region() {
    let page = r#"import format
VStack {
    Text(formatDate(1710498030, "dateTime")).id("both")
    Text(formatDate(1710498030, "shortDateTime")).id("short")
    Text(formatDate(1710498030, "full")).id("full")
}
"#;
    for (locale, both, short, full) in [
        (
            "es_US",
            "mar 15, 2024, 10:20\u{202f}a.m.",
            "3/15/24, 10:20\u{202f}a.m.",
            "viernes, 15 de marzo de 2024",
        ),
        (
            "de_US",
            "3/15/24, 10:20\u{202f}AM",
            "3/15/24, 10:20\u{202f}AM",
            "Freitag, 15. März 2024",
        ),
        (
            "ja_US",
            "3/15/24 午前10:20",
            "3/15/24 午前10:20",
            "2024年3月15日 金曜日",
        ),
        (
            "fr_DE",
            "15.03.2024 à 10:20",
            "15.03.24 10:20",
            "vendredi 15 mars 2024",
        ),
    ] {
        let test = format!(
            "test \"date and time\" {{\n    expect(element(\"both\").text == \"{both}\")\n    expect(element(\"short\").text == \"{short}\")\n    expect(element(\"full\").text == \"{full}\")\n}}\n"
        );
        let settings = [("LOOM_LOCALE", locale), ("LOOM_TIMEZONE", "UTC")];
        let output = shown(&format!("both-{locale}"), page, &test, &settings);
        assert!(output.contains("1 passed, 0 failed"), "{locale}: {output}");
    }
}

#[test]
fn canadian_french_reads_dates_and_relative_dates_as_foundation_does() {
    let page = r#"import format
VStack {
    Text(formatDate(1720699800, "short")).id("short")
    Text(formatDate(1720699800, "medium")).id("medium")
    Text(formatDate(1720699800, "time")).id("time")
    Text(formatDate(1720699800, "dateTime")).id("both")
    Text(datePattern("hm", "fr_CA")).id("pattern")
    Text(relativeDate(1720699800, now: 1720707000)).id("past")
    Text(relativeDate(1720699800, now: 1720698540)).id("future")
}
"#;
    let test = r#"test "fr_CA" {
    expect(element("short").text == "2024-07-11")
    expect(element("medium").text == "11 juill. 2024")
    expect(element("time").text == "12:10")
    expect(element("both").text == "11 juill. 2024 à 12:10")
    expect(element("pattern").text == "h:mm_a")
    expect(element("past").text == "il y a 2 heures")
    expect(element("future").text == "dans 21 minutes")
}
"#
    .replace('_', "\u{202f}")
    .replace("fr\u{202f}CA", "fr_CA");
    let settings = [("LOOM_LOCALE", "fr_CA"), ("LOOM_TIMEZONE", "UTC")];
    let output = shown("fr-ca", page, &test, &settings);
    assert!(output.contains("1 passed, 0 failed"), "{output}");
}
