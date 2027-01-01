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
