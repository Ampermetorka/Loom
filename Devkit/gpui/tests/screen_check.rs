use loom_tools::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn screen(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/check_screens").join(name).with_extension("loom")
}

fn check(name: &str, options: &[&str]) -> (i32, String, String) {
    run(&screen(name), options)
}

fn run(file: &Path, options: &[&str]) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_loom-tools"))
        .arg(file)
        .arg("--check")
        .args(options)
        .output()
        .unwrap();
    let shown = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap().trim_end().to_owned();
    (output.status.code().unwrap(), shown(output.stdout), shown(output.stderr))
}

fn finds(name: &str, expected: &[&str]) {
    let (code, text, _) = check(name, &[]);
    assert_eq!(text.lines().collect::<Vec<_>>(), expected, "{name}");
    assert_eq!(code, i32::from(!expected.is_empty()), "{name}");
}

#[test]
fn one_blank_list_row_frame_is_reported_once() {
    finds("flash", &[
        "flash.loom:6: flashes: row goes blank for one frame and returns unchanged (scroll/list/vstack[0], data mock, step open, frame 13)",
    ]);
    finds("flash-fixed", &[]);
}

#[test]
fn rows_that_grow_later_are_reported() {
    finds("grows", &[
        "grows.loom:8: rows-jump: moves 120 pt at once although nothing moved it (scroll/list/vstack[1]/text, data mock, step open, frame 13)",
        "grows.loom:9: rows-jump: moves 120 pt at once although nothing moved it (scroll/list/vstack[1]/rect, data mock, step open, frame 13)",
    ]);
    finds("grows-fixed", &[]);
}

#[test]
fn an_avatar_that_jumps_while_scrolling_is_reported() {
    finds("avatars", &[
        "avatars.loom:8: rows-jump: moves -80 pt at once although nothing moved it (scroll/list/hstack[0]/circle, data mock, step scroll, frame 107)",
    ]);
    finds("avatars-fixed", &[]);
}

#[test]
fn an_arriving_picture_that_moves_rows_is_reported() {
    finds("photos", &[
        "photos.loom:7: rows-jump: moves 73 pt at once although nothing moved it (scroll/list/vstack[1]/text, data mock, step open, frame 14)",
        "photos.loom:8: rows-jump: moves 73 pt at once although nothing moved it (scroll/list/vstack[1]/image, data mock, step open, frame 14)",
    ]);
    finds("photos-fixed", &[]);
}

#[test]
fn a_row_moved_by_a_clock_is_reported() {
    finds("clock", &[
        "clock.loom:7: rows-jump: moves 30 pt at once although nothing moved it (low, data mock, step open, frame 30)",
    ]);
}

#[test]
fn a_run_reports_its_data_steps_and_the_same_findings_twice() {
    let folder = Folder::new("twice");
    let reports = ["first.json", "second.json"].map(|name| {
        let json = folder.path(name);
        assert_eq!(check("photos", &["--json", &json]).0, 1);
        read(&json)
    });
    let runs = list(&reports[0], "runs");
    let ran = runs.iter().map(|run| (text(run, "data"), number(run, "rows"))).collect::<Vec<_>>();
    assert_eq!(ran, [("mock", 4), ("none", 0), ("one", 1), ("many", 20_000)].map(|(name, rows)| (name.to_owned(), rows)));
    let steps = list(&runs[0], "steps").iter().map(Value::text).collect::<Vec<_>>();
    assert_eq!(steps, ["open", "scroll", "resize", "close"]);
    assert_eq!(list(&reports[0], "findings"), list(&reports[1], "findings"));
    assert!(reports[0].as_record().unwrap().get("pictures").is_none());
}

#[test]
fn a_frame_that_cannot_be_taken_ends_the_check_with_an_error() {
    let folder = Folder::new("secret");
    let file = folder.write("secret.loom", "Rect().frame(width: 20, height: 20).preventsCapture(true).keyframes(rotation: [0, 360], duration: 1, repeat: true)");
    let (code, text, error) = run(&file, &["--data", "mock", "--steps", "open"]);
    assert_eq!((code, text.as_str()), (2, ""), "{error}");
    assert!(error.contains("protected capture"), "{error}");
}

#[test]
fn inserted_revealed_and_reordered_rows_are_not_reported() {
    finds("meant", &[]);
}

#[test]
fn drawing_without_a_change_of_the_picture_is_reported() {
    finds("needless", &[
        "needless.loom:4: needless-drawing: asks for a new frame 15 times in a row although the picture stays the same (vstack/rect, data mock, step open, frame 16)",
    ]);
    finds("ticks", &[
        "ticks.loom:4: needless-drawing: changes 15 times in a row although the picture stays the same (vstack/rect, data mock, step open, frame 16)",
    ]);
    for name in ["needless-fixed", "ticks-fixed", "lively"] {
        finds(name, &[]);
    }
}

#[test]
fn a_loop_that_builds_every_row_is_given_fewer_rows() {
    let (code, text, runs) = check("nested", &["--data", "many"]);
    assert_eq!((code, text.as_str()), (0, ""));
    assert!(runs.starts_with("many: 200 rows, 238 frames"), "{runs}");
}

#[test]
fn unknown_names_and_options_are_refused() {
    for (options, message) in [
        (&["--data", "some"][..], "unknown data some; data: mock, none, one, many"),
        (&["--steps", "jump"], "unknown step jump; steps: open, scroll, resize, close"),
        (&["--find", "unknown-kind"], "unknown finding unknown-kind; findings: rows-jump, flashes, needless-drawing"),
        (&["--json"], "--json needs a value"),
    ] {
        assert_eq!(check("grows", options), (2, String::new(), message.into()));
    }
    assert_eq!(check("grows", &["--shot", "a.png"]).0, 2);
    for option in ["--data", "--pictures"] {
        let window = Command::new(env!("CARGO_BIN_EXE_loom-tools")).arg(screen("grows")).args([option, "none"]).output().unwrap();
        assert!(!window.status.success() && window.stdout.is_empty(), "{option}");
    }
}

fn read(file: &str) -> Value {
    json::parse(&fs::read_to_string(file).unwrap()).unwrap()
}

fn list<'a>(value: &'a Value, name: &str) -> &'a [Value] {
    value.as_record().and_then(|fields| fields.get(name)).and_then(Value::as_list).unwrap()
}

fn number(value: &Value, name: &str) -> i64 {
    value.as_record().and_then(|fields| fields.get(name)).and_then(Value::as_int).unwrap()
}

fn text(value: &Value, name: &str) -> String {
    value.as_record().and_then(|fields| fields.get(name)).map(Value::text).unwrap()
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("loom-check-{name}-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    fn path(&self, name: &str) -> String {
        self.0.join(name).to_str().unwrap().to_owned()
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let file = self.0.join(name);
        fs::write(&file, text).unwrap();
        file
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_picture_directory_is_never_reused_and_json_must_be_separate() {
    let folder = Folder::new("separate");
    let [taken, fresh, alias] = ["", "Shots", "shots/light-narrow-normal-ltr-none.png"].map(|name| folder.path(name));
    let [inside, orphan, report] = ["Shots/inside.json", "nowhere/report.json", "report.json"].map(|name| folder.path(name));
    fs::write(&report, "preserve").unwrap();
    for (options, message) in [
        (vec!["--pictures", &taken], "picture directory already exists"),
        (vec!["--pictures", &fresh, "--json", &fresh], "--json must be outside the new picture directory"),
        (vec!["--pictures", &fresh, "--json", &inside], "--json needs an existing parent directory"),
        (vec!["--pictures", &fresh, "--json", &alias], "--json needs an existing parent directory"),
        (vec!["--pictures", &fresh, "--json", &orphan], "--json needs an existing parent directory"),
        (vec!["--pictures", &fresh, "--json", &report], "--pictures requires a new --json file"),
        (vec!["--pictures", &fresh, "--theme", "Night"], "--pictures needs both Day and Night"),
        (vec!["--pictures", &fresh, "--data", "one,one"], "--pictures needs one or more distinct data names"),
    ] {
        let (code, text, error) = check("grows", &options);
        assert_eq!((code, text.as_str()), (2, ""), "{options:?}: {error}");
        assert!(error.contains(message), "{options:?}: {error}");
    }
    assert_eq!(fs::read_to_string(&report).unwrap(), "preserve");
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
}

#[test]
fn eager_rows_are_capped_in_an_ordinary_check_and_in_all_pictures() {
    let folder = Folder::new("eager");
    let file = folder.write("eager.loom", r#"
state rows = [["id": 0, "title": "Row"]]
VStack(spacing: 0) {
    for row in rows key row.id {
        Rect().frame(width: 8, height: 2)
    }
}
"#);
    let [pictures, json] = ["pictures", "report.json"].map(|name| folder.path(name));
    let (code, _, error) = run(&file, &["--data", "many", "--steps", "close", "--pictures", &pictures, "--json", &json]);
    assert_eq!(code, 0, "{error}");
    let report = read(&json);
    assert_eq!(number(&list(&report, "runs")[0], "rows"), 200);
    let taken = list(&report, "pictures");
    assert_eq!(taken.len(), 16);
    assert!(taken.iter().all(|picture| number(picture, "rows") == 200 && number(picture, "frame") == 44));
    for (name, page) in [("light", [239, 239, 243, 255]), ("dark", [28, 28, 30, 255])] {
        let image = image::open(Path::new(&pictures).join(format!("{name}-narrow-normal-ltr-many.png"))).unwrap();
        assert_eq!(image.to_rgba8().get_pixel(0, 719).0, page, "{name}");
    }
}

#[test]
fn a_check_saves_pictures_only_when_asked() {
    let folder = Folder::new("pictures");
    let file = folder.write("screen.loom", r##"
ZStack(alignment: .topLeading) {
    Rect().fill("#d41f38").fillWidth().fillHeight()
    ZStack {}.frame(width: 100, height: 100).glass(radius: 10, tint: [1, 1, 1, 1], tintAlpha: 0.6).offset(x: 20, y: 20)
}.fillWidth().fillHeight()
"##);
    let [pictures, json] = ["pictures", "report.json"].map(|name| folder.path(name));
    let options = ["--data", "none", "--steps", "open"];
    assert_eq!(run(&file, &options).0, 0);
    let options = [&options[..], &["--pictures", &pictures, "--json", &json]].concat();
    let (code, saved, error) = run(&file, &options);
    assert_eq!((code, saved), (0, format!("Saved 16 pictures in {pictures}")), "{error}");
    let report = read(&json);
    assert!(list(&report, "pictures").iter().all(|picture| {
        number(picture, "rows") == 0 && text(picture, "step") == "open" && number(picture, "frame") == 44
    }));
    assert_eq!(fs::read_dir(&pictures).unwrap().count(), 16);
    let again = run(&file, &["--pictures", &pictures]);
    assert_eq!((again.0, again.1.as_str()), (2, ""));
    let image = image::open(Path::new(&pictures).join("dark-wide-long-ltr-none.png")).unwrap().to_rgba8();
    assert_eq!(image.dimensions(), (1080, 720));
    assert_eq!(image.get_pixel(540, 360).0, [212, 31, 56, 255]);
    assert_ne!(image.get_pixel(60, 60), image.get_pixel(540, 360));
}

#[test]
fn drive_lays_out_with_the_theme_the_icons_and_the_pictures_beside_the_page() {
    let folder = Folder::new("drive");
    let file = folder.write("screen.loom", r#"
VStack {
    Text("Title").font(.title).id("title")
    Image("icon.back").id("icon")
    Image("photo").id("photo")
}
"#);
    for (name, side) in [("", 40), ("given/", 20)] {
        for part in ["theme", "icons", "media"] {
            fs::create_dir_all(folder.path(&format!("{name}{part}"))).unwrap();
        }
        let theme = format!(r#"{{"Day":{{"colors":{{}},"fonts":{{"title":[{side},"regular"]}},"isDark":false}}}}"#);
        let icon = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {side} {side}"><path d="M0 0H8V8H0Z" fill="#000"/></svg>"##);
        folder.write(&format!("{name}theme/themes.json"), &theme);
        folder.write(&format!("{name}icons/back.svg"), &icon);
        folder.write(&format!("{name}media/media.json"), r#"{"photo": "photo.png"}"#);
        image::RgbImage::new(side, side * 2).save(folder.path(&format!("{name}media/photo.png"))).unwrap();
    }
    let sizes = |options: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_loom-tools")).arg(&file).arg("--drive").args(options).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let page = json::parse(std::str::from_utf8(&output.stdout).unwrap()).unwrap();
        ["title", "icon", "photo"].map(|id| {
            let row = list(&page, "rows").iter().find(|row| row.as_record().unwrap().get("id") == Some(&Value::string(id)));
            list(row.unwrap(), "frame")[3].as_double().unwrap()
        })
    };
    let [theme, icons, media] = ["given/theme/themes.json", "given/icons", "given/media/media.json"].map(|name| folder.path(name));
    let [title, icon, photo] = sizes(&[]);
    let [small_title, small_icon, small_photo] = sizes(&["--theme", &theme, "--icons", &icons, "--media", &media]);
    assert_eq!([icon, photo, small_icon, small_photo], [40., 80., 20., 40.]);
    assert!(title > small_title * 1.8, "{title} {small_title}");
}

#[test]
fn icons_of_a_folder_keep_their_colors_plate_turn_and_size() {
    let folder = Folder::new("icon-looks");
    fs::create_dir_all(folder.path("icons")).unwrap();
    folder.write("icons/mark.svg", r##"<svg width="18" height="12" viewBox="0 0 18 12"><path d="M0 0H18V4H6V12H0Z" fill="currentColor"/><rect x="12" y="8" width="6" height="4" fill="#00aa44"/></svg>"##);
    folder.write("icons/icons.json", r##"{
        "plain": {"file": "mark.svg", "plate": "round:red:2", "tint": null, "note": 1},
        "large": {"file": "mark.svg", "zoom": 1.5},
        "square": {"file": "mark.svg", "plate": "square:#3478f6:3:24"},
        "badge": {"file": "mark.svg", "plate": "circle:#ff9500:1:24", "tint": "#0000ff", "mirror": true, "flip": true},
        "tinted": {"file": "mark.svg", "tint": "#ff0000", "mirror": true}
    }"##);
    let shot = |name: &str| {
        let file = folder.write("screen.loom", &format!(r##"ZStack(alignment: .topLeading) {{ Image("{name}").color("#00aaff").id("icon") }}"##));
        let picture = folder.path("shot.png");
        let output = Command::new(env!("CARGO_BIN_EXE_loom-tools"))
            .arg(file)
            .args(["--drive", "--scale", "1", "--out", &picture])
            .output()
            .unwrap();
        assert!(output.status.success(), "{name}: {}", String::from_utf8_lossy(&output.stderr));
        let page = json::parse(std::str::from_utf8(&output.stdout).unwrap()).unwrap();
        let icon = list(&page, "rows").iter().find(|row| row.as_record().unwrap().get("id") == Some(&Value::string("icon"))).unwrap();
        let [x, y, width, height] = [0, 1, 2, 3].map(|i| list(icon, "frame")[i].as_double().unwrap());
        let image = image::open(picture).unwrap().to_rgba8();
        let at = move |column: f64, row: f64| image.get_pixel((x + column) as u32, (y + row) as u32).0;
        ([width, height], at)
    };
    let (sky, green, none) = ([0, 170, 255, 255], [0, 170, 68, 255], [0; 4]);
    let (red, blue, plate, orange) = ([255, 0, 0, 255], [0, 0, 255, 255], [52, 120, 246, 255], [255, 149, 0, 255]);
    for (name, size, pixels) in [
        ("plain", [18., 12.], [((1., 1.), sky), ((15., 10.), green), ((9., 9.), none)]),
        ("large", [27., 18.], [((1., 1.), sky), ((22., 15.), green), ((13., 13.), none)]),
        ("square", [24., 24.], [((4., 7.), sky), ((18., 16.), green), ((12., 12.), plate)]),
        ("badge", [24., 24.], [((19., 16.), blue), ((5., 7.), blue), ((12., 12.), orange)]),
        ("tinted", [18., 12.], [((16., 10.), red), ((2., 10.), red), ((9., 9.), none)]),
        ("theme:mark:#ff0000", [18., 12.], [((1., 10.), red), ((15., 10.), red), ((9., 9.), none)]),
    ] {
        let (shown, at) = shot(name);
        assert_eq!(shown, size, "{name}");
        for ((column, row), color) in pixels {
            assert_eq!(at(column, row), color, "{name} at {column}, {row}");
        }
    }
    folder.write("icons/icons.json", r#"{"plain": {"file": "mark.svg", "tint": 5}}"#);
    let output = Command::new(env!("CARGO_BIN_EXE_loom-tools")).arg(folder.path("screen.loom")).arg("--drive").output().unwrap();
    assert!(String::from_utf8_lossy(&output.stderr).contains("plain is not an icon"));
}
