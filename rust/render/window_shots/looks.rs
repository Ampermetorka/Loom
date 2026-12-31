use super::*;

fn page(body: &str, size: [f64; 2], scale: f32) -> Shown {
    Shown::open_at(&format!("ZStack {{ {body} }}.fillWidth().fillHeight().background(\"#ffffff\")"), size, scale, 0.)
}

#[test]
fn a_picture_leans_with_the_pointer() {
    let open = |modifier: &str| Shown::open(&format!("ZStack {{ Rect().fill(\"#ff0000\").frame(width: 40, height: 40){modifier} }}.fillWidth().fillHeight().id(\"card\")"), 100., 100., 1.);
    let rest = open("").shot();
    let mut tilted = open(".pointerTransform(reference: \"card\", parallaxX: 20, raw: true)");
    assert_eq!(tilted.shot(), rest);
    assert_ne!(tilted.hover(99., 50.).play(180).shot(), rest);
    assert_eq!(tilted.hover(150., 50.).play(180).shot(), rest);
}

#[test]
fn a_checkmark_is_drawn_and_makes_room_for_itself() {
    let icon = |width: u32, height: u32| format!("<svg width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\"><path d=\"M2 2H9V9H2Z\" fill=\"#00aa44\"/></svg>");
    let pictures = Pictures::new().icon("box", &icon(16, 20), PictureLook::default()).icon("tick", &icon(24, 14), PictureLook::default());
    pictures.show();
    let marked = "Image(\"box\").checkmark(\"tick\")";
    assert_eq!(page(&format!("{marked}.id(\"mark\")"), [100.; 2], 1.).size_of("mark"), [24., 20.]);
    let shot = |view: &str| page(view, [40.; 2], 2.).shot();
    let room = ".frame(width: 24, height: 20)";
    let plain = shot(&format!("Image(\"box\"){room}"));
    assert_eq!(shot(&format!("{marked}.selected(false){room}")), plain);
    assert_ne!(shot(&format!("{marked}.selected(true){room}")), plain);
    let pair = shot("Image(\"box\") Image(\"tick\")");
    for frame in ["", ".frame(width: 10, height: 10)", ".frame(width: 36, height: 36)", ".frame(width: 36, height: 36).clip()"] {
        assert_eq!(shot(&format!("{marked}.selected(true){frame}")), pair, "{frame}");
    }
    assert_ne!(shot(&format!("{marked}.selected(true).frame(width: 10, height: 10).clip()")), pair);
    let symbol = ".symbol(size: 12).frame(width: 36, height: 36)";
    assert_eq!(shot(&format!("{marked}.selected(true){symbol}")), shot(&format!("Image(\"box\"){symbol} Image(\"tick\"){symbol}")));
}

#[test]
fn a_view_draws_the_font_features_it_inherits() {
    let shot = |inner: &str, outer: &str| page(&format!("VStack {{ Text(\"1234\").color(\"#000000\"){inner} }}{outer}"), [80., 40.], 2.).shot();
    let raised = shot("", ".fontFeatures([\"sups\"])");
    assert_eq!(raised, shot(".fontFeatures([\"none\", \"sups\"])", ""));
    assert_ne!(raised, shot("", ""));
}

fn gray_pictures() -> Pictures {
    let square = |color: &str| format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"20\" height=\"20\" viewBox=\"0 0 20 20\"><rect x=\"2\" y=\"2\" width=\"16\" height=\"16\" fill=\"{color}\"/></svg>");
    let own = PictureLook::default();
    Pictures::new()
        .icon("red", &square("#ff0000"), own)
        .icon("gray", &square("#7f7f7f"), own)
        .icon("own", &square("currentColor"), own)
        .bitmap("cover", [32, 24], 1., |x, y| [(x * 8) as u8, (y * 10) as u8, 200, 255])
}

#[test]
fn a_picture_turns_gray_unless_a_tint_wins() {
    let pictures = gray_pictures();
    pictures.show();
    let cover = |modifiers: &str| page(&format!("Image(\"cover\").contentMode(.fill).frame(width: 60, height: 60){modifiers}"), [100.; 2], 1.).shot();
    let (plain, gray) = (cover(""), cover(".grayscale(linear: true)"));
    assert_ne!(gray, plain);
    assert!(gray.picture.pixels().all(|pixel| { let [r, g, b, _] = pixel.0; r.abs_diff(g) <= 1 && g.abs_diff(b) <= 1 }));
    assert!(gray.rgb(50., 50.) != [255; 3]);
    assert_eq!(cover(".grayscale(linear: false)"), plain);
    assert_eq!(cover(".tint(.accent).grayscale(linear: true)"), cover(".tint(.accent)"));
}

#[test]
fn an_icon_turns_gray_with_the_same_luminance() {
    let pictures = gray_pictures();
    pictures.show();
    let icon = |name: &str, modifiers: &str| page(&format!("Image(\"{name}\").frame(width: 40, height: 40){modifiers}"), [100.; 2], 1.).shot();
    let gray = icon("red", ".grayscale(linear: true)");
    assert_ne!(icon("red", ""), gray);
    assert_eq!(icon("gray", ""), icon("gray", ".grayscale(linear: true)"));
    let named = icon("own", ".color(\"#828282\")");
    assert_eq!(icon("own", ".color(\"#ff0000\").grayscale(linear: true)"), named);
    assert_eq!(gray, named);
}

#[test]
fn a_mask_of_keyframes_cuts_holds_and_goes() {
    let source = include_str!("../../../Devkit/desktop/fixtures/keyframes.mask-rect.loom");
    for dark in [false, true] {
        let open = |source: &str| {
            let mut shown = Shown::open(source, 96., 96., 1.);
            shown.dark(dark);
            shown
        };
        let still = |region: &str| open(&source.replace("reference = false", "reference = true").replace("[0, 0, 64, 64]", region)).shot();
        let mut masked = open(source);
        masked.shot();
        assert_eq!(masked.at(0.5).shot(), still("[16, 12, 24, 20]"), "{dark}");
        let held = masked.at(5.).shot();
        assert_eq!(held, still("[40, 24, 24, 32]"), "{dark}");
        assert_eq!(masked.send("clearTrack", &[]).shot(), still("[0, 0, 64, 64]"), "{dark}");
    }
}

#[test]
fn a_sprite_shows_the_picture_of_a_file() {
    let pictures = Pictures::new().bitmap("two", [2, 1], 1., |x, _| if x == 0 { [0, 0, 0, 255] } else { [255; 4] });
    pictures.show();
    let shot = |body: &str| Shown::open(&format!("import p2d\nspritesheet two(image: \"two\", frame: [2, 1], clips: [\"idle\": [\"frames\": [0]]], columns: 1)\nZStack(align: .topLeading) {{ {body} }}.frame(width: 160, height: 120)"), 160., 120., 1.).shots(&[0., 0.2]);
    let half = |color: &str, x: u32| format!("Rect().fill(\"{color}\").frame(width: 32, height: 32).offset(x: {x}, y: 8)\n");
    assert_eq!(shot("Sprite(\"two\", scale: 32).offset(x: 8, y: 8)"), shot(&(half("#000000", 8) + &half("#ffffff", 40))));
}

#[test]
fn a_rolling_text_has_the_size_of_its_end() {
    let open = |roll: &str| page(&format!("Text(\"$1,234.56\").font(size: 34).id(\"sum\"){roll}"), [320., 160.], 1.);
    let (mut plain, mut pending) = (open(""), open(".roll(pending: true, at: 0)"));
    assert_eq!(pending.size_of("sum"), plain.size_of("sum"));
    assert_ne!(pending.shot(), plain.shot());
}

#[test]
fn filled_and_centered_pictures_round_their_corners_without_a_clip() {
    let pictures = Pictures::new()
        .bitmap("photo", [160, 120], 1., |x, y| [x as u8, y as u8, 90, 255])
        .icon("tile", "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 120 120\"><rect x=\"0\" y=\"0\" width=\"120\" height=\"120\" fill=\"#2060c0\"/></svg>", PictureLook::default());
    pictures.show();
    let shot = |name: &str, mode: &str, corners: &str| page(&format!("Image(\"{name}\").contentMode(\"{mode}\").frame(width: 80, height: 80){corners}"), [120.; 2], 1.).shot();
    for (name, mode) in [("photo", "fill"), ("photo", "center"), ("tile", "fill"), ("tile", "center")] {
        let rounded = shot(name, mode, ".cornerRadius(40)");
        assert_eq!(rounded, shot(name, mode, ".cornerRadius(40).clip()"), "{name} {mode}");
        assert_ne!(rounded, shot(name, mode, ""), "{name} {mode}");
    }
    for mode in ["fit", "stretch"] {
        assert_eq!(shot("photo", mode, ".cornerRadius(40)"), shot("photo", mode, ""), "{mode}");
    }
}

#[test]
fn the_pattern_of_a_wallpaper_follows_its_options() {
    let pictures = Pictures::new().bitmap("stars", [60, 40], 1., |x, y| [0, 0, 0, if (x / 6 + y / 9) % 3 == 0 { 255 } else { 20 }]);
    pictures.show();
    let wall = |colors: &str, options: &str, modifiers: &str| {
        Shown::open(&format!("ZStack {{ Rect().gradient(colors: [{colors}], type: \"wallpaper\"{options}).frame(width: 120, height: 100){modifiers} }}.fillWidth().fillHeight().background(\"#ffffff\")"), 160., 120., 2.).shots(&[0., 0.1])
    };
    let two = "\"#6080a0\", \"#6080a0\"";
    let stars = ", pattern: \"stars\"";
    let (plain, mixed) = (wall(two, "", ""), wall(two, stars, ""));
    assert_ne!(plain, mixed);
    for options in [", pattern: \"stars\", intensity: 0", ", pattern: \"missing\""] {
        assert_eq!(plain, wall(two, options, ""), "{options}");
    }
    for (options, modifiers) in [(", intensity: 100", ""), (", invert: true", ""), (", patternSize: [300, 100]", ""), (", canvas: [300, 300]", ""), ("", ".cornerRadius(30)"), ("", ".opacity(0.5)")] {
        assert_ne!(mixed, wall(two, &format!("{stars}{options}"), modifiers), "{options}{modifiers}");
    }
    let turn = ".rotation3D(30, axis: \"y\")";
    let flat = wall(two, ", pattern: \"missing\"", turn);
    assert_ne!(flat, wall(two, stars, turn));
    assert_ne!(wall("", stars, ""), wall(two, "", ".hidden(true)"));
}
