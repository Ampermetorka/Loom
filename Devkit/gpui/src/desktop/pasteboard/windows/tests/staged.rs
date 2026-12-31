use super::{
    super::{
        Board, System, Turn,
        bitmap::{self, MAXIMUM_PIXELS},
        files::encode_files,
        html::encode_html,
        staged::{Copy, Desk, Picture},
        text::encode_unicode,
        types::{self, CONCEALED, FILE_NAMES, FILE_URL, HTML, JPEG, PNG, RTF, STRING, URL},
    },
    Fake, board, finish, held, hold,
};
use std::time::{Duration, Instant};

const RICH: &str = "TelegramRichTextMessagePboardType";
const MARKS: [&str; 3] = ["ExcludeClipboardContentFromMonitorProcessing", "CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"];
const SIGNATURE: [u8; 8] = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];

fn desk<'a>(board: &'a Board<Fake>, copy: &'a mut Copy) -> Desk<'a, Fake> {
    Desk { board, copy }
}

fn another(board: &Board<Fake>, parts: &[(&str, &[u8])]) {
    hold(board, parts);
    board.system.state().sequence += 1;
}

fn theirs(board: &Board<Fake>) {
    another(board, &[("CF_UNICODETEXT", &encode_unicode("theirs"))]);
}

fn takes(board: &Board<Fake>) {
    let text = board.format("CF_UNICODETEXT").unwrap();
    board.system.state().taken = Some(vec![(text, encode_unicode("theirs"))]);
}

fn names(board: &Board<Fake>) -> Vec<String> {
    board.formats()
}

fn marked(board: &Board<Fake>) -> bool {
    held(board, MARKS[0]) == Some(vec![0]) && held(board, MARKS[1]) == Some(vec![0; 4]) && held(board, MARKS[2]) == Some(vec![0; 4])
}

#[test]
fn pasteboard_types_map_to_windows_formats_in_order() {
    assert_eq!(types::formats(STRING), Some(&["CF_UNICODETEXT", "CF_TEXT"][..]));
    assert_eq!(types::formats(PNG), Some(&["PNG", "CF_DIBV5", "CF_DIB"][..]));
    assert_eq!(types::formats("public.jpeg"), Some(&["JFIF", "image/jpeg"][..]));
    assert_eq!(types::format(FILE_URL), Some("CF_HDROP"));
    assert_eq!(types::format(FILE_NAMES), Some("CF_HDROP"));
    assert_eq!(types::format(RICH), Some(RICH));
    assert_eq!(types::kinds("CF_HDROP"), [FILE_NAMES, FILE_URL]);
    assert_eq!(types::kinds("CF_DIBV5"), [PNG]);
    assert_eq!(types::kinds(MARKS[0]), [CONCEALED]);
    assert!(types::kinds(MARKS[1]).is_empty() && types::kinds(MARKS[2]).is_empty());
    for name in ["", "bad\nname", &"a".repeat(256)] {
        assert_eq!(types::format(name), None);
    }
}

#[test]
fn listing_types_reads_nothing() {
    let (board, mut copy) = (board(), Copy::default());
    hold(&board, &[("PNG", &[1]), ("HTML Format", &[1]), (RICH, &[1]), ("CF_HDROP", &[1]), ("Ole Private Data", &[1])]);
    let desk = desk(&board, &mut copy);
    assert_eq!(desk.kinds(), [PNG, HTML, RICH, FILE_NAMES, FILE_URL, "Ole Private Data"]);
    assert!(desk.has_picture() && !desk.has_text());
    assert_eq!(board.system.state().reads, 0);
}

#[test]
fn a_drive_path_does_not_advertise_a_link() {
    let (board, mut copy) = (board(), Copy::default());
    let path = r"C:\Users\A\report.txt";
    another(&board, &[("CF_UNICODETEXT", &encode_unicode(path))]);
    let desk = desk(&board, &mut copy);
    assert_eq!(desk.kinds(), [STRING]);
    assert_eq!(desk.available(&[URL, STRING]), Some(STRING));
    assert_eq!(desk.text(URL), None);
    assert_eq!(desk.text(STRING).as_deref(), Some(path));
}

#[test]
fn format_priority_and_ownership_change() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    desk.declare(&[URL, STRING]);
    desk.add(&[PNG, PNG]);
    assert_eq!(desk.available(&[URL, STRING, PNG]), None);
    assert!(desk.set(URL, Some(b"https://example.org/")));
    assert!(desk.set(STRING, Some(b"website")));
    assert!(desk.set(PNG, Some(&[1, 2, 3])));
    assert!(desk.has_picture());
    assert_eq!(desk.available(&[HTML, PNG, STRING]), Some(PNG));
    assert_eq!(desk.available(&[STRING, URL]), Some(STRING));
    assert_eq!(desk.text(STRING).as_deref(), Some("website"));
    assert_eq!(desk.text(URL).as_deref(), Some("https://example.org/"));
    assert_eq!(desk.data(PNG), Some(vec![1, 2, 3]));
    assert!(!desk.set(STRING, Some(&[0xff])));
    another(&board, &[("CF_UNICODETEXT", &encode_unicode("another app"))]);
    assert!(!desk.set(PNG, Some(&[4])));
    assert_eq!(desk.kinds(), [STRING]);
    assert_eq!(desk.text(STRING).as_deref(), Some("another app"));
    assert!(desk.write(&[(STRING, b"replacement")]));
    assert_eq!(desk.data(PNG), None);
}

#[test]
fn a_concealed_password_carries_the_privacy_marks_in_one_copy() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    desk.declare(&[STRING, CONCEALED]);
    assert!(desk.kinds().contains(&CONCEALED.into()) && marked(&board));
    assert!(desk.set(STRING, Some(b"s3cr3t!")));
    assert_eq!(desk.text(STRING).as_deref(), Some("s3cr3t!"));
    assert!(marked(&board));
    assert!(desk.set(CONCEALED, Some(b"s3cr3t!")));
    assert_eq!(desk.text(STRING).as_deref(), Some("s3cr3t!"));
    assert_eq!(desk.text(CONCEALED).as_deref(), Some("s3cr3t!"));
    assert!(marked(&board));
    another(&board, &[("CF_UNICODETEXT", &encode_unicode("from-manager")), (MARKS[0], &[0])]);
    assert!(desk.kinds().contains(&CONCEALED.into()));
    assert_eq!(desk.text(STRING).as_deref(), Some("from-manager"));
}

#[test]
fn concealed_copies_keep_their_marks_across_failed_writes_and_other_copies() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    let fail = |lost: bool| board.system.state().lost = lost;
    for case in 0..6 {
        assert!(desk.write(&[(STRING, b"open")]));
        assert_eq!(held(&board, MARKS[0]), None);
        match case {
            0 => {
                fail(true);
                desk.declare(&[STRING, CONCEALED]);
            }
            1 => {
                desk.declare(&[STRING]);
                fail(true);
                desk.add(&[CONCEALED]);
            }
            2 => {
                desk.declare(&[STRING]);
                fail(true);
                assert!(!desk.set(CONCEALED, Some(b"s3cr3t!")));
            }
            3 => {
                desk.declare(&[STRING, CONCEALED]);
                another(&board, &[]);
            }
            4 => {
                desk.declare(&[STRING]);
                another(&board, &[]);
                desk.add(&[CONCEALED]);
            }
            _ => {
                another(&board, &[]);
                fail(true);
                assert!(!desk.set(CONCEALED, Some(b"s3cr3t!")));
            }
        }
        fail(false);
        assert!(desk.set(STRING, Some(b"s3cr3t!")), "case {case}");
        assert_eq!(desk.text(STRING).as_deref(), Some("s3cr3t!"));
        assert!(marked(&board), "case {case}");
    }
    desk.declare(&[STRING]);
    fail(true);
    desk.add(&[CONCEALED]);
    fail(false);
    desk.add(&[CONCEALED]);
    assert_eq!(held(&board, MARKS[0]), Some(vec![0]));
}

#[test]
fn one_copy_is_one_change_with_all_its_formats_and_falls_back_to_plain_text() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    let parts: [(&str, &[u8]); 3] = [(HTML, b"<b>hi</b>"), (RTF, b"rtf"), (STRING, b"hi")];
    let concealed = [&parts[..], &[(CONCEALED, b"hi")]].concat();
    let plain = ["HTML Format", "Rich Text Format", "CF_UNICODETEXT"];
    let marks = [&MARKS[..], &plain[..], &[CONCEALED]].concat();
    for (contents, formats) in [(&parts[..], &plain[..]), (&concealed[..], &marks[..])] {
        let count = board.sequence();
        assert!(desk.write(contents));
        assert_eq!(board.sequence(), count + 1);
        assert_eq!(names(&board), formats);
        assert_eq!(desk.text(STRING).as_deref(), Some("hi"));
        assert_eq!(desk.text(HTML).as_deref(), Some("<b>hi</b>"));
    }
    assert!(!desk.write(&[(URL, b"javascript:alert(1)"), (STRING, b"text")]));
    assert_eq!(names(&board), ["CF_UNICODETEXT"]);
    board.system.state().fails = board.format("Rich Text Format");
    assert!(desk.write(&parts));
    assert_eq!(names(&board), ["CF_UNICODETEXT"]);
    assert_eq!(desk.text(STRING).as_deref(), Some("hi"));
    board.system.state().fails = None;
    let count = board.sequence();
    assert!(desk.write(&[(STRING, b"next")]));
    assert_eq!(board.sequence(), count + 1);
    board.system.state().contention = usize::MAX;
    assert!(!desk.write(&parts));
    assert_eq!(board.turn(true), Turn::Over);
    board.system.state().contention = 0;
    assert_eq!(desk.text(STRING).as_deref(), Some("next"));
    assert!(!names(&board).contains(&"HTML Format".into()));
}

#[test]
fn a_copy_and_a_read_give_up_while_another_program_keeps_the_clipboard() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    theirs(&board);
    board.system.state().busy_until = Some(Instant::now() + Duration::from_secs(3600));
    assert_eq!(finish(&board, || Some(desk.write(&[(HTML, b"<b>hi</b>"), (STRING, b"hi")]))), None);
    assert_eq!(finish(&board, || desk.text(STRING)), None);
    assert_eq!(finish(&board, || desk.data(PNG)), None);
    board.system.state().busy_until = Some(Instant::now() + Duration::from_millis(150));
    assert_eq!(finish(&board, || desk.text(STRING)).as_deref(), Some("theirs"));
}

#[cfg(target_os = "windows")]
#[test]
fn a_copy_of_the_app_is_one_change_and_waits_for_a_busy_clipboard() {
    use super::super::host::Host;

    thread_local!(static APP: Board<Fake> = board());
    let host = Host(&APP);
    let call = |cancelled: bool, attempt: &dyn Fn() -> bool| {
        let mut result = false;
        while APP.with(|board| board.turn(cancelled)) == Turn::Try {
            result = attempt();
        }
        result
    };
    let declare = |kinds: &[&str]| call(false, &|| host.declare_types(kinds.iter().copied().map(String::from).collect()) < usize::MAX);
    let set = |kind: &str, data: &[u8]| call(false, &|| host.set_data(Some(data.to_vec()), kind));
    let copy = |parts: &[(&str, &[u8])]| {
        assert!(declare(&parts.iter().map(|(kind, _)| *kind).collect::<Vec<_>>()));
        parts.iter().fold(true, |whole, (kind, data)| set(kind, data) && whole)
    };
    let busy = |time| APP.with(|board| board.system.state().busy_until = Some(Instant::now() + Duration::from_millis(time)));
    let state = || APP.with(|board| (board.sequence(), names(board)));
    let text = || APP.with(|board| held(board, "CF_UNICODETEXT"));
    let parts: [(&str, &[u8]); 4] = [(HTML, b"<b>hi</b>"), (RTF, b"rtf"), (STRING, b"hi"), (RICH, &[0, 0xff, 1])];
    let formats = ["HTML Format", "Rich Text Format", "CF_UNICODETEXT", RICH].map(String::from);
    for time in [0, 50, 150] {
        APP.with(theirs);
        let count = state().0;
        busy(time);
        assert!(copy(&parts), "{time} ms");
        assert_eq!(state(), (count + 1, formats.to_vec()), "{time} ms");
    }

    APP.with(theirs);
    let (before, start) = (state(), Instant::now());
    busy(3_600_000);
    assert!(!copy(&parts));
    assert!(start.elapsed() < Duration::from_secs(1));
    busy(0);
    assert_eq!((state(), text()), (before.clone(), Some(encode_unicode("theirs"))));

    assert!(declare(&[STRING]));
    busy(3_600_000);
    assert_eq!(APP.with(|board| board.turn(false)), Turn::Try);
    assert!(!host.set_data(Some(b"cancelled".to_vec()), STRING));
    assert!(!call(true, &|| unreachable!()));
    busy(0);
    assert_eq!(state(), before);
    assert!(set(HTML, b"<b>next</b>"));
    assert_eq!(state().1, ["HTML Format"]);

    assert!(copy(&[(STRING, b"s3cr3t!"), (CONCEALED, b"s3cr3t!")]));
    assert!(APP.with(marked));
    assert!(!copy(&[(STRING, b"hi"), (RICH, &[0; 5 << 20]), (HTML, b"<b>hi</b>")]));
    assert_eq!(state().1, ["CF_UNICODETEXT", "HTML Format"]);

    assert!(declare(&[STRING, HTML]) && set(STRING, b"half"));
    assert_eq!(text(), Some(encode_unicode("hi")));
    busy(50);
    call(false, &|| host.add_types(vec![CONCEALED.into()]) > 0);
    assert_eq!(text(), Some(encode_unicode("half")));
    assert!(APP.with(marked) && set(HTML, b"<b>half</b>"));
    assert!(state().1.contains(&"HTML Format".into()) && state().1.contains(&"CF_UNICODETEXT".into()));
    assert!(declare(&[]));
    assert!(state().1.is_empty());
}

#[test]
fn a_repeated_set_after_a_busy_turn_and_another_program_keeps_the_marks_or_is_refused() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    desk.declare(&[STRING, CONCEALED]);
    assert!(desk.set(STRING, Some(b"s3cr3t!")) && marked(&board));
    board.turn(true);
    assert_eq!(board.turn(false), Turn::Try);
    board.system.state().contention = usize::MAX;
    assert!(!desk.set(STRING, Some(b"n3w s3cr3t")));
    theirs(&board);
    board.system.state().contention = 0;
    assert_eq!(board.turn(false), Turn::Try);
    assert!(desk.set(STRING, Some(b"n3w s3cr3t")));
    assert_eq!(board.turn(false), Turn::Done);
    assert_eq!(desk.text(STRING).as_deref(), Some("n3w s3cr3t"));
    assert!(marked(&board));
    board.turn(true);
    assert_eq!(board.turn(false), Turn::Try);
    board.system.state().contention = usize::MAX;
    assert!(!desk.set(HTML, Some(b"<b>late</b>")));
    theirs(&board);
    board.system.state().contention = 0;
    assert_eq!(board.turn(false), Turn::Try);
    assert!(!desk.set(HTML, Some(b"<b>late</b>")));
    assert_eq!(board.turn(false), Turn::Over);
    assert_eq!(names(&board), ["CF_UNICODETEXT"]);
    assert_eq!(desk.text(STRING).as_deref(), Some("theirs"));
}

#[test]
fn a_plain_copy_after_a_concealed_one_and_another_program_has_no_marks() {
    for adds in [false, true] {
        let (board, mut copy) = (board(), Copy::default());
        let mut desk = desk(&board, &mut copy);
        desk.declare(&[STRING, CONCEALED]);
        assert!(desk.set(STRING, Some(b"s3cr3t!")));
        another(&board, &[]);
        if adds {
            desk.add(&[STRING]);
        }
        assert!(desk.set(STRING, Some(b"open")));
        assert_eq!(names(&board), ["CF_UNICODETEXT"]);
    }
}

#[test]
fn the_rest_of_a_copy_never_replaces_the_copy_of_another_program() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    for kinds in [&[STRING][..], &[STRING, CONCEALED]] {
        desk.declare(kinds);
        assert!(desk.set(STRING, Some(b"ours")));
        theirs(&board);
        desk.add(&[RICH]);
        assert!(!desk.set(RICH, Some(&[1])));
        assert!(!desk.set(STRING, None));
        assert_eq!(names(&board), ["CF_UNICODETEXT"]);
        assert!(desk.set(STRING, Some(b"ours")));
        assert!(desk.set(RICH, Some(&[1])));
        theirs(&board);
        assert!(!desk.set(STRING, Some(b"ours")));
        assert!(!desk.set(CONCEALED, Some(b"s3cr3t!")));
        assert_eq!(desk.text(STRING).as_deref(), Some("theirs"));
        assert!(desk.set(STRING, Some(b"s3cr3t!")));
        assert!(marked(&board) && names(&board).contains(&"CF_UNICODETEXT".into()));
        assert!(desk.write(&[(STRING, b"open")]));
        assert_eq!(names(&board), ["CF_UNICODETEXT"]);
    }
}

#[test]
fn a_copy_made_while_ours_waits_for_the_clipboard_is_kept() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    for part in 0..4 {
        assert!(desk.write(&[(STRING, b"ours")]));
        takes(&board);
        match part {
            0 => assert!(!desk.set(HTML, Some(b"<b>ours</b>"))),
            1 => assert!(!desk.set(CONCEALED, Some(b"s3cr3t!"))),
            2 => assert!(!desk.set(STRING, None)),
            _ => assert_eq!(desk.add(&[CONCEALED]), board.sequence()),
        }
        assert_eq!(names(&board), ["CF_UNICODETEXT"], "part {part}");
        assert_eq!(desk.text(STRING).as_deref(), Some("theirs"));
        assert!(!desk.set(HTML, Some(b"<b>ours</b>")));
        assert_eq!(desk.text(STRING).as_deref(), Some("theirs"));
    }
    takes(&board);
    desk.declare(&[]);
    assert!(names(&board).is_empty());
    assert!(desk.write(&[(STRING, b"ours")]));
    assert_eq!(desk.text(STRING).as_deref(), Some("ours"));
    assert!(desk.set(STRING, Some(b"again")));
    assert_eq!(desk.text(STRING).as_deref(), Some("again"));
    assert!(desk.write_files(&["file:///C:/ours.txt"], &[]));
    assert_eq!(names(&board), ["CF_HDROP"]);
}

#[test]
fn marks_that_are_already_there_are_not_written_again() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    desk.declare(&[STRING, CONCEALED]);
    assert!(desk.set(STRING, Some(b"s3cr3t!")));
    let count = board.sequence();
    assert_eq!(desk.add(&[CONCEALED]), count);
    assert_eq!(desk.text(STRING).as_deref(), Some("s3cr3t!"));
}

#[test]
fn added_types_keep_the_staged_text_and_the_formats_of_the_app() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    let (reference, payload) = ("TelegramRichTextMessageRefPboardType", b"{\"text\":\"hi\"}");
    assert!(desk.write(&[(STRING, b"hi")]));
    desk.add(&[RICH]);
    assert!(desk.set(RICH, Some(payload)));
    desk.add(&[reference]);
    assert!(desk.set(reference, Some(b"msg-42")));
    assert_eq!(desk.text(STRING).as_deref(), Some("hi"));
    assert_eq!(desk.data(RICH).as_deref(), Some(&payload[..]));
    assert_eq!(desk.data(reference).as_deref(), Some(&b"msg-42"[..]));
    assert_eq!(desk.available(&[RICH, STRING]), Some(RICH));
    for name in ["", "bad\nname", &"a".repeat(256)] {
        assert!(!desk.set(name, Some(&[1])));
    }
    another(&board, &[("CF_UNICODETEXT", &encode_unicode("other app"))]);
    assert_eq!(desk.text(STRING).as_deref(), Some("other app"));
    assert_eq!(desk.data(RICH), None);
}

#[test]
fn a_read_is_dropped_when_another_copy_arrives_between_two_formats() {
    let (board, mut copy) = (board(), Copy::default());
    another(&board, &[("CF_DIB", &[1, 2, 3])]);
    board.system.state().changes_when_read = true;
    let desk = desk(&board, &mut copy);
    assert_eq!(desk.data(PNG), None);
    assert_eq!(desk.bitmap(), Some(None));
    another(&board, &[("CF_HDROP", &[1])]);
    assert_eq!(desk.items(), Default::default());
}

#[test]
fn file_items_and_a_mixed_copy() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    let paths = [r"C:\folder\a #1", r"D:\東京\b", r"\\host\共享\two.txt", "\\\\host\\\u{0301}share\\\u{0308}e\u{0301}.txt"];
    let addresses = ["file:///C:/folder/a%20%231", "file:///D:/%E6%9D%B1%E4%BA%AC/b", "file:////host/%E5%85%B1%E4%BA%AB/two.txt", "file:////host/%CC%81share/%CC%88e%CC%81.txt"];
    assert!(desk.write_files(&addresses, &[]));
    assert!(desk.set(STRING, Some(b"caption")));
    assert_eq!(desk.files().as_deref(), Some(&paths.map(String::from)[..]));
    assert_eq!(desk.items().1, addresses);
    assert_eq!(desk.text(FILE_URL).as_deref(), Some(addresses[0]));
    assert_eq!(desk.available(&[PNG, FILE_NAMES, STRING]), Some(FILE_NAMES));
    assert_eq!(desk.available(&[STRING, FILE_URL]), Some(STRING));
    assert!(desk.write(&[(STRING, b"clear")]));
    assert_eq!(desk.files(), None);
}

#[test]
fn a_file_list_refuses_device_paths_and_reads_narrow_lists_in_the_system_code_page() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    assert!(!desk.write_files(&["file:///C:/NUL", "file:///C:/folder/COM1.txt", "file://host/pipe/a"], &[]));
    let mut narrow = vec![0; 20];
    narrow[0] = 20;
    narrow.extend_from_slice(b"C:\\caf\xe9\0C:\\NUL\0D:\\b\0\0");
    another(&board, &[("CF_HDROP", &narrow)]);
    assert_eq!(desk.files(), Some(vec![r"D:\b".into()]));
    board.system.state().page = true;
    assert_eq!(desk.files(), Some(vec![r"C:\café".into(), r"D:\b".into()]));
}

#[test]
fn a_picture_is_copied_as_png_and_as_a_bitmap_and_stays_when_text_is_added() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    let pixels = [0, 0, 0, 0, 255, 0, 0, 255];
    assert!(desk.set(STRING, Some(b"old")));
    assert!(desk.write_files(&[], &[Picture { width: 2, height: 1, premultiplied: Some(&pixels) }]));
    let expected = desk.data(PNG).unwrap();
    assert_eq!(expected[..8], SIGNATURE);
    let plain = held(&board, "CF_DIB").unwrap();
    assert_eq!(plain.len(), 48);
    assert_eq!(plain[40..], [0, 0, 0, 0, 0, 0, 255, 255]);
    assert_eq!(held(&board, "CF_DIBV5"), None);
    assert_eq!(desk.text(STRING), None);
    let revision = board.sequence();
    assert!(desk.set(STRING, Some(b"caption")));
    assert_eq!(board.sequence(), revision + 1);
    assert_eq!(desk.data(PNG), Some(expected));
    assert_eq!(held(&board, "CF_DIB"), Some(plain));
}

#[test]
fn files_pictures_and_both_together_are_written() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    let (address, pixels) = ("file:///C:/folder/a", [1, 2, 3, 255]);
    let picture = || [Picture { width: 1, height: 1, premultiplied: Some(&pixels) }];
    assert!(desk.write_files(&[address], &[]));
    assert_eq!(desk.data(PNG), None);
    assert_eq!(desk.files(), Some(vec![r"C:\folder\a".into()]));
    assert!(desk.write_files(&[], &picture()));
    assert_eq!(desk.files(), None);
    assert!(desk.data(PNG).is_some());
    assert!(desk.write_files(&[address], &picture()));
    assert!(desk.set(STRING, Some(b"caption")));
    assert_eq!(desk.files(), Some(vec![r"C:\folder\a".into()]));
    assert!(desk.data(PNG).is_some());
    assert_eq!(desk.text(STRING).as_deref(), Some("caption"));
}

#[test]
fn an_unreadable_or_oversized_picture_leaves_the_clipboard_alone() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    assert!(desk.write_files(&["file:///C:/folder/a"], &[]));
    let count = board.sequence();
    assert!(!desk.write_files(&[], &[Picture { width: 1, height: 1, premultiplied: None }]));
    assert!(!desk.write_files(&[], &[Picture { width: 4097, height: 4096, premultiplied: Some(&[]) }]));
    assert_eq!(board.sequence(), count);
    assert_eq!(desk.files(), Some(vec![r"C:\folder\a".into()]));
}

#[test]
fn a_plain_bitmap_is_read_as_png_and_the_bitmap_with_transparency_wins() {
    let (board, mut copy) = (board(), Copy::default());
    let desk = desk(&board, &mut copy);
    let flat = super::super::bitmap::write_bitmap(1, 1, &[255, 127, 127, 255]).unwrap();
    let words: [u32; 14] = [124, 1, u32::MAX, 0x0020_0001, 3, 4, 0, 0, 0, 0, 0x00ff_0000, 0x0000_ff00, 0x0000_00ff, 0xff00_0000];
    let deep = [words.iter().flat_map(|word| word.to_le_bytes()).collect(), vec![0; 68], vec![0, 0, 255, 128]].concat();
    let pixels = |png: Vec<u8>| image::load_from_memory(&png).unwrap().to_rgba8().into_raw();
    another(&board, &[("CF_DIBV5", &deep)]);
    assert_eq!(desk.available(&[STRING, PNG]), Some(PNG));
    assert_eq!(pixels(desk.data(PNG).unwrap()), [255, 0, 0, 128]);
    assert_eq!(desk.bitmap(), Some(Some(deep.clone())));
    for parts in [[("CF_DIBV5", &deep[..]), ("CF_DIB", &flat[..])], [("CF_DIB", &flat[..]), ("CF_DIBV5", &deep[..])]] {
        another(&board, &parts);
        assert_eq!(pixels(desk.data(PNG).unwrap()), [255, 0, 0, 128]);
    }
    for encoded in [&[0xff, 0, 0xab][..], &SIGNATURE] {
        another(&board, &[("CF_DIB", &flat), ("CF_DIBV5", &deep), ("PNG", encoded)]);
        assert_eq!(desk.data(PNG).as_deref(), Some(encoded));
        assert_eq!(desk.bitmap(), None);
    }
    another(&board, &[("CF_DIB", &flat)]);
    assert_eq!(pixels(desk.data(PNG).unwrap()), [255, 127, 127, 255]);
    another(&board, &[("CF_DIB", &[1, 2, 3])]);
    assert_eq!(desk.data(PNG), None);
    assert_eq!(desk.bitmap(), Some(Some(vec![1, 2, 3])));
}

#[test]
fn links_are_checked_before_they_are_copied_or_pasted() {
    for good in ["https://example.org/", "http://a", "tg://resolve?domain=a", "mailto:a@b.c", "tel:+123", "HTTPS://user@host:8/p?q#f"] {
        assert_eq!(types::link(good), Some(good));
    }
    for bad in ["", "javascript:alert(1)", "file:///C:/a", "https://", "http:///path", "mailto:", "tel:?x", "https://a b", "https://a\u{7f}", "example.org", &format!("https://a/{}", "x".repeat(8192))] {
        assert_eq!(types::link(bad), None, "{bad:?}");
    }
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    another(&board, &[("UniformResourceLocatorW", &encode_unicode(" https://example.org/a \r\n"))]);
    assert_eq!(desk.text(URL).as_deref(), Some("https://example.org/a"));
    another(&board, &[("UniformResourceLocatorW", &encode_unicode("javascript:alert(1)"))]);
    assert_eq!(desk.text(URL), None);
    assert!(!desk.set(URL, Some(b"javascript:alert(1)")));
}

#[test]
fn narrow_text_is_read_in_the_system_code_page_when_it_is_not_utf8() {
    let (board, mut copy) = (board(), Copy::default());
    let desk = desk(&board, &mut copy);
    another(&board, &[("CF_TEXT", b"caf\xe9\0")]);
    assert_eq!(desk.text(STRING), None);
    board.system.state().page = true;
    assert_eq!(desk.text(STRING).as_deref(), Some("café"));
    another(&board, &[("CF_TEXT", b"A\r\nB\0")]);
    assert_eq!(desk.text(STRING).as_deref(), Some("A\nB"));
}

fn plain(size: usize, width: i32, height: i32, bits: u32, compression: u32, masks: &[u32], rows: &[u8]) -> Vec<u8> {
    let words = [&[size as u32, width as u32, height as u32, 1 | bits << 16, compression, 0, 0, 0, 0, 0][..], masks].concat();
    let mut bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    bytes.resize(size.max(bytes.len()), 0);
    bytes.extend_from_slice(rows);
    bytes
}

fn converted(bytes: &[u8]) -> Option<Vec<u8>> {
    bitmap::png(bytes, MAXIMUM_PIXELS)
}

fn reads(board: &Board<Fake>) -> usize {
    board.system.state().reads
}

fn refuses(board: &Board<Fake>, refused: bool) {
    board.system.state().contention = if refused { usize::MAX } else { 0 };
    board.turn(true);
}

#[test]
fn strings_and_utf8_data_produce_the_same_entries() {
    let cases = [
        (STRING, "Привет\r\n👋", "Привет\n👋"),
        (HTML, "<b>hi</b>", "<b>hi</b>"),
        (URL, "https://telegram.org", "https://telegram.org"),
        (FILE_URL, "file:///C:/Test.txt", "file:///C:/Test.txt"),
        (CONCEALED, "secret", "secret"),
        (RTF, "rtf", "rtf"),
    ];
    for (kind, text, read) in cases {
        let (first, second, mut one, mut two) = (board(), board(), Copy::default(), Copy::default());
        let (mut a, mut b) = (desk(&first, &mut one), desk(&second, &mut two));
        assert!(a.set(kind, Some(text.as_bytes())), "{kind}");
        assert!(b.set(kind, Some(&String::from(text).into_bytes())), "{kind}");
        assert_eq!(names(&first), names(&second));
        assert_eq!(first.system.state().offers, second.system.state().offers);
        assert_eq!(a.text(kind).as_deref(), Some(read), "{kind}");
        assert_eq!(a.data(kind).as_deref(), Some(read.as_bytes()), "{kind}");
    }
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    for kind in [STRING, HTML, URL, FILE_URL] {
        assert!(!desk.set(kind, Some(&[0xff])), "{kind}");
    }
}

#[test]
fn a_picture_is_read_from_its_own_copy_and_only_in_its_first_format() {
    let (board, mut copy) = (board(), Copy::default());
    let desk = desk(&board, &mut copy);
    another(&board, &[("PNG", &[1]), ("JFIF", &[1])]);
    assert!(desk.has_picture() && !desk.has_text());
    assert_eq!(desk.bitmap(), None);
    assert_eq!(desk.data(PNG), Some(vec![1]));
    let png = board.format("PNG").unwrap();
    assert_eq!(board.system.state().asked, [png]);
    let before = reads(&board);
    board.system.state().changes_when_read = true;
    assert_eq!(desk.data(PNG), None);
    assert_eq!(reads(&board), before + 1);
}

#[test]
fn fallback_formats_never_read_the_next_copy() {
    let (board, mut copy) = (board(), Copy::default());
    let desk = desk(&board, &mut copy);
    let dib = bitmap::write_bitmap(1, 1, &[0, 0, 0, 255]).unwrap();
    another(&board, &[("image/jpeg", &[1])]);
    assert!(desk.has_picture() && !desk.has_text());
    another(&board, &[("image/jpeg", &[1]), ("CF_TEXT", b"new"), ("CF_DIB", &dib)]);
    board.system.state().changes_when_read = true;
    for attempt in 1..=3 {
        match attempt {
            1 => assert_eq!(desk.data(JPEG), None),
            2 => assert_eq!(desk.text(STRING), None),
            _ => assert_eq!(desk.data(PNG), None),
        }
        assert_eq!(reads(&board), attempt);
    }
    board.system.state().changes_when_read = false;
    assert_eq!(desk.data(JPEG), Some(vec![1]));
    assert_eq!(desk.text(STRING).as_deref(), Some("new"));
    assert!(desk.data(PNG).is_some());
}

#[test]
fn text_is_copied_with_windows_line_endings_and_read_back_with_plain_ones() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    let initial = board.sequence();
    assert!(desk.write(&[(STRING, "Hello\nWorld\r\nПривет 👋\rEnd".as_bytes())]));
    assert!(board.sequence() > initial);
    assert!(desk.has_text());
    assert_eq!(desk.kinds(), [STRING]);
    assert_eq!(desk.available(&[HTML, STRING]), Some(STRING));
    assert_eq!(desk.text(STRING).as_deref(), Some("Hello\nWorld\nПривет 👋\nEnd"));
    assert_eq!(desk.data(STRING).as_deref(), Some("Hello\nWorld\nПривет 👋\nEnd".as_bytes()));
    assert_eq!(held(&board, "CF_UNICODETEXT"), Some(encode_unicode("Hello\r\nWorld\r\nПривет 👋\r\nEnd")));
    desk.declare(&[]);
    assert!(!desk.has_text());
    assert_eq!(desk.text(STRING), None);
    assert!(desk.kinds().is_empty());
    assert_eq!(desk.items(), Default::default());
}

#[test]
fn tables_and_lists_of_office_programs_offer_their_html_beside_the_rich_text() {
    let (board, mut copy) = (board(), Copy::default());
    let desk = desk(&board, &mut copy);
    let html = encode_html("<table><tr><td>a<td>b</table>");
    for body in [r"\trowd\cellx9\intbl a\cell b\cell\row", r"{\listtext 1.\tab}a\par", r"\b a\b0\par"] {
        let rtf = format!("{{\\rtf1 {body}}}");
        another(&board, &[("Rich Text Format", rtf.as_bytes()), ("HTML Format", &html)]);
        assert_eq!(desk.available(&[RTF, HTML]), Some(RTF));
        assert_eq!(desk.kinds(), [RTF, HTML]);
        assert_eq!(desk.data(RTF).as_deref(), Some(rtf.as_bytes()), "{body}");
        assert_eq!(desk.data(HTML).as_deref(), Some(&b"<table><tr><td>a<td>b</table>"[..]), "{body}");
        another(&board, &[("Rich Text Format", rtf.as_bytes())]);
        assert_eq!(desk.kinds(), [RTF]);
        assert_eq!(desk.data(RTF).as_deref(), Some(rtf.as_bytes()), "{body}");
        assert_eq!(desk.data(HTML), None);
    }
}

#[test]
fn text_drops_one_initial_byte_order_mark_and_stops_at_nul() {
    let (board, mut copy) = (board(), Copy::default());
    let desk = desk(&board, &mut copy);
    let cases = [
        ("CF_TEXT", "line1\r\nline2", "line1\nline2"),
        ("CF_UNICODETEXT", "visible", "visible"),
        ("CF_TEXT", "\u{feff}\u{feff}тест\r\n👋", "\u{feff}тест\n👋"),
        ("CF_UNICODETEXT", "\u{feff}\u{feff}a\u{feff}b", "\u{feff}a\u{feff}b"),
        ("UniformResourceLocatorW", "\u{feff}tg://resolve?domain=telegram", "tg://resolve?domain=telegram"),
    ];
    for (format, text, expected) in cases {
        let whole = format!("{text}\0hidden");
        let bytes: Vec<u8> = if format == "CF_TEXT" { whole.into_bytes() } else { whole.encode_utf16().flat_map(u16::to_le_bytes).collect() };
        another(&board, &[(format, &bytes)]);
        let kind = if format == "UniformResourceLocatorW" { URL } else { STRING };
        if kind == STRING {
            assert!(desk.has_text());
        }
        assert_eq!(desk.text(kind).as_deref(), Some(expected), "{format} {text:?}");
        assert_eq!(desk.data(kind).as_deref(), Some(expected.as_bytes()), "{format} {text:?}");
    }
}

#[test]
fn html_goes_round_and_malformed_headers_are_refused() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    let fragment = "<b>Привет</b> &amp; <i>Telegram</i>";
    assert!(desk.set(HTML, Some(fragment.as_bytes())));
    let header = String::from_utf8(held(&board, "HTML Format").unwrap()).unwrap();
    assert!(header.starts_with("Version:0.9\r\nStartHTML:"));
    assert!(header.contains(&format!("<!--StartFragment-->{fragment}<!--EndFragment-->")));
    assert_eq!(desk.text(HTML).as_deref(), Some(fragment));
    assert_eq!(desk.data(HTML).as_deref(), Some(fragment.as_bytes()));
    let prefix = "Version:0.9\r\nStartHTML:0000000055\r\nEndHTML:0000000125\r\n";
    let body = "<html><body><!--StartFragment--><span>ok</span><!--EndFragment--></body></html>";
    let exact = format!("Version:0.9\r\nStartHTML:{:010}\r\nEndHTML:{:010}\r\n{body}", prefix.len(), prefix.len() + body.len());
    another(&board, &[("HTML Format", exact.as_bytes())]);
    assert_eq!(desk.text(HTML).as_deref(), Some("<span>ok</span>"));
    another(&board, &[("HTML Format", b"Version:0.9\r\nStartFragment:9999\r\nEndFragment:100\r\n<html></html>")]);
    assert_eq!(desk.text(HTML), None);
    another(&board, &[("HTML Format", b"<em>plain</em>")]);
    assert_eq!(desk.text(HTML).as_deref(), Some("<em>plain</em>"));
}

#[test]
fn file_items_stay_with_one_clipboard_copy() {
    let (board, mut copy) = (board(), Copy::default());
    let desk = desk(&board, &mut copy);
    let file = "file:///C:/Media/photo.jpg";
    let files = encode_files([r"C:\Media\photo.jpg"]).unwrap();
    another(&board, &[("CF_UNICODETEXT", &encode_unicode("caption"))]);
    assert_eq!(desk.items().0, [STRING]);
    assert_eq!(reads(&board), 0);
    board.system.state().changes_when_listed = true;
    assert_eq!(desk.items(), Default::default());
    board.system.state().changes_when_listed = false;
    another(&board, &[("CF_HDROP", &files)]);
    board.system.state().changes_when_read = true;
    assert_eq!(desk.items(), Default::default());
    board.system.state().changes_when_read = false;
    another(&board, &[("CF_HDROP", &files)]);
    assert_eq!(desk.items().1, [file]);
}

#[test]
fn a_file_list_is_written_read_and_cleared_of_dangerous_paths() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    let (first, second) = ("file:///C:/Users/Alice/Report%201.pdf", "file:///D:/Media/%D0%A4%D0%BE%D1%82%D0%BE.png");
    let (device, root) = ("file:///C:/NUL.txt", "file:///C:/");
    let addresses = [first, "file:///c:/users/alice/report%201.pdf", "file://server/share/secret.txt", device, "file:///C:/doc.pdf:hidden", root, second];
    assert!(desk.write_files(&addresses, &[]));
    assert_eq!(desk.files(), Some(vec![r"C:\Users\Alice\Report 1.pdf".into(), r"\\server\share\secret.txt".into(), r"D:\Media\Фото.png".into()]));
    assert_eq!(desk.text(FILE_URL).as_deref(), Some(first));
    assert_eq!(desk.items().1, [first, "file:////server/share/secret.txt", second]);
    assert!(desk.kinds().iter().any(|kind| kind == FILE_NAMES));
    assert!(desk.kinds().iter().any(|kind| kind == FILE_URL));
    let paths = [r"\\.\share\x.exe", r"C:\CON", r"C:\a\..\b.txt", r"C:\Safe\note.txt", r"C:\Safe\note.txt:ads"];
    let mut narrow = vec![0; 20];
    narrow[0] = 20;
    narrow.extend_from_slice(format!("{}\0\0", paths.join("\0")).as_bytes());
    another(&board, &[("CF_HDROP", &narrow)]);
    assert_eq!(desk.files(), Some(vec![r"C:\Safe\note.txt".into()]));
    assert!(!desk.write_files(&[device, root], &[]));
    assert_eq!(desk.files(), None);
}

#[test]
fn files_on_a_share_pass_the_checks_of_local_files() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    let taken = [r"\\server\share\東京 1.txt", r"\\server\C$\docs\a.txt", "\\\\server\\share\\\u{301}b"];
    let refused = [
        r"\\server\share",
        r"\\server\share\",
        r"\\server\share\\a",
        r"\\server\share\NUL.txt",
        r"\\server\share\a.txt:hidden",
        r"\\server\share\a.",
        r"\\server\share\a ",
        r"\\server\share\..\a",
        r"\\server\share\a*",
        "\\\\server\\share\\a\u{7f}",
        r"\\server\PIPE\a",
        r"\\server\mailslot\a",
        r"\\.\share\a",
        r"\\?\share\a\b",
        r"\\\share\a\b",
    ];
    let mut list = vec![0; 20];
    (list[0], list[16]) = (20, 1);
    for path in refused.iter().chain(&taken).chain(&[r"\\SERVER\c$\DOCS\a.txt", r"\\?\UNC\server\c$\docs\A.txt"]) {
        list.extend_from_slice(&encode_unicode(path));
    }
    list.extend_from_slice(&[0, 0]);
    another(&board, &[("CF_HDROP", &list)]);
    assert_eq!(desk.files().as_deref(), Some(&taken.map(String::from)[..]));
    let addresses = ["file:////server/share/%E6%9D%B1%E4%BA%AC%201.txt", "file:////server/C$/docs/a.txt", "file:////server/share/%CC%81b"];
    assert_eq!(desk.items().1, addresses);
    for path in refused {
        assert_eq!(encode_files([path]), None, "{path}");
        assert!(!desk.write_files(&[&types::address(path)], &[]), "{path}");
    }
    assert!(desk.write_files(&addresses, &[]));
    assert_eq!(desk.items().1, addresses);
}

#[test]
fn files_whose_names_differ_only_in_unicode_form_stay_apart() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    let addresses = ["file:///C:/docs/%C3%A9.txt", "file:///C:/docs/e%CC%81.txt", "file:///C:/docs/E%CC%81.txt", "file:///C:/%CC%81"];
    let expected = ["C:\\docs\\\u{e9}.txt", "C:\\docs\\e\u{301}.txt", "C:\\\u{301}"];
    assert!(desk.write_files(&addresses, &[]));
    let size = expected.iter().fold(22, |size, path| size + path.encode_utf16().count() * 2 + 2);
    assert_eq!(held(&board, "CF_HDROP").map(|list| list.len()), Some(size));
    assert_eq!(desk.files().as_deref(), Some(&expected.map(String::from)[..]));
    assert_eq!(desk.items().1, [addresses[0], addresses[1], addresses[3]]);
}

#[test]
fn display_p3_pictures_arrive_as_srgb_and_are_copied_in_both_formats() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    let expected = [44, 132, 202, 255, 18, 73, 111, 144];
    assert!(desk.write_files(&[], &[Picture { width: 2, height: 1, premultiplied: Some(&expected) }]));
    assert_eq!(held(&board, "PNG"), bitmap::encoded(2, 1, &expected));
    assert_eq!(held(&board, "CF_DIB"), bitmap::write_bitmap(2, 1, &expected));
}

#[test]
fn a_picture_is_copied_alone_and_together_with_a_file() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    let pixels = [255, 0, 0, 255, 0, 128, 0, 128, 0, 0, 255, 255, 255, 255, 255, 255];
    let picture = || [Picture { width: 2, height: 2, premultiplied: Some(&pixels) }];
    assert!(desk.write_files(&[], &picture()));
    assert!(desk.has_picture());
    assert_eq!(desk.available(&[PNG, STRING]), Some(PNG));
    assert_eq!(desk.data(PNG).unwrap()[..8], SIGNATURE);
    assert_eq!(held(&board, "CF_DIB").unwrap().len(), 40 + 2 * 2 * 4);
    let file = "file:///C:/Users/Alice/photo.png";
    assert!(desk.write_files(&[file], &picture()));
    assert_eq!(desk.files(), Some(vec![r"C:\Users\Alice\photo.png".into()]));
    assert!(desk.has_picture());
    assert!(desk.data(PNG).is_some());
    assert_eq!(desk.items().1.first().map(String::as_str), Some(file));
}

#[test]
fn oversized_pictures_leave_the_previous_copy_intact() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    let unread = |width, height| [Picture { width, height, premultiplied: None }];
    assert!(desk.write(&[(STRING, b"previous")]));
    let count = board.sequence();
    assert!(!desk.write_files(&[], &unread(4096, 4097)));
    assert!(!desk.write_files(&[], &unread(8192, 8192)));
    assert_eq!(board.sequence(), count);
    assert_eq!(desk.text(STRING).as_deref(), Some("previous"));
    assert!(desk.write_files(&["file:///C:/example.png"], &unread(4096, 4097)));
    assert_eq!(names(&board), ["CF_HDROP"]);
    assert!(!desk.write_files(&[], &unread(4096, 4096)));
}

#[test]
fn long_pictures_are_copied_in_both_formats_and_too_large_ones_still_as_png() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    let sizes: [(usize, usize, &[&str]); 3] = [(8193, 2, &["PNG", "CF_DIB"]), (2, 8193, &["PNG", "CF_DIB"]), (32_769, 1, &["PNG"])];
    for (width, height, formats) in sizes {
        let pixels = vec![255; width * height * 4];
        let picture = || [Picture { width, height, premultiplied: Some(&pixels) }];
        assert!(desk.write_files(&["file:///C:/example.png"], &picture()));
        assert_eq!(names(&board), [&["CF_HDROP"][..], formats].concat());
        assert!(desk.write_files(&[], &picture()));
        assert_eq!(names(&board), formats);
        assert!(desk.data(PNG).is_some());
        assert_eq!(desk.data(PNG), bitmap::encoded(width, height, &pixels));
    }
}

#[test]
fn bitmaps_of_24_bits_and_with_bitfields_are_read_as_png_now_or_later() {
    let (board, mut copy) = (board(), Copy::default());
    let desk = desk(&board, &mut copy);
    let narrow = plain(40, 1, 2, 24, 0, &[], &[0, 0, 255, 0, 0, 255, 0, 0]);
    another(&board, &[("CF_DIB", &narrow)]);
    assert!(desk.has_picture());
    assert_eq!(desk.kinds(), [PNG]);
    let png24 = desk.data(PNG).unwrap();
    assert_eq!(png24[..8], SIGNATURE);
    let first = desk.bitmap().unwrap().unwrap();
    let deep = plain(124, 1, -1, 32, 3, &[0xff, 0xff00, 0xff_0000, 0xff00_0000], &[200, 100, 50, 255]);
    another(&board, &[("CF_DIBV5", &deep)]);
    assert_eq!(converted(&first), Some(png24.clone()));
    let later = desk.bitmap().unwrap().unwrap();
    assert!(desk.data(PNG).is_some());
    assert_eq!(converted(&later), desk.data(PNG));
    assert_eq!(desk.data(PNG), bitmap::encoded(1, 1, &[200, 100, 50, 255]));
    let png32 = desk.data(PNG);
    let bad = plain(56, 1, 1, 32, 3, &[0xff_0000, 0xff_0000, 0xff], &[0, 0, 0, 255]);
    let (plain_format, deep_format) = (board.format("CF_DIB").unwrap(), board.format("CF_DIBV5").unwrap());
    for (offered, expected, asked) in [(&deep, &png32, vec![deep_format]), (&bad, &Some(png24.clone()), vec![deep_format, plain_format])] {
        another(&board, &[("CF_DIB", &narrow), ("CF_DIBV5", offered)]);
        board.system.state().asked.clear();
        let raw = desk.bitmap().unwrap().unwrap();
        assert_eq!(board.system.state().asked, asked);
        another(&board, &[]);
        assert_eq!(&converted(&raw), expected);
    }
    another(&board, &[("CF_DIBV5", &bad), ("CF_DIB", &narrow)]);
    board.system.state().changes_when_read = true;
    assert_eq!(desk.bitmap(), Some(None));
    board.system.state().changes_when_read = false;
    another(&board, &[("CF_DIB", &narrow), ("PNG", &png24)]);
    assert_eq!(desk.bitmap(), None);
}

#[test]
fn wide_and_long_screenshots_are_pasted_but_no_strip_that_the_decoder_refuses() {
    let (board, mut copy) = (board(), Copy::default());
    let desk = desk(&board, &mut copy);
    let sizes: [(usize, i32, bool); 8] =
        [(8_560, 4, true), (4, -12_000, true), (32_768, 1, true), (1, 32_768, true), (32_769, 1, false), (1, -32_769, false), (1 << 24, 1, false), (1, 1 << 24, false)];
    for (width, height, pasted) in sizes {
        for bits in [24, 32] {
            let rows = height.unsigned_abs() as usize;
            let white = vec![255; (width * bits).div_ceil(32) * 4 * rows];
            let bitmap = plain(40, width as i32, height, bits as u32, 0, &[], &white);
            another(&board, &[("CF_DIB", &bitmap)]);
            let expected = pasted.then(|| bitmap::encoded(width, rows, &vec![255; width * rows * 4]).unwrap());
            assert_eq!(desk.data(PNG), expected, "{width} x {height}");
        }
    }
}

#[test]
fn a_pasted_bitmap_over_the_limit_is_halved() {
    let (board, mut copy) = (board(), Copy::default());
    let desk = desk(&board, &mut copy);
    let white = vec![255; 4_097 * 4_096 * 4];
    another(&board, &[("CF_DIB", &plain(40, 4_097, 4_096, 32, 0, &[], &white))]);
    assert!(desk.data(PNG).is_some());
    assert_eq!(desk.data(PNG), bitmap::encoded(2_048, 2_048, &white[..1 << 24]));
}

#[test]
fn replacing_and_readding_formats_preserves_the_committed_order() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    assert!(desk.write(&[(STRING, b"first")]));
    assert!(desk.set(RTF, Some(&[1])));
    assert!(desk.set(STRING, Some(b"second")));
    assert_eq!(names(&board), ["CF_UNICODETEXT", "Rich Text Format"]);
    refuses(&board, true);
    assert!(!desk.set(STRING, Some(b"blocked")));
    refuses(&board, false);
    assert!(desk.set(RTF, None));
    assert_eq!(names(&board), ["CF_UNICODETEXT"]);
    assert_eq!(desk.text(STRING).as_deref(), Some("second"));
    assert!(desk.set(PNG, Some(&[2])));
    assert!(desk.set(RTF, Some(&[3])));
    assert_eq!(names(&board), ["CF_UNICODETEXT", "PNG", "Rich Text Format"]);
}

#[test]
fn a_link_is_copied_and_a_failed_write_leaves_it_alone() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    assert!(desk.set(URL, Some(b"https://telegram.org/apps")));
    assert_eq!(desk.text(URL).as_deref(), Some("https://telegram.org/apps"));
    for invalid in ["javascript:alert(1)", "ms-msdt:/id", "https://example.org/a b"] {
        assert!(!desk.set(URL, Some(invalid.as_bytes())), "{invalid}");
    }
    refuses(&board, true);
    assert!(!desk.set(STRING, Some(b"blocked")));
    refuses(&board, false);
    assert_eq!(desk.text(URL).as_deref(), Some("https://telegram.org/apps"));
    assert_ne!(desk.text(STRING).as_deref(), Some("blocked"));
    assert_eq!(names(&board), ["UniformResourceLocatorW", "CF_UNICODETEXT"]);
}

#[test]
fn rich_text_stays_beside_text_gets_the_marks_and_is_removed_and_jpeg_is_read() {
    let (board, mut copy) = (board(), Copy::default());
    let mut desk = desk(&board, &mut copy);
    let rtf = r"{\rtf1\ansi Hello}";
    assert!(desk.write(&[(STRING, b"Hello")]));
    assert!(desk.set(RTF, Some(rtf.as_bytes())));
    assert_eq!(desk.text(RTF).as_deref(), Some(rtf));
    desk.add(&[CONCEALED]);
    assert_eq!(held(&board, MARKS[1]), Some(vec![0; 4]));
    assert_eq!(desk.text(STRING).as_deref(), Some("Hello"));
    assert!(desk.set(RTF, None));
    assert_eq!(desk.text(RTF), None);
    assert_eq!(desk.text(STRING).as_deref(), Some("Hello"));
    let jpeg = [0xff, 0xd8, 0xff, 0xe0];
    another(&board, &[("image/jpeg", &jpeg)]);
    assert!(desk.has_picture());
    assert_eq!(desk.data(JPEG).as_deref(), Some(&jpeg[..]));
}
