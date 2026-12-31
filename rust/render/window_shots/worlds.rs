use super::*;

const FILL: &str = ".frame(width: 320, height: 480)";

fn open(source: &str) -> Shown {
    let mut shown = Shown::open(source, 320., 480., 1.);
    glass::set_window_effects(true);
    shown.lit();
    shown
}

fn shot(source: &str) -> Shot {
    open(source).shot()
}

fn boxed(body: &str, content: &str, color: &str) -> Shot {
    shot(&format!("Physics(gravity: [0, 0], paused: true) {{ VStack {{ {content} }}.frame(width: 80, height: 80).background(\"{color}\").offset(x: 100, y: 200){body} }}{FILL}"))
}

impl Shown {
    fn does(&mut self, name: &str) -> &mut Self {
        let now = self.surface.now;
        self.send(name, &[]).at(now)
    }

    fn letters(&self) -> (usize, usize) {
        self.page.snapshot().unwrap().display.drawing().and_then(|scene| scene.letter_stats()).unwrap_or_default()
    }

    fn letter_frames(&mut self, id: &str) -> Vec<loom_render::Frame> {
        let instance = self.page.named_instance(id).unwrap() as usize;
        let shown = self.page.snapshot().unwrap();
        let element = shown.layout.element(instance).unwrap();
        shown.layout.physical_letters(element).unwrap().letters.iter().map(|letter| letter.frame).collect()
    }
}

#[test]
fn the_links_of_a_rope_are_drawn() {
    let rope = |arguments: &str| shot(&format!("ZStack {{ Physics(gravity: [0, 0]) {{ Circle().fill(\"#ff0000\").frame(width: 20, height: 20).offset(x: 100, y: 200).body(.dynamic).joint(kind: .rope, anchor: [110, 40]{arguments}).id(\"ball\") }}{FILL} }}.background(\"#ffffff\")"));
    assert_eq!(distinct(&["", ", links: 6, width: 8", ", links: 6, width: 8, color: \"#00ff00\""].map(rope)), 3);
}

#[test]
fn every_soft_kind_is_drawn_in_its_own_shape_and_color() {
    let kinds = ["soft", "rope", "cloth", "fluid", "particles"];
    let body = |kind: &str| format!(".body(.{kind}, pinned: true)");
    let mut shots: Vec<_> = kinds.iter().map(|kind| boxed(&body(kind), "", "#ff0000")).collect();
    for (kind, red) in kinds.iter().zip(&shots) {
        assert_ne!(red, &boxed(&body(kind), "", "#00ff00"), "{kind}");
    }
    shots.push(boxed("", "", "#ff0000"));
    assert_eq!(distinct(&shots), kinds.len() + 1);
}

#[test]
fn only_a_soft_body_shows_its_content() {
    let content = "Rect().fill(\"#ffffff\").frame(width: 30, height: 30)";
    let drawn = |body: &str, content: &str| boxed(body, content, "#ff0000");
    assert_ne!(drawn(".body(.soft)", content), drawn(".body(.soft)", ""));
    for kind in [".body(.cloth, pinned: true)", ".body(.fluid, pinned: true)"] {
        assert_eq!(drawn(kind, content), drawn(kind, ""), "{kind}");
    }
}

#[test]
fn the_picture_follows_the_body() {
    let source = |offset: &str| format!("import p2d\non place(x, y, angle) {{ p2d.place(\"bar\", x, y, angle) }}\nPhysics(gravity: [0, 0]) {{ Rect().fill(\"#ff0000\").frame(width: 60, height: 20){offset}.body(.dynamic).id(\"bar\") }}{FILL}");
    let placed = |offset: &str, place: [f64; 3]| {
        let mut shown = open(&source(offset));
        shown.send("place", &place.map(StateInput::Double)).at(0.).shot()
    };
    let offset = ".offset(x: 20, y: 20)";
    let start = shot(&source(offset));
    assert_eq!(placed(offset, [50., 30., 0.]), start);
    assert_eq!(placed("", [50., 30., 0.]), start);
    assert_ne!(shot(&source("")), start);
    assert_eq!(distinct(&[start, placed(offset, [200., 300., 0.]), placed(offset, [200., 300., 90.]), placed(offset, [200., 300., 30.])]), 4);
}

fn shattered(children: &str, style: &str) -> Shot {
    open(&format!("Physics(gravity: [0, 1000]) {{ {children} }}{FILL}{style}")).play(120).shot()
}

const FRAGILE: &str = "Rect().fill(\"#ff0000\").frame(width: 32, height: 32).offset(x: 40, y: 20).body(.breakable, breakImpulse: 0.005)";

#[test]
fn a_broken_body_covers_no_glass() {
    let pane = "ZStack { Rect().frame(width: 8, height: 8) }.frame(width: 60, height: 40).glass(radius: 10)";
    let [first, second] = [".offset(x: 200, y: 200)", ".offset(x: 40, y: 20)"].map(|place| format!("{pane}{place}"));
    let group = ".glassGroup(spacing: 0)";
    let alone = shattered(&format!("{first}\n{second}"), group);
    assert_ne!(alone, shattered("", group));
    assert_eq!(shattered(&format!("{first}\n{FRAGILE}\n{second}"), group), alone);
}

#[test]
fn a_burst_is_drawn_and_gone_when_it_ends() {
    let mut shown = open(&format!("import p2d\non fire() {{ p2d.burst(160, 120, 40, 700) }}\nPhysics(gravity: [0, 1200]) {{ Rect().frame(width: 40, height: 40).offset(x: 10, y: 10).opacity(0) }}{FILL}"));
    let empty = shown.shot();
    assert_ne!(shown.does("fire").shot(), empty);
    assert_eq!(shown.play(300).shot(), empty);
}

#[test]
fn pieces_stay_inside_their_container() {
    for covered in [false, true] {
        let cover = if covered { "Rect().fill(\"#000000\").frame(width: 100, height: 60).offset(x: 20, y: -30)" } else { "" };
        let mut shown = open(&format!(r##"
            import p2d
            on fire() {{ p2d.burst(50, 30, 200, 500) }}
            ZStack {{
                Rect().fill("#ffffff").frame(width: 320, height: 240)
                Physics(gravity: [0, 1200], bounds: false) {{
                    Rect().frame(width: 20, height: 20).opacity(0)
                }}.frame(width: 100, height: 60).offset(x: 20, y: -30)
                {cover}
            }}.frame(width: 320, height: 240)"##));
        let empty = shown.shot();
        assert_eq!(shown.does("fire").play(24).shot() == empty, covered);
    }
}

#[test]
fn a_limit_of_pieces_follows_the_trust() {
    for (trust, count) in [(Trust::Untrusted, 300), (Trust::App, 1000)] {
        let source = format!("import p2d\non fire() {{ p2d.burst(100, 100, 1000, 500) }}\nPhysics(gravity: [0, 1200]) {{ Rect().frame(width: 20, height: 20).opacity(0) }}{FILL}.id(\"world\")");
        let mut shown = Shown::trusted(&source, [320., 480.], 1., 0., trust);
        shown.does("fire");
        let instance = shown.page.named_instance("world").unwrap() as usize;
        let page = shown.page.snapshot().unwrap();
        let identity = page.session.instances()[instance].identity;
        assert_eq!(page.display.drawing().unwrap().confetti(identity).unwrap().0, count, "{trust:?}");
    }
}

#[test]
fn letters_keep_the_lines_the_direction_and_the_spans_of_their_text() {
    let frames = |text: &str| open(&format!("Physics(gravity: [0, 1500]) {{ {text}.letters().id(\"msg\") }}.frame(width: 320, height: 240)")).letter_frames("msg");
    let wrapped = frames("Text(\"one two three four\").font(20).frame(width: 90).lineLimit(0)");
    let lines: std::collections::HashSet<_> = wrapped.iter().map(|frame| (frame.y + frame.height / 2.).round() as i64).collect();
    assert!(lines.len() > 1);
    let centers: Vec<_> = frames("Text(\"مرحبا\").font(22)").iter().map(|frame| frame.x + frame.width / 2.).collect();
    assert_eq!(centers.len(), 5);
    assert!(centers.windows(2).all(|pair| pair[0] >= pair[1]), "{centers:?}");
    assert_eq!(frames("Text { Span(\"Hi\").background(.red) }.font(20)").len(), 2);
}

#[test]
fn a_new_text_ends_its_jumping_letters() {
    let mut shown = open("import p2d\nstate label = \"Hello\"\non jump() { p2d.jump(\"msg\") }\non rename() { label = \"World!\" }\nPhysics(gravity: [0, 1500]) { Text(label).font(20).letters().id(\"msg\") }.frame(width: 320, height: 240)");
    assert_eq!(shown.does("jump").letters(), (1, 5));
    shown.send("rename", &[]).play(1);
    assert_eq!(shown.letters(), (0, 0));
}

fn ink(shot: &Shot, [top, bottom]: [u32; 2]) -> f64 {
    let rows = image::imageops::crop_imm(&shot.picture, 0, top, shot.picture.width(), bottom - top).to_image();
    rows.pixels().map(|pixel| f64::from(255 - pixel.0[1])).sum()
}

fn same_below(first: &Shot, second: &Shot, top: u32) -> bool {
    let row = (top * first.picture.width() * 4) as usize;
    first.picture.as_raw()[row..] == second.picture.as_raw()[row..]
}

#[test]
fn a_page_stays_while_the_letters_of_a_bubble_jump() {
    let mut shown = Shown::open(include_str!("../../../Tests/Fixtures/bubble-letters.loom"), 380., 420., 1.);
    let rest = shown.shot();
    let bubble = rest.rgb(200., 60.);
    assert_eq!(shown.hover(60., 40.).letters(), (1, 31));
    for _ in 0..40 {
        let shot = shown.play(1).shot();
        assert!(same_below(&shot, &rest, 140));
        assert_eq!(shot.rgb(200., 60.), bubble);
        assert_ne!(shot, rest);
    }
}

#[test]
fn every_letter_of_equal_texts_is_drawn_until_it_is_back() {
    let text = "Text(\"HH HH\").font(20).color(\"#000000\").frame(width: 40)";
    let mut shown = open(&format!("import p2d\non jump() {{ p2d.jump(\"one\") p2d.jump(\"two\") }}\nPhysics(gravity: [0, 1500], bounds: false) {{ VStack(spacing: 60) {{ {text}.letters().id(\"one\")\n{text}.letters().id(\"two\")\n{text} }}.padding(top: 150, leading: 140) }}{FILL}.background(\"#ffffff\")"));
    let rest = shown.shot();
    let all = ink(&rest, [0, 480]);
    assert_eq!(shown.does("jump").letters(), (2, 8));
    let mut frames = 0;
    while shown.letters().0 > 0 && frames < 300 {
        let shot = shown.play(1).shot();
        assert!((0.94..1.01).contains(&(ink(&shot, [0, 480]) / all)), "frame {frames}");
        assert!(same_below(&shot, &rest, 340), "frame {frames}");
        frames += 1;
    }
    assert_eq!(shown.shot(), rest);
}

fn jumping(text: &str) -> Shown {
    let mut shown = Shown::open(&format!("import p2d\non jump() {{ p2d.jump(\"msg\") }}\nPhysics(gravity: [0, 1500]) {{ Text(\"{text}\").font(size: 15).padding(12).letters().id(\"msg\") }}.frame(width: 360, height: 300).background(\"#ffffff\")"), 360., 300., 2.);
    shown.lit();
    shown
}

#[test]
fn letters_at_rest_have_the_pixels_of_their_text() {
    let apart = |a: &Shot, b: &Shot| a.picture.pixels().zip(b.picture.pixels()).filter(|(a, b)| a.0.iter().zip(b.0).any(|(a, b)| a.abs_diff(b) > 2)).count();
    let mut shown = jumping("Kerning AV To fi, café שלום");
    let before = shown.shot();
    assert_eq!(shown.does("jump").letters().0, 1);
    let overlaps = apart(&shown.shot(), &before);
    assert!(overlaps <= 16, "{overlaps}");
    let moved = apart(&shown.play(6).shot(), &before);
    assert!(moved > 1000, "{moved}");
    for _ in 0..600 {
        if shown.letters() != (0, 0) {
            shown.play(1);
        }
    }
    assert_eq!(shown.letters(), (0, 0));
    assert_eq!(shown.shot(), before);
}

#[test]
fn a_cluster_is_one_letter_and_a_space_is_none() {
    for text in ["e\u{301}👍🏽👨\u{200d}👩\u{200d}👧", "a b  c"] {
        assert_eq!(jumping(text).does("jump").letters(), (1, 3), "{text}");
    }
}

#[test]
fn a_ligature_jumps_as_one_letter() {
    let joins = cfg!(target_os = "linux");
    for (text, count) in [("fi", 1), ("afib", 3), ("e\u{301}fi👍🏽", 3), ("👨\u{200d}👩\u{200d}👧fi", 2)] {
        let mut shown = jumping(text);
        let frames = shown.letter_frames("msg");
        assert!(frames.windows(2).all(|pair| pair[0].x + pair[0].width <= pair[1].x + 0.01), "{text} {frames:?}");
        assert_eq!(frames.len(), if joins { count } else { count + 1 }, "{text}");
        assert_eq!(shown.does("jump").letters(), (1, frames.len()), "{text}");
    }
}
