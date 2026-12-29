use loom_game::PixelArt;

fn characters(text: &str) -> Vec<&str> {
    let starts = |&(_, character): &(usize, char)| character != '\u{301}';
    let mut cuts: Vec<usize> = text.char_indices().filter(starts).map(|(start, _)| start).collect();
    cuts.push(text.len());
    cuts.windows(2).map(|cut| &text[cut[0]..cut[1]]).collect()
}

#[test]
fn parser_keeps_whitespace_out_and_composed_characters_whole() {
    let palette = [("a", 0x1122_33FF), ("b", 0x6677_88FF), ("K", 0xCCDD_00FF)];
    let parse = |data, width, height, palette| PixelArt::parse(data, width, height, palette, characters);
    let ascii = parse("a\tb \r\n.\u{B}a", 2, 2, &palette).unwrap();
    assert_eq!(ascii.indices, [1, 2, 0, 1]);
    assert_eq!(ascii.palette, [0, 0x1122_33FF, 0x6677_88FF, 0xCCDD_00FF]);
    assert_eq!(parse("\u{212A}\u{2003}a", 2, 1, &palette).unwrap().indices, [3, 1]);
    assert_eq!(parse("e\u{301}", 1, 1, &[("\u{E9}", 0xABCD_EF80)]).unwrap().indices, [1]);
    let refused = parse("a?\u{301}", 2, 1, &palette).unwrap_err();
    assert_eq!(refused, "pixels data uses \"?\u{301}\", which is not in the palette");
}

#[test]
fn parser_says_what_is_wrong() {
    let parse = |data, width, height, palette: &[(&str, u32)]| {
        PixelArt::parse(data, width, height, palette, characters).unwrap_err()
    };
    let one = [("a", 255)];
    assert_eq!(parse("a", 0, 1, &one), "pixels size: is [width, height], each 1…512");
    assert_eq!(parse("a", 1, 513, &one), "pixels size: is [width, height], each 1…512");
    assert_eq!(parse("a", 1, 1, &[]), "pixels palette: has 1…60 colours");
    assert_eq!(parse("aa", 1, 1, &one), "pixels data has more than 1 pixels");
    assert_eq!(parse("a", 2, 1, &one), "pixels data has 1 pixels, size [2, 1] needs 2");
    let keys = "pixels palette keys are distinct single characters other than \".\" and space";
    for palette in [[("a", 1), (".", 2)], [("a", 1), (" ", 2)], [("\u{E9}", 1), ("e\u{301}", 2)]] {
        assert_eq!(parse("a", 1, 1, &palette), keys);
    }
}

#[test]
fn mixed_runs_and_single_pixels() {
    assert_eq!(PixelArt::decode("A1B2CBA", 3, 2, 3), Some(vec![0, 1, 2, 2, 1, 0]));
    for (text, width, height, colors) in [
        ("A1B2CBD", 3, 2, 3),
        ("A1B2CBAA", 3, 2, 3),
        ("0A", 1, 1, 2),
        ("00A", 1, 1, 2),
        ("A0", 1, 1, 2),
        ("2A00", 2, 1, 2),
        ("99999999999999999999A", 512, 512, 2),
    ] {
        assert_eq!(PixelArt::decode(text, width, height, colors), None, "{text}");
    }
}

#[test]
fn encoded_text_reads_back() {
    let indices: Vec<u8> = (0..512 * 3).map(|cell| (cell / 7 % 61) as u8).chain([4; 512]).collect();
    let art = PixelArt { width: 512, height: 4, palette: vec![0; 61], indices };
    assert_eq!(PixelArt::decode(&art.encoded(), 512, 4, 61), Some(art.indices));
}

#[test]
fn palette_channels_are_premultiplied_one_by_one() {
    let palette = vec![0xFFFF_FFFF, 0xFE01_0580, 0xFA80_40FF, 0xABCD_EF00];
    let art = PixelArt { width: 4, height: 2, palette, indices: vec![1, 0, 2, 1, 3, 5, 2, 0] };
    let rows = [
        [[127, 0, 2, 128], [0; 4], [250, 128, 64, 255], [127, 0, 2, 128]],
        [[0; 4], [0; 4], [250, 128, 64, 255], [0; 4]],
    ];
    assert_eq!(art.premultiplied_rgba(), rows.as_flattened().as_flattened());
}

#[test]
fn colour_refuses_a_sign_in_place_of_a_digit() {
    assert_eq!(PixelArt::color("#+fffff"), None);
    assert_eq!(PixelArt::color("+fffffff"), None);
    assert_eq!(PixelArt::color("#fff"), Some(0xFFFF_FFFF));
    assert_eq!(PixelArt::color("12345678"), Some(0x1234_5678));
}
