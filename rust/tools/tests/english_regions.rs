#![forbid(unsafe_code)]

use std::{fs, process::Command};

fn shown(name: &str, cases: &[(&str, &str)]) -> String {
    let folder = std::env::temp_dir().join(format!("loom-english-{name}-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let mut page = String::from("VStack {\n");
    let mut test = String::from("test \"regions\" {\n");
    for (index, (expression, expected)) in cases.iter().enumerate() {
        page.push_str(&format!("    Text({expression}).id(\"c{index}\")\n"));
        test.push_str(&format!(
            "    expect(element(\"c{index}\").text == \"{expected}\")\n"
        ));
    }
    page.push_str("}\n");
    test.push_str("}\n");
    let path = folder.join("page.loom");
    fs::write(&path, page).unwrap();
    fs::write(path.with_extension("test.loom"), test).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_loom-tools"))
        .arg("test")
        .arg(&path)
        .output()
        .unwrap();
    fs::remove_dir_all(&folder).unwrap();
    String::from_utf8(output.stdout).unwrap() + &String::from_utf8(output.stderr).unwrap()
}

#[test]
fn english_with_a_measured_region_reads_as_foundation_does() {
    let medium = |locale: &str| {
        format!(r#"formatDate(1710498030, ["style": "medium"], "{locale}", "UTC")"#)
    };
    let (russia, korea, cyprus) = (medium("en-RU"), medium("en-KR"), medium("en-CY"));
    let output = shown(
        "measured",
        &[
            (&russia, "15 Mar 2024"),
            (
                r#"formatDate(1710498030, ["style": "short"], "en-RU", "UTC")"#,
                "15.03.2024",
            ),
            (r#"datePattern("jm", "en_RU")"#, "HH:mm"),
            (r#"datePattern("Md", "en_RU")"#, "dd.MM"),
            (r#"datePattern("MMdd", "en_RU")"#, "dd/MM"),
            (r#"datePattern("MEd", "en_RU")"#, "EEE, dd.MM"),
            (r#"formatPercent(12.34, 0, "en_RU")"#, "1\u{a0}234\u{a0}%"),
            (&korea, "Mar 15, 2024"),
            (&cyprus, "15 Mar 2024"),
            (r#"datePattern("jm", "en_MY")"#, "h:mm\u{202f}a"),
        ],
    );
    assert!(output.contains("1 passed"), "{output}");
}

#[test]
fn english_with_an_unmeasured_region_is_refused() {
    let output = shown(
        "unmeasured",
        &[(
            r#"formatDate(1710498030, ["style": "medium"], "en-FR", "UTC")"#,
            "15 Mar 2024",
        )],
    );
    assert!(output.contains("locale formatter"), "{output}");
}
