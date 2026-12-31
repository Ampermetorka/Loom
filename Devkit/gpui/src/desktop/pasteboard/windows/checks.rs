use super::{
    files::{FILE_LIMIT, PAYLOAD_LIMIT, decode_files, encode_files, narrowed, normalize_path, valid_path},
    html::{decode_html, encode_html},
    text::{TEXT_LIMIT, decode_ansi, decode_unicode, encode_unicode},
};

#[test]
fn text_units_and_line_endings() {
    assert_eq!(
        encode_unicode("A\r\0\n🙂\rB\n"),
        [65, 0, 13, 0, 10, 0, 61, 216, 66, 222, 13, 0, 10, 0, 66, 0, 13, 0, 10, 0, 0, 0]
    );
    assert_eq!(decode_unicode(&[255, 254, 13, 0, 10, 0, 0, 216, 65, 0, 0, 0, 66, 0]).as_deref(), Some("\n�A"));
    assert_eq!(decode_unicode(&[65, 0, 66]).as_deref(), Some("A"));
    assert_eq!(decode_ansi(b"\xef\xbb\xbfA\r\nB\rC\0\xff").as_deref(), Some("A\nB\nC"));
    assert_eq!(decode_ansi(&[255]), None);
}

#[test]
fn fragment_offsets_count_bytes() {
    let html = "Version:0.9\r\nStartHTML:0000000105\r\nEndHTML:0000000177\r\nStartFragment:0000000139\r\nEndFragment:0000000143\r\n<html><body>\r\n<!--StartFragment-->🙂<!--EndFragment-->\r\n</body></html>";
    assert_eq!(encode_html("🙂\0"), html.as_bytes());
    assert_eq!(decode_html(html.as_bytes()), Some("🙂"));
    assert_eq!(decode_html(html.replace("StartFragment:", "OtherFragment:").as_bytes()), Some("🙂"));
    assert_eq!(decode_html(b"Version:0.9\nStartHTML:99999\nEndHTML:0"), None);
    assert_eq!(decode_html(b"<b>x</b>\0\0"), Some("<b>x</b>"));
    assert_eq!(decode_html(b"\xef\xbb\xbfA"), Some("A"));
}

#[test]
fn local_and_shared_paths() {
    let paths = [r"C:\a", r"c:\A", r"\\server\share\b", r"D:\NUL.txt", r"\\s\pipe\a", "relative"];
    let data = encode_files(paths).unwrap();
    assert_eq!(decode_files(&data), [paths[0], paths[2]]);
    assert_eq!(normalize_path(r"\\?\UNC\s\share\a").as_deref(), Some(r"\\s\share\a"));
    assert_eq!(normalize_path(r"C:\").as_deref(), Some(r"C:\"));
    let greek = encode_files([r"C:\ΣΣ", r"C:\Σσ", r"C:\Σς"]).unwrap();
    assert_eq!(decode_files(&greek), [r"C:\ΣΣ", r"C:\Σς"]);
    let mut narrow = vec![0; 20];
    narrow[0] = 20;
    narrow.extend_from_slice(b"C:\\a\0D:\\unfinished");
    assert_eq!(decode_files(&narrow), [r"C:\a"]);
}

#[test]
fn limits() {
    let text = vec![0; TEXT_LIMIT + 1];
    for data in [&text[..TEXT_LIMIT], &text[..]] {
        assert_eq!(decode_unicode(data).is_some(), data.len() == TEXT_LIMIT);
        assert_eq!(decode_ansi(data).is_some(), data.len() == TEXT_LIMIT);
    }
    let mut html = vec![b'a'; TEXT_LIMIT + 1];
    assert!(decode_html(&html).is_none());
    html.pop();
    assert!(decode_html(&html).is_some());
    let paths: Vec<_> = (0..=FILE_LIMIT).map(|i| format!("C:\\{i}")).collect();
    let data = encode_files(paths.iter().map(String::as_str)).unwrap();
    assert_eq!(decode_files(&data), paths[..FILE_LIMIT]);
    let mut full = vec![0; PAYLOAD_LIMIT + 1];
    full[..data.len()].copy_from_slice(&data);
    assert!(decode_files(&full).is_empty());
    assert_eq!(decode_files(&full[..PAYLOAD_LIMIT]).len(), FILE_LIMIT);
    let path = format!("C:\\{}", "x".repeat(32765));
    assert!(!valid_path(&path));
    assert!(valid_path(&path[..32767]));
}

#[test]
fn text_across_blocks() {
    for n in 0..=32 {
        let start = "a".repeat(n);
        let text = format!("{start}🙂\r\0\n🙂{start}");
        let bytes = encode_unicode(&text);
        let expected =
            format!("{start}🙂\r\n🙂{start}\0").encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>();
        assert_eq!(bytes, expected);
        assert_eq!(decode_unicode(&bytes), Some(format!("{start}🙂\n🙂{start}")));
    }
}

fn narrow(paths: &[u8]) -> Vec<u8> {
    let mut list = vec![0; 20];
    list[0] = 20;
    list.extend_from_slice(paths);
    list
}

#[test]
fn text_of_office_programs_keeps_one_line_ending_for_each_break() {
    let expected: Vec<u8> = "a\r\n\r\n\r\n\r\nb\r\n\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
    assert_eq!(encode_unicode("a\r\0\n\r\r\n\nb\r"), expected);
}

#[test]
fn html_offsets_include_the_terminating_nul() {
    let data = b"Version:0.9\r\nStartHTML:0000000055\r\nEndHTML:0000000064\r\n<b>x</b>\0";
    assert_eq!(decode_html(data), Some("<b>x</b>"));
    assert_eq!(decode_html(&data[..data.len() - 1]), None);
}

#[test]
fn an_exact_html_header_a_malformed_one_and_html_without_a_header() {
    let prefix = "Version:0.9\r\nStartHTML:0000000055\r\nEndHTML:0000000125\r\n";
    let body = "<html><body><!--StartFragment--><span>ok</span><!--EndFragment--></body></html>";
    let exact = format!("Version:0.9\r\nStartHTML:{:010}\r\nEndHTML:{:010}\r\n{body}", prefix.len(), prefix.len() + body.len());
    assert_eq!(decode_html(exact.as_bytes()), Some("<span>ok</span>"));
    assert_eq!(decode_html(b"Version:0.9\r\nStartFragment:9999\r\nEndFragment:100\r\n<html></html>"), None);
    assert_eq!(decode_html(b"<em>plain</em>"), Some("<em>plain</em>"));
}

#[test]
fn names_that_differ_only_in_unicode_form_stay_apart_in_a_narrow_list() {
    let list = narrow("C:\\docs\\\u{e9}.txt\0C:\\docs\\e\u{301}.txt\0C:\\DOCS\\\u{c9}.txt\0\0".as_bytes());
    assert_eq!(decode_files(&list), ["C:\\docs\\\u{e9}.txt", "C:\\docs\\e\u{301}.txt"]);
}

#[test]
fn legacy_file_lists_are_read_in_their_code_page() {
    let cyrillic = |path: &[u8]| -> Option<String> {
        let letter = |byte: &u8| match *byte {
            0xb8 => Some('ё'),
            0xc0.. => char::from_u32(0x410 + u32::from(*byte - 0xc0)),
            byte => byte.is_ascii().then_some(char::from(byte)),
        };
        path.iter().map(letter).collect()
    };
    let none = |_: &[u8]| -> Option<String> { None };
    let data = narrow(&[&[67, 58, 92, 0xee, 0xf2, 0xf7, 0xb8, 0xf2, 0][..], "C:\\ОТЧЁТ\0D:\\plain\0C:\\unfinished".as_bytes()].concat());
    let read = |list: &[u8], wide: &dyn Fn(&[u8]) -> Option<String>| decode_files(narrowed(list, wide).as_deref().unwrap_or(list));
    assert_eq!(read(&data, &cyrillic), [r"C:\отчёт", r"D:\plain"]);
    assert_eq!(read(&data, &none), [r"C:\ОТЧЁТ", r"D:\plain"]);
    let double = |path: &[u8]| (path == [67, 58, 92, 0x95, 0x5c]).then(|| String::from(r"C:\表"));
    let dbcs = narrow(&[67, 58, 92, 0x95, 0, 67, 58, 92, 0x95, 0x5c, 0]);
    assert_eq!(read(&dbcs, &double), [r"C:\表"]);
    let western = |path: &[u8]| Some(path.iter().map(|byte| char::from(*byte)).collect::<String>());
    let latin = narrow(&[67, 58, 92, 0xe9, 0, 67, 58, 92, 0xe9, 58, 97, 0]);
    assert_eq!(read(&latin, &western), [r"C:\é"]);
}

#[test]
fn a_file_list_requires_a_complete_header_and_terminated_paths() {
    let mut data = narrow(&[]);
    assert!(decode_files(&data[..19]).is_empty());
    assert!(decode_files(&data).is_empty());
    data.extend_from_slice(b"C:\\a\0D:\\b");
    assert_eq!(decode_files(&data), [r"C:\a"]);
    for offset in [19, data.len(), data.len() + 1] {
        data[0] = offset as u8;
        assert!(decode_files(&data).is_empty(), "offset {offset}");
    }
    let mut wide = narrow(&[]);
    wide[16] = 1;
    wide.extend_from_slice(&encode_unicode(r"C:\a"));
    wide.extend_from_slice(&encode_unicode(r"D:\b"));
    for missing in 1..=3 {
        assert_eq!(decode_files(&wide[..wide.len() - missing]), [r"C:\a"]);
    }
}
