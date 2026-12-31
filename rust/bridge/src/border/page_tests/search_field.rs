use super::{key_entry::*, people::{Field, REDUCED, RETURN, ease, head, iconed, moves, near, plain, value}, *};
use crate::mac_display::Shown;
use loom_runtime::layout::tree::Kind;

const SOURCE: &str = r#"state log = ""
state q = ""
state busy = false
state locked = false
VStack(spacing: 0) {
    SearchField("Find", text: $q, loading: busy).id("t").disabled(locked).onChange { log = log + newValue + "|" }
    Spacer()
}"#;

const TEXT: i64 = 1;
const BUSY: i64 = 2;
const LOCKED: i64 = 3;
const MIRRORED: i64 = 2;
const ESCAPE: i64 = 53;
const HOLDER: [f64; 4] = [116., 5., 69., 21.];

fn search(source: &str, flags: i64) -> Field { Field::of_kind(Kind::SearchField, source, flags, plain) }

fn focused() -> Field {
    let mut field = search(SOURCE, LAYERS);
    field.focus();
    field
}

fn holder(field: &Field) -> Shown { field.outer().parts.swap_remove(0) }

fn hint(field: &Field) -> Option<Shown> { holder(field).parts.into_iter().find(|part| part.kind == 9) }

fn magnifier(field: &Field) -> Shown { holder(field).parts.pop().unwrap() }

fn cross(field: &Field) -> Option<Shown> { field.outer().parts.into_iter().skip(1).find(|part| part.kind == 6) }

fn spinner(field: &Field) -> Option<Shown> { field.outer().parts.into_iter().find(|part| part.kind == 47) }

#[cfg(target_os = "macos")]
#[test]
fn an_idle_field_shows_the_magnifier_and_the_placeholder_in_the_middle() {
    let field = search(SOURCE, LAYERS);
    assert_eq!(field.draw().iter().map(|node| node.kind).collect::<Vec<_>>(), [4, 13]);
    let outer = field.outer();
    assert_eq!((outer.frame, outer.radii, outer.flags & 2), ([0., 0., 300., 30.], [15.; 4], 0));
    assert_eq!((holder(&field).frame, outer.parts.len()), (HOLDER, 1));
    let label = hint(&field).unwrap();
    assert_eq!((label.text.as_str(), label.args[0], label.color), ("Find", 13., field.token("secondary")));
    assert_eq!(label.frame, [143., 7., 40., 16.]);
    let icon = magnifier(&field);
    assert_eq!((icon.kind, icon.frame, icon.radii, icon.args[0]), (20, [116., 5., 20., 20.], field.token("grayIcon"), 1.5));
    assert!(!moves(&outer));
}

#[cfg(target_os = "macos")]
#[test]
fn the_keyboard_slides_the_placeholder_to_the_left_and_shows_the_cross() {
    let field = focused();
    let left = holder(&field);
    assert_eq!(left.frame, [10., 5., 69., 21.]);
    assert_eq!(head(&left, 5.).unwrap()[3..5], [0.1, 0.2]);
    let clear = cross(&field).unwrap();
    assert_eq!((clear.frame, clear.color[3], clear.parts[0].kind, clear.parts[0].color), ([274., 7., 16., 16.], 1., 20, field.token("grayIcon")));
    let fade = loom_motion::slide_curve(0.3);
    assert_eq!(head(&clear, 0.).unwrap()[3..5], [0.1, 0.3]);
    for time in [0.1, 0.15, 0.2, 0.3] {
        near(value(&left, 5., time), 106. * (1. - ease().progress(time - 0.1)));
        near(value(&clear, 0., time), fade.progress(time - 0.1));
    }
    assert!(hint(&field).is_some());
    field.render(1.);
    assert!(!moves(&field.outer()));
}

#[cfg(target_os = "macos")]
#[test]
fn a_typed_letter_hides_the_placeholder_and_moves_nothing() {
    let field = focused();
    field.render(1.);
    field.write("a");
    assert_eq!((hint(&field).is_none(), holder(&field).frame[0], cross(&field).is_some()), (true, 10., true));
    assert!(!moves(&field.outer()));
    field.write(" ");
    assert!(hint(&field).is_some());
    field.write("");
    assert!(hint(&field).is_some());
    assert_eq!(field.log(), "a||");
}

#[cfg(target_os = "macos")]
#[test]
fn a_text_from_the_document_opens_the_field_at_once() {
    let field = search(SOURCE, LAYERS);
    field.set(TEXT, string("cats"), 1.);
    assert_eq!((hint(&field).is_none(), holder(&field).frame[0], cross(&field).is_some()), (true, 10., true));
    assert!(!moves(&field.outer()));
    field.set(TEXT, string(""), 2.);
    assert_eq!((hint(&field).is_some(), holder(&field).frame, cross(&field).is_some()), (true, HOLDER, false));
    assert!(!moves(&field.outer()));
}

#[cfg(target_os = "macos")]
#[test]
fn a_search_under_way_turns_the_spinner_in_place_of_the_cross() {
    let mut field = search(SOURCE, LAYERS);
    field.set(BUSY, flag(true), 0.1);
    assert_eq!((spinner(&field).is_some(), cross(&field).is_some()), (false, false));
    field.focus();
    let fins = spinner(&field).unwrap();
    assert_eq!((fins.frame, fins.color, fins.flags), ([274., 6., 18., 18.], field.token("text"), 12));
    assert!(cross(&field).is_none());
    field.set(BUSY, flag(false), 1.);
    assert_eq!((spinner(&field).is_some(), cross(&field).map(|cross| moves(&cross))), (false, Some(false)));
}

#[cfg(target_os = "macos")]
#[test]
fn leaving_an_empty_field_slides_the_placeholder_back_and_a_query_stays() {
    let field = focused();
    field.render(1.);
    field.leave(1.);
    let back = holder(&field);
    assert_eq!((back.frame, cross(&field).is_some()), (HOLDER, false));
    for time in [1., 1.1, 1.2] { near(value(&back, 5., time), -106. * (1. - ease().progress(time - 1.))); }
    let field = focused();
    field.render(1.);
    field.write("cats");
    field.leave(1.);
    assert_eq!((holder(&field).frame[0], hint(&field).is_none(), cross(&field).is_some()), (10., true, true));
}

#[cfg(target_os = "macos")]
#[test]
fn a_slide_turns_back_from_where_it_is_shown() {
    let field = focused();
    let shown = 10. + value(&holder(&field), 5., 0.15).unwrap();
    field.render(0.15);
    field.leave(0.15);
    let back = holder(&field);
    near(value(&back, 5., 0.15).map(|by| back.frame[0] + by), shown);
    near(value(&back, 5., 0.35).map(|by| back.frame[0] + by), 116.);
}

#[cfg(target_os = "macos")]
#[test]
fn reduced_motion_moves_and_fades_nothing() {
    let mut field = search(SOURCE, LAYERS | REDUCED);
    field.focus();
    assert_eq!((holder(&field).frame[0], cross(&field).is_some(), moves(&field.outer())), (10., true, false));
}

#[cfg(target_os = "macos")]
#[test]
fn themed_icons_keep_their_size_and_only_the_magnifier_takes_the_tint() {
    let mut field = Field::of_kind(Kind::SearchField, SOURCE, LAYERS, iconed);
    field.focus();
    let (icon, clear) = (magnifier(&field), cross(&field).unwrap());
    assert_eq!((icon.kind, icon.text.as_str(), icon.flags, icon.frame), (45, "icon.searchField", 2, [14., 9., 13., 13.]));
    let image = &clear.parts[0];
    assert_eq!((image.kind, image.text.as_str(), image.flags, image.frame), (45, "icon.searchClear", 2, [277., 9., 13., 13.]));
    let tinted = SOURCE.replace(".id(\"t\")", ".tint(\"#ff0000\").id(\"t\")");
    let mut field = Field::of_kind(Kind::SearchField, &tinted, LAYERS, iconed);
    let red = [1., 0., 0., 1.];
    assert_eq!((magnifier(&field).flags, magnifier(&field).color, hint(&field).unwrap().color), (3, red, red));
    field.focus();
    assert_eq!(cross(&field).unwrap().parts[0].flags, 2);
    let mut field = search(&tinted, LAYERS);
    field.focus();
    assert_eq!((magnifier(&field).radii, cross(&field).unwrap().parts[0].color), (red, field.token("grayIcon")));
}

#[cfg(target_os = "macos")]
#[test]
fn a_page_read_from_the_right_keeps_the_magnifier_on_the_left() {
    let mut field = search(SOURCE, LAYERS | MIRRORED);
    field.focus();
    assert_eq!((holder(&field).frame[0], cross(&field).unwrap().frame[0]), (10., 274.));
}

#[cfg(target_os = "macos")]
#[test]
fn a_field_without_chrome_draws_only_its_text() {
    let mut field = search(&SOURCE.replace("loading: busy", "loading: busy, chrome: false"), LAYERS);
    field.set(BUSY, flag(true), 0.1);
    field.focus();
    assert_eq!(field.draw().iter().map(|node| node.kind).collect::<Vec<_>>(), [13]);
}

#[cfg(target_os = "macos")]
#[test]
fn a_locked_field_closes_and_takes_no_press() {
    let field = focused();
    field.set(LOCKED, flag(true), 1.);
    assert_eq!((holder(&field).frame[0], cross(&field).is_some()), (116., false));
    field.click(150., 15.);
    assert_eq!(holder(&field).frame[0], 116.);
}

#[cfg(target_os = "macos")]
#[test]
fn a_press_opens_the_field_and_places_the_native_text() {
    let mut field = Field::of_kind(Kind::SearchField, SOURCE, LAYERS, iconed);
    let idle = field.state();
    assert_eq!((idle.enabled, idle.focused, idle.open, idle.hint, idle.text.as_str()), (true, false, false, true, ""));
    field.click(150., 15.);
    let open = field.state();
    assert_eq!((open.focused, open.open, open.hint, open.editor), (true, true, true, [33., 7., 239., 21.]));
    assert_eq!(holder(&field).frame[0], 10.);
    field.write("cats");
    field.leave(0.1);
    let left = field.state();
    assert_eq!((left.focused, left.open, left.hint, left.text.as_str()), (false, true, false, "cats"));
    field.click(18., 15.);
    let again = field.state();
    assert_eq!((again.focused, again.text.as_str(), field.log().as_str()), (true, "cats", "cats|"));
    field.focus();
    field.write("");
    field.leave(0.1);
    assert_eq!((field.state().open, field.log().as_str()), (false, "cats||"));
}

#[cfg(target_os = "macos")]
#[test]
fn a_press_on_the_cross_clears_the_query_and_then_closes_the_field() {
    let field = focused();
    field.write("cats");
    field.click(262., 15.);
    assert_eq!(field.log(), "cats|");
    field.press(282., 15.);
    field.release(200., 15.);
    assert_eq!(field.log(), "cats|");
    field.click(282., 15.);
    let cleared = field.state();
    assert_eq!((field.log().as_str(), cleared.focused, cleared.open, cleared.text.as_str()), ("cats||", true, true, ""));
    field.click(282., 15.);
    assert_eq!((holder(&field).frame[0], cross(&field).is_some(), field.state().focused), (116., false, false));
    assert_eq!(field.log(), "cats||");
}

#[cfg(target_os = "macos")]
#[test]
fn a_press_on_the_cross_of_a_left_field_clears_it_and_then_closes_it() {
    let field = focused();
    field.write("cats");
    field.leave(0.1);
    field.click(282., 15.);
    let cleared = field.state();
    assert_eq!((field.log().as_str(), cleared.focused, cleared.open), ("cats||", false, true));
    field.click(282., 15.);
    assert_eq!((field.log().as_str(), field.state().open), ("cats||", false));
}

#[cfg(target_os = "macos")]
#[test]
fn a_press_on_the_spinner_clears_the_query() {
    let field = focused();
    field.write("cats");
    field.set(BUSY, flag(true), 0.1);
    field.click(283., 15.);
    assert_eq!((field.log().as_str(), field.state().focused, spinner(&field).is_some()), ("cats||", true, true));
}

#[cfg(target_os = "macos")]
#[test]
fn a_locked_field_keeps_its_query_and_gives_the_keyboard_back() {
    let field = focused();
    field.write("cats");
    field.set(LOCKED, flag(true), 0.1);
    let locked = field.state();
    assert_eq!((locked.enabled, locked.focused, locked.text.as_str()), (false, false, "cats"));
    field.click(282., 15.);
    field.click(150., 15.);
    assert_eq!((field.log().as_str(), field.state().focused), ("cats|", false));
    field.set(LOCKED, flag(false), 0.1);
    field.click(150., 15.);
    assert_eq!((field.state().enabled, field.state().focused, field.state().text.as_str()), (true, true, "cats"));
    let field = search(SOURCE, LAYERS);
    field.press(150., 15.);
    for locked in [true, false] { field.set(LOCKED, flag(locked), 0.1); }
    field.release(150., 15.);
    assert_eq!((field.state().focused, field.state().open), (false, false));
}

#[cfg(target_os = "macos")]
#[test]
fn a_query_is_one_line_without_blanks_around_it() {
    let field = focused();
    for blank in [" ", "\u{3000}", "\n"] {
        field.write(blank);
        assert_eq!((field.state().text.as_str(), field.state().hint, field.log().as_str()), ("", true, ""));
    }
    field.write("one two ");
    assert_eq!((field.state().text.as_str(), field.log().as_str()), ("one two ", "one two|"));
    field.write("one two  ");
    assert_eq!((field.state().text.as_str(), field.log().as_str()), ("one two  ", "one two|"));
}

#[cfg(target_os = "macos")]
#[test]
fn escape_clears_and_closes_and_return_hands_the_query_over() {
    let field = focused();
    field.write("cats");
    assert!(field.key(RETURN));
    assert_eq!((field.log().as_str(), field.state().focused), ("cats|", true));
    assert!(field.key(ESCAPE));
    let closed = field.state();
    assert_eq!((closed.focused, closed.open, closed.text.as_str(), field.log().as_str()), (false, false, "", "cats||"));
    let mut field = search(&SOURCE.replace(".disabled(locked)", ".disabled(locked).onTap { log = log + \"find \" + q }"), LAYERS);
    field.focus();
    field.write("cats");
    assert!(field.key(RETURN));
    assert_eq!((field.log().as_str(), field.state().focused), ("cats|find cats", true));
}

#[cfg(target_os = "macos")]
#[test]
fn a_field_that_leaves_the_page_closes() {
    let source = SOURCE.replace("    SearchField(", "    if !busy { SearchField(").replace("+ \"|\" }", "+ \"|\" } }").replace("loading: busy", "loading: locked");
    let mut field = search(&source, LAYERS);
    field.focus();
    assert!(field.state().focused);
    field.set(BUSY, flag(true), 0.1);
    assert!(!field.find(Kind::SearchField));
    field.set(BUSY, flag(false), 0.1);
    assert!(field.find(Kind::SearchField));
    assert_eq!((field.state().focused, field.state().open), (false, false));
}

#[cfg(target_os = "macos")]
#[test]
fn a_field_at_rest_asks_for_no_frames() {
    let field = search(SOURCE, LAYERS);
    assert_eq!(field.frames(1.), Vec::<f64>::new());
    let field = focused();
    assert!(field.frames(0.1).iter().all(|&at| at < 0.5));
    assert_eq!(field.frames(1.), Vec::<f64>::new());
}
