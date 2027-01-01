use super::*;

const SECRET: &str = r#"CodeField(count: 3).secretField(name).onChange { if newValue.length == 3 { ready = true } }.onTap { sent += "submitted;" }"#;
const OTHER: &str = r#"TextField("Other").onTap { sent += "other ran;" }"#;

fn entered(direct: bool, command: i64, before: &str, field: &str) -> String {
    use Input::{Bool, Int, List, Text};
    install_field_host();
    let id = open(&format!(
        r#"state sent = ""
        state ready = false
        state name = "code"
        state code = ""
        VStack {{
            {before}
            {field}
        }}"#
    ));
    find::<PageHandle>(id).unwrap().lock().unwrap().as_mut().unwrap().display_link = direct;
    type_field(id, Typed::Focus(Some(0), None));
    let mut surface = small_surface(1.);
    surface[5] = Int(0);
    let event = [Int(command), Text("123")];
    let place = [Int(100), Int(80), Int(0), Bool(true)];
    let packet = [List(&surface), List(&[]), List(&place), List(&[List(&event)])];
    let answer = dispatch(id, Some(&[b"LPI1", &written(&packet)[..]].concat()));
    assert_eq!(answer.state, crate::DONE, "{before} {field}");
    let data = find::<Vec<u8>>(answer.id).unwrap().to_vec();
    assert!(crate::free(answer.id));
    let sent = crate::with_page_snapshot(id, |s| s.session.values().text(s.session.state()[0]).unwrap().to_string()).unwrap();
    assert!(crate::free(id));
    format!("{}|{sent}", told_things(&data))
}

const HOST_FOCUS: bool = cfg!(target_os = "macos");
const RENDERER: [&str; 2] = ["0 1 123|submitted;", "1 1 123|submitted;"];
const DIRECT: [&str; 2] = if HOST_FOCUS {
    [
        "0 5 name=code text=123|submitted;",
        "1 5 name=code text=123|submitted;",
    ]
} else {
    RENDERER
};
const LEGACY: [&str; 2] = if HOST_FOCUS {
    ["0 1 123|", "1 1 123|"]
} else {
    RENDERER
};

#[test]
fn a_finished_code_follows_its_field_when_on_change_moves_it() {
    let text_field = format!("if ready {{ {OTHER} }}");
    let tappable = r#"if ready { Rect().frame(height: 10).onTap { sent += "row got \(x);" } }"#;
    let code_field = r#"if ready { CodeField(count: 3).secretField("second").onTap { sent += "second ran;" } }"#;
    let shape = r#"if ready { Rect().frame(height: 10) }"#;
    let ordinary = r#"CodeField(count: 3, code: $code).onChange { if code == "123" { ready = true } }.onTap { sent += code }"#;
    for command in [12, 13] {
        for (direct, [first, second]) in [(true, DIRECT), (false, LEGACY)] {
            let enter = |before| entered(direct, command, before, SECRET);
            for before in [text_field.as_str(), tappable, shape] {
                assert_eq!(enter(before), first, "{command} {direct} {before}");
            }
            assert_eq!(enter(code_field), second, "{command} {direct}");
            let expected = if HOST_FOCUS && !direct {
                "0 1 123|"
            } else {
                "|123"
            };
            let sent = entered(direct, command, &text_field, ordinary);
            assert_eq!(sent, expected, "{command} {direct}");
        }
    }
}

#[test]
fn a_finished_code_is_dropped_when_on_change_replaces_or_renames_its_field() {
    let replaced = format!("if ready {{ {OTHER} }} else {{ {SECRET} }}");
    let renamed = SECRET.replace("ready = true", "name = \"second\"");
    let removed = format!("if !ready {{ {SECRET} }}");
    for command in [12, 13] {
        for field in [&replaced, &renamed, &removed] {
            assert_eq!(entered(true, command, "", field), "|", "{command} {field}");
        }
    }
}

#[test]
fn a_finished_code_is_still_sent_when_on_change_disables_its_field() {
    let disabled = format!("{SECRET}.disabled(ready)");
    for command in [12, 13] {
        for (direct, [first, _]) in [(true, DIRECT), (false, LEGACY)] {
            let sent = entered(direct, command, "", &disabled);
            assert_eq!(sent, first, "{command} {direct}");
        }
    }
}

#[test]
fn a_return_in_a_moved_secret_text_field_still_submits_it_once() {
    use Input::{Bool, Int, List, Null, Text};
    install_field_host();
    let id = open(&format!(
        r#"state sent = ""
        state ready = false
        VStack {{
            if ready {{ {OTHER} }}
            TextField("Word").secure().secretField("word").onChange {{ ready = true }}.onTap {{ sent += "submitted;" }}
        }}"#
    ));
    find::<PageHandle>(id).unwrap().lock().unwrap().as_mut().unwrap().display_link = true;
    type_field(id, Typed::Focus(Some(0), None));
    let mut surface = small_surface(1.);
    surface[5] = Int(0);
    let mut enter = |event: &[Input<'_>]| {
        let place = [Int(100), Int(80), Int(0), Bool(true)];
        let packet = [List(&surface), List(&[]), List(&place), List(&[List(event)])];
        let answer = dispatch(id, Some(&[b"LPI1", &written(&packet)[..]].concat()));
        assert_eq!(answer.state, crate::DONE, "{event:?}");
        let data = find::<Vec<u8>>(answer.id).unwrap().to_vec();
        assert!(crate::free(answer.id));
        told_things(&data)
    };
    assert_eq!(enter(&[Int(12), Text("abc")]), "");
    assert_eq!(enter(&[Int(11), Int(36), Null, Int(0)]), "0 5 name=word text=abc");
    let sent = crate::with_page_snapshot(id, |s| s.session.values().text(s.session.state()[0]).unwrap().to_string()).unwrap();
    assert_eq!(sent, "submitted;");
    assert!(crate::free(id));
}
