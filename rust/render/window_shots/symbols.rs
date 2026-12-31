use super::*;

const FRAME: &str = ".frame(width: 40, height: 40)";

fn icon(path: &str, height: u32) -> String {
    format!("<svg width=\"24\" height=\"{height}\" viewBox=\"0 0 24 {height}\"><path d=\"{path}\" fill=\"#00aa44\"/></svg>")
}

fn drawn(view: &str, name: &str, right_to_left: bool) -> Shot {
    let pictures = Pictures::new().icon(name, &icon("M0 0H24V12H0Z", 12), PictureLook::default());
    pictures.show();
    let source = compiled(&format!("ZStack {{ {view} }}.fillWidth().fillHeight().background(\"#ffffff\")"), Trust::App);
    Shown::directed(&source, [60.; 2], 2., 0., Trust::App, right_to_left).shots(&[0., 0.1])
}

fn star(view: &str) -> Shot {
    drawn(view, "star", false)
}

fn bar(width: u32, height: u32) -> String {
    format!("Rect().fill(\"#00aa44\").frame(width: {width}, height: {height})")
}

fn room(view: &str, stack: &str, right_to_left: bool) -> Shot {
    drawn(&format!("{stack}(spacing: 0) {{ {view} {} }}.frame(width: 60, height: 60)", bar(4, 4)), "star", right_to_left)
}

fn hole(width: u32, height: u32) -> String {
    format!("Rect().frame(width: {width}, height: {height}).opacity(0)")
}

#[test]
fn a_missing_symbol_draws_its_fallback_in_the_symbol_color() {
    let shot = |image: &str| {
        let pictures = Pictures::new().icon("icon.optionLock", &icon("M2 2H22V12H2Z", 24), PictureLook::default()).icon("star", &icon("M2 2H12V22H2Z", 24), PictureLook::default());
        pictures.show();
        Shown::open(&format!("ZStack {{ {image}.frame(width: 24, height: 24) }}"), 40., 40., 2.).shots(&[0., 0.1])
    };
    let (missing, lock) = ("Image(\"no.such.symbol\").symbol(fallback: \"icon.optionLock\")", "Image(\"icon.optionLock\")");
    let (blank, red) = (shot("Rect()"), shot(&format!("{lock}.tint(\"#FF0000\")")));
    assert_ne!(red, blank);
    assert_ne!(red, shot(lock));
    assert_eq!(shot(&format!("{missing}.color(\"#FF0000\")")), red);
    assert_eq!(shot(&format!("{missing}.color(\"#0000FF\").tint(\"#FF0000\")")), red);
    assert_eq!(shot(missing), shot(&format!("{lock}.tint(.accent)")));
    assert_eq!(shot("Image(\"star\").symbol(fallback: \"icon.optionLock\")"), shot("Image(\"star\")"));
    assert_eq!(shot("Image(\"no.such.symbol\").symbol(size: 12)"), blank);
}

#[test]
fn a_symbol_has_its_size_and_not_that_of_the_frame() {
    for (symbol, width, height) in [("", 40, 20), (".symbol(size: 12)", 12, 6), (".symbol(size: 90)", 40, 20), (".symbol(weight: .semibold)", 40, 20)] {
        assert_eq!(star(&format!("Image(\"star\"){symbol}{FRAME}")), star(&bar(width, height)), "{symbol}");
    }
}

#[test]
fn a_content_mode_places_the_symbol_as_a_picture_of_its_size() {
    for (mode, size, frame, width, height) in [("center", 12, FRAME, 12, 6), ("fit", 12, FRAME, 40, 20), ("center", 48, ".frame(width: 20, height: 40)", 20, 24)] {
        assert_eq!(star(&format!("Image(\"star\").contentMode(\"{mode}\").symbol(size: {size}){frame}")), star(&bar(width, height)), "{mode} {size}");
    }
}

#[test]
fn a_symbol_without_a_frame_takes_its_own_room() {
    assert_eq!(star(&format!("HStack {{ Image(\"star\").symbol(size: 12) {} }}", bar(4, 4))), star(&format!("HStack {{ {} {} }}", bar(12, 6), bar(4, 4))));
}

#[test]
fn a_system_symbol_is_drawn_in_its_color_at_its_size() {
    let lock = |modifiers: &str| star(&format!("Image(\"lock.fill\").symbol(size: 12){modifiers}{FRAME}"));
    let small = lock("");
    assert_ne!(small, star(&format!("Rect(){FRAME}")));
    for modifiers in [".symbol(size: 24)", ".symbol(size: 12, weight: .black)", ".contentMode(\"fit\")", ".color(\"#FF0000\")"] {
        assert_ne!(small, lock(modifiers), "{modifiers}");
    }
    assert_eq!(small, star(&format!("Image(\"lock.fill\").symbol(size: 12, fallback: \"icon.star\"){FRAME}")));
}

#[test]
fn an_icon_of_the_same_name_is_drawn_instead_of_the_symbol() {
    let lock = "Image(\"lock.fill\").symbol(size: 12)";
    assert_eq!(drawn(lock, "lock.fill", false), star(&bar(12, 6)));
    assert_ne!(drawn(lock, "lock.fill", false), star(lock));
}

#[test]
fn the_box_of_a_symbol_follows_its_weight() {
    for (weight, width, height) in [("", 26, 6), (", weight: .bold", 27, 8)] {
        assert_eq!(room(&format!("Image(\"minus\").symbol(size: 24{weight}).opacity(0)"), "VStack", false), room(&hole(width, height), "VStack", false), "{weight}");
    }
}

#[test]
fn a_box_stays_the_same_from_right_to_left() {
    let symbol = "Image(\"chevron.right\").symbol(size: 19)";
    for right_to_left in [false, true] {
        assert_eq!(room(&format!("{symbol}.opacity(0)"), "HStack", right_to_left), room(&hole(14, 20), "HStack", right_to_left));
    }
    let drawn = room(symbol, "HStack", true);
    assert_ne!(room(symbol, "HStack", false), drawn);
    assert_ne!(room(&format!("{symbol}.flipsForRightToLeft()"), "HStack", true), drawn);
}

#[test]
fn the_composed_symbols_are_drawn() {
    let blank = star(&format!("Rect(){FRAME}"));
    for name in ["lock.shield.fill", "lock.shield", "xmark.octagon.fill", "xmark.diamond", "checkmark.diamond", "square.dashed", "rectangle.bottomthird.inset.filled"] {
        assert_ne!(star(&format!("Image(\"{name}\").symbol(size: 24){FRAME}")), blank, "{name}");
    }
    let shield = |weight: &str| star(&format!("Image(\"lock.shield.fill\").symbol(size: 24{weight}){FRAME}"));
    assert_ne!(shield(""), shield(", weight: .bold"));
}

#[test]
fn an_icon_of_a_set_has_its_size_and_the_ink_of_the_view() {
    let card = PictureLook { is_template: true, ..PictureLook::default() };
    let shot = |view: &str| {
        let pictures = Pictures::new().icon("card", "<svg width=\"20\" height=\"10\"><rect width=\"20\" height=\"10\" fill=\"#ff0000\"/></svg>", card);
        pictures.show();
        Shown::open(&format!("ZStack {{ {view} }}"), 60., 60., 2.).shots(&[0., 0.1])
    };
    for (modifiers, color) in [("", ".accent"), (".color(\"#00ff00\")", "\"#00ff00\""), (".tint(\"#0000ff\")", "\"#0000ff\""), (".renderingMode(\"original\")", "\"#ff0000\"")] {
        assert_eq!(shot(&format!("Image(\"card\"){modifiers}")), shot(&format!("Rect().fill({color}).frame(width: 20, height: 10)")), "{modifiers}");
    }
}
