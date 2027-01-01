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

#[test]
fn the_code_editor_of_a_direct_page_takes_drafts_and_the_undo_of_the_menu() {
    let states = "width height contentHeight rows numbers fills boxes waves swatches notes pictures linked caret caretMoves selection completions completionFrame selected detail help helpFrame finding query found scrollY gutter listY"
        .split(' ').map(|name| format!("state {name} = 0\n")).collect::<String>();
    let page = shown(&format!("meta codeEditor = true\nstate text = \"\"\nstate editable = false\n{states}
        KeyEntry(text: text, selection: [0, 0]).id(\"key\").frame(width: 200, height: 300).onChange {{ emit(\"edit\", newValue) }}"), DIRECT);
    let editor = page.focus("key");
    let typing = || {
        let reply = page.ask(&[string("editing")]).unwrap();
        reply[28..44].chunks(4).map(|word| u32::from_le_bytes(word.try_into().unwrap())).collect::<Vec<_>>()
    };
    let part = |from, to| page.ask(&[string("editing"), editor.clone(), string("substring"), int(from), int(to)]).unwrap()[12..].to_vec();
    assert!(!page.allows(&editor, "undo:"));
    page.send(Some(&editor), &[int(14), string("´"), int(1), int(1)]).unwrap();
    assert_eq!((typing(), page.log()), (vec![1, 1, 0, 1], "´".into()));
    page.send(Some(&editor), &[int(12), string("é")]).unwrap();
    assert_eq!((typing(), page.log()), (vec![1, 1, u32::MAX, u32::MAX], "é".into()));
    page.send(Some(&editor), &[int(14), string("日本"), int(1), int(1), int(0), int(2)]).unwrap();
    assert_eq!((typing(), part(1, 9)), (vec![1, 3, 1, 3], "日本".as_bytes().to_vec()));
    page.send(Some(&editor), &[int(15)]).unwrap();
    assert_eq!((typing(), page.log()), (vec![1, 3, u32::MAX, u32::MAX], "é日本".into()));
    let frame = page.ask(&[string("editing"), editor.clone(), int(1), int(3)]).unwrap();
    let place: Vec<f64> = frame[..32].chunks(8).map(|side| f64::from_le_bytes(side.try_into().unwrap())).collect();
    assert_eq!((place[1], place[3]), (8., 19.));
    assert!(page.allows(&editor, "undo:"));
    page.command(&editor, "undo:");
    assert_eq!(page.log(), "é");
    let menu = || String::from_utf8_lossy(&page.ask(&[string("selectionMenu")]).unwrap()).into_owned();
    assert!(menu().contains("undo:") && menu().contains("redo:") && menu().contains("paste:") && !menu().contains("cut:"));
    page.command(&editor, "moveToBeginningOfParagraph:");
    assert_eq!(typing(), [0, 0, u32::MAX, u32::MAX]);
}
