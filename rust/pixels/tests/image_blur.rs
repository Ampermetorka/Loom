use loom_pixels::box_blur;

#[test]
fn edge_extend_single_pass_matches_clamped_corner_average() {
    let width = 2;
    let height = 2;
    let bytes_per_row = 8;
    let mut pixels: [u8; 16] = [
        90, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0,
    ];
    box_blur(&mut pixels, width, height, bytes_per_row, 3, 1);
    assert_eq!(pixels[0], 40);
    assert_eq!(pixels[4], 20);
    assert_eq!(pixels[8], 20);
    assert_eq!(pixels[12], 10);
}

#[test]
fn invalid_input_leaves_pixels_unchanged() {
    let original: Vec<u8> = (0..48).collect();
    for (width, height, stride, kernel, passes) in [
        (0, 3, 16, 5, 3),
        (usize::MAX, 3, 16, 5, 3),
        (4, 0, 16, 5, 3),
        (4, usize::MAX, 16, 5, 3),
        (4, 3, 15, 5, 3),
        (4, 3, 16, 2, 3),
        (4, 3, 16, (-7_isize) as usize, 3),
        (4, 3, 16, 5, 0),
        (4, 3, 16, 5, usize::MAX),
        (4, 4, 16, 5, 3),
        (3, 3, 17, 5, 3),
    ] {
        let mut pixels = original.clone();
        box_blur(&mut pixels, width, height, stride, kernel, passes);
        assert_eq!(pixels, original, "{width} {height} {stride} {kernel} {passes}");
    }
    let mut empty = Vec::new();
    box_blur(&mut empty, 1, 1, 4, 3, 3);
    assert!(empty.is_empty());
}
