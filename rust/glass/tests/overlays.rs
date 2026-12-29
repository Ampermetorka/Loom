use loom_glass::press::Press;
use loom_glass::tint_rule::matrix;
use loom_glass::{
    Foreground, Rect, pack_foreground, pack_foreground_aspect, pack_foreground_content,
};

fn foreground() -> Foreground {
    Foreground {
        refraction_amount: 3.0,
        refraction_height: 4.0,
        edge_start: -6.0,
        ..Foreground::default()
    }
}

#[test]
fn an_aspect_stretches_only_the_texel_size() {
    let f = foreground();
    let plain = pack_foreground(&f, 2.0, 800, 600);
    for aspect in [None, Some(0.0), Some(-1.0)] {
        assert_eq!(pack_foreground_aspect(&f, 2.0, 800, 600, aspect), plain);
    }
    let wide = pack_foreground_aspect(&f, 2.0, 800, 600, Some(4.0));
    let mut expected = plain;
    expected[0] = (2.0 / 2400.0) as f32;
    expected[3] = (8.0 / 800.0) as f32;
    assert_ne!(wide[0], plain[0]);
    assert_ne!(wide[3], plain[3]);
    assert_eq!(wide, expected);
}

#[test]
fn a_picture_occupies_the_last_four_numbers() {
    let f = foreground();
    let plain = pack_foreground(&f, 2.0, 64, 32);
    let placed = pack_foreground_content(&f, 2.0, 64, 32, Rect::new(10.0, -4.0, 30.0, 15.0));
    assert_eq!(placed[18..], [10.0, -4.0, 30.0, 15.0]);
    assert_eq!(placed[..18], plain[..18]);
}

#[test]
fn press_scale_and_glow_follow_the_control_size() {
    assert!((Press::pressed_scale_for(44.0, 44.0) - (1.0 + 2.5 / 44.0)).abs() <= 1e-12);
    let (little, _) = Press::glow_levels(151.5);
    assert!((little - 0.1132).abs() <= 1e-12);
}

#[test]
fn tint_matrix_matches_the_closed_form() {
    let red = matrix(&[1.0, 0.219608, 0.235294, 1.0], false, false, true);
    assert_eq!(red[18], 1.0);
    assert!((red[0] / red[1] - 0.2126 / 0.7152).abs() <= 1e-9);
    let gray = matrix(&[0.5, 0.5, 0.5, 1.0], false, false, true);
    assert_eq!(gray[1], 0.0);
    assert_eq!(gray[0], gray[6]);
    let inactive = matrix(&[0.2, 0.78, 0.35, 1.0], true, false, false);
    assert_eq!(inactive[4], 0.1);
}
