use super::key_entry::{Page, flag, string};
use super::*;

const DIRECT: i64 = 1 << 25;
const KEY: &str = r#"state log = ""
state text = "12"
state marks = [2, 2]
state locked = false
KeyEntry(text: text, selection: marks).id("key").disabled(locked).frame(width: 200, height: 30).onChange { text = newValue.text ?? text; log = log + newValue.kind + ":" + (newValue.text ?? newValue.name ?? "") + " " }"#;

fn shown(source: &str, flags: i64) -> Page {
    let page = Page::open(source, flags);
    page.set(3, flag(false));
    page
}

fn spoken(page: &Page) -> String {
    let surface = crate::page::SpokenSurface { bounds: crate::scroll::ControlRect { x: 0., y: 0., width: 300., height: 480. }, shown: 0., slide: u32::MAX };
    String::from_utf8_lossy(&read(crate::page::spoken_tree(page.0, false, surface, f64::NAN, f64::NAN, u64::MAX))).into_owned()
}

fn editable(page: &Page) -> usize {
    let reply = page.ask(&[string("editing")]).unwrap();
    u32::from_le_bytes(reply[8..12].try_into().unwrap()) as usize
}

#[test]
fn direct_key_entry_is_an_editor_of_the_direct_page() {
    let page = shown(KEY, DIRECT);
    page.focus("key");
    assert!(editable(&page) > 48);
    let reply = page.ask(&[string("editing")]).unwrap();
    let body: Vec<u32> = reply[20..48].chunks(4).map(|word| u32::from_le_bytes(word.try_into().unwrap())).collect();
    assert_eq!(body, [0, 0, 0, 0, u32::MAX, u32::MAX, 0]);
    let old = shown(KEY, 0);
    old.focus("key");
    assert!(editable(&old) <= 48);
}

#[test]
fn direct_key_entry_takes_typing_paste_and_speaks_its_text() {
    let page = shown(KEY, DIRECT);
    let editor = page.focus("key");
    assert_eq!(page.send(Some(&editor), &[int(11), int(0), string("3"), int(0)]).unwrap()[4] & 1, 0);
    assert_eq!(page.send(Some(&editor), &[int(12), string("3")]).unwrap()[4] & 1, 1);
    assert!(page.paste(&editor, "45\n6").is_some());
    assert!(page.command(&editor, "moveLeft:").is_some());
    assert!(page.log().ends_with("insert:3 paste:45\n6 command:left "), "{}", page.log());
}

#[test]
fn direct_key_entry_copies_a_long_selection_and_a_locked_one_takes_no_text() {
    let text = "line of code\n".repeat(2000);
    let source = KEY.replace(r#""12""#, &format!("{text:?}")).replace("[2, 2]", "[5, 25000]");
    let page = shown(&source, DIRECT);
    let editor = page.focus("key");
    assert_eq!(page.command(&editor, "copy:"), Some(Some(text[5..25000].to_owned())));
    assert!(spoken(&page).contains(&text));
    page.set(3, flag(true));
    let before = page.log();
    assert!(page.paste(&editor, "7").is_some());
    assert_eq!(page.command(&editor, "cut:"), Some(None));
    assert_eq!(page.log(), before);
    assert_eq!(page.command(&editor, "copy:"), Some(Some(text[5..25000].to_owned())));
}
