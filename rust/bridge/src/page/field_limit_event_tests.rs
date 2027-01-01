use super::*;

fn page(source: &str) -> u64 {
    install_field_host();
    open(&format!("state name = \"\"\nstate told = \"\"\n{source}"))
}

fn key(id: u64, code: u16, letter: Option<&str>, flags: u32) {
    type_field(id, Typed::Key { code, letter, flags });
}

fn state(id: u64, slot: usize) -> String {
    crate::with_page_snapshot(id, |s| s.session.values().text(s.session.state()[slot]).unwrap().to_string()).unwrap()
}

#[test]
fn the_page_hears_every_cut_wherever_the_caret_is_left() {
    let id = page(r#"TextField("Name", text: $name).limit(3).onChange { told = told + "c" }.onLimit { told = told + "L" }.frame(width: 200)"#);
    type_field(id, Typed::Focus(Some(0), None));
    type_field(id, Typed::Text("abc"));
    assert_eq!(state(id, 1), "c");
    type_field(id, Typed::Text("d"));
    assert_eq!((state(id, 0).as_str(), state(id, 1).as_str()), ("abc", "cL"));
    type_field(id, Typed::Text("e"));
    assert_eq!(state(id, 1), "cLL");
    type_field(id, Typed::Select([1, 1]));
    type_field(id, Typed::Text("x"));
    assert_eq!((state(id, 0).as_str(), state(id, 1).as_str()), ("axb", "cLLcL"));
    assert!(crate::free(id));
}

#[test]
fn a_paste_past_the_limit_is_heard_after_the_change() {
    let id = page(r#"TextField("Name", text: $name).limit(3).onChange { told = told + name }.onLimit { told = told + "!" }.frame(width: 200)"#);
    type_field(id, Typed::Focus(Some(0), None));
    type_field(id, Typed::Paste("abcdef"));
    assert_eq!(state(id, 1), "abc!");
    assert!(crate::free(id));
}

#[test]
fn a_text_the_page_sets_over_the_limit_is_not_a_cut() {
    let id = page(r#"TextField("Name", text: $name).limit(3).id("field").onTap { name = "abcdef" }.onLimit { told = told + "L" }.frame(width: 200)"#);
    type_field(id, Typed::Focus(Some(0), None));
    key(id, 36, None, 0);
    assert_eq!((state(id, 0).as_str(), state(id, 1).as_str()), ("abcdef", ""));
    assert!(crate::free(id));
}

#[test]
fn a_secret_field_is_heard_and_gives_nothing_of_the_text() {
    let id = page(r#"TextField("Password").secretField("name").limit(3).onChange { told = told + "c" }.onLimit { told = told + "L" }.frame(width: 200)"#);
    type_field(id, Typed::Focus(Some(0), None));
    type_field(id, Typed::Text("secret"));
    assert_eq!((state(id, 0).as_str(), state(id, 1).as_str()), ("", "cL"));
    assert!(crate::free(id));
}
