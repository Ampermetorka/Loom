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
