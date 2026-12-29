#![forbid(unsafe_code)]
use loom_runtime::binary::DecodeProfile;
use loom_runtime::display::{Display, Effect, Grid, Scene, Stage, Step};
use loom_runtime::document::decode;
use loom_runtime::layout::box_model::Size;
use loom_runtime::layout::engine::TextAnswer;
use loom_runtime::layout::page::{PageLayout, TextHost, TextItem};
use loom_runtime::layout::tree::{Kind, NIL};
use loom_runtime::model::{Frame, SlotId, Trust};
use loom_runtime::page::{Page, Scroll, Surface};
use loom_runtime::session::{Event, Input, Session};

struct Cells;

impl TextHost for Cells {
    fn text(&mut self, item: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer {
            size: Size {
                width: item.text.encode_utf16().count() as f64 * 8.0,
                height: 16.0,
            },
            reusable: true,
        }
    }

    fn image(&mut self, _: &str) -> Size {
        Size {
            width: 16.0,
            height: 16.0,
        }
    }
}

fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn find(page: &PageLayout, session: &Session<'_>, e: u32, id: &str) -> Option<u32> {
    if e == NIL {
        return None;
    }
    if page.id(session, e) == id {
        return Some(e);
    }
    page.layout
        .tree
        .children(e)
        .iter()
        .find_map(|&child| find(page, session, child, id))
}

/// Where the painter puts the left edge of the element: a matched flight turns the layout frame into its
/// shown place, then the painter moves everything in a scrolling view to whole pixels of the scale.
fn painted_left(page: &PageLayout, list: &Display, e: u32, grid: Grid) -> f64 {
    let at = list
        .layers
        .iter()
        .position(|layer| layer.element == e)
        .unwrap();
    let frame = list.layers[at].frame;
    let flight = list
        .flight_groups()
        .iter()
        .find(|group| (group.start as usize..(group.start + group.count) as usize).contains(&at));
    let x = flight
        .map_or(frame, |group| group.transform.bounds(frame))
        .x;
    let (mut parent, mut slack) = (page.layout.tree.n(e).parent, 0.0);
    while parent != NIL {
        if matches!(
            page.layout.tree.n(parent).kind,
            Kind::Scroll | Kind::HScroll
        ) {
            let offset = page.layout.tree.offset(parent).x;
            let pixels = grid.density();
            slack += offset - (offset * pixels).round() / pixels;
        }
        parent = page.layout.tree.n(parent).parent;
    }
    x + slack
}

#[test]
fn a_matched_view_in_a_scrolling_view_starts_where_the_painter_put_the_old_one() {
    let data = bytes(include_str!("fixtures/matched-scrolled.txt").trim_end());
    let window = Size {
        width: 300.0,
        height: 40.0,
    };
    for backing in [1.25, 1.5] {
        let grid = Grid {
            backing,
            factor: 1.0,
        };
        let mut session =
            Session::open(decode(&data, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
        let (mut page, mut scene, mut list) =
            (PageLayout::default(), Scene::default(), Display::default());
        page.show(&mut session, &mut Cells, window).unwrap();
        page.display_at(Stage::at(1.0), window, grid, &mut list);
        page.scene_at(Stage::at(1.0), window, grid, &mut scene);
        let mut moved = 0;
        for (round, tab) in [3, 6, 2, 8, 1, 5].into_iter().enumerate() {
            // the flight of the last choice is over, the new one starts at the moment of the choice
            let now = 1.0 + 10.0 * (round + 1) as f64;
            page.display_at(Stage::at(now - 5.0), window, grid, &mut list);
            page.scene_at(Stage::at(now - 5.0), window, grid, &mut scene);
            let line = find(&page, &session, page.root(), "line").unwrap();
            let old = painted_left(&page, &list, line, grid);
            session
                .step(&[Event::Handler("choose", &[Input::Int(tab)])])
                .unwrap();
            page.show(&mut session, &mut Cells, window).unwrap();
            page.display_at(Stage::at(now), window, grid, &mut list);
            page.scene_at(Stage::at(now), window, grid, &mut scene);
            let line = find(&page, &session, page.root(), "line").unwrap();
            let now_left = painted_left(&page, &list, line, grid);
            assert!(
                (now_left - old).abs() < 1e-9,
                "{backing}x, tab {tab}: starts at {now_left}, the old one stood at {old}"
            );
            moved += 1;
        }
        assert_eq!(moved, 6);
    }
}

const SIZE: Size = Size {
    width: 200.0,
    height: 160.0,
};

struct MatchedPage<'a> {
    session: Session<'a>,
    layout: PageLayout,
    list: Display,
    scene: Scene,
    reduced: bool,
}

impl<'a> MatchedPage<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            session: Session::open(decode(data, DecodeProfile::Bundled).unwrap(), Trust::App)
                .unwrap(),
            layout: PageLayout::default(),
            list: Display::default(),
            scene: Scene::default(),
            reduced: false,
        }
    }

    fn set(&mut self, slot: u32, input: Input<'_>) {
        self.session
            .step(&[Event::Set(SlotId(slot), input)])
            .unwrap();
    }

    fn show(&mut self, time: f64) -> bool {
        self.layout
            .show(&mut self.session, &mut Cells, SIZE)
            .unwrap();
        let stage = Stage {
            reduces_motion: self.reduced,
            ..Stage::at(time)
        };
        let grid = Grid::default();
        self.layout.display_at(stage, SIZE, grid, &mut self.list);
        self.layout.scene_at(stage, SIZE, grid, &mut self.scene);
        self.layout.has_entrances()
            || self.scene.wake.is_some()
            || self.list.drawing().is_some_and(|s| s.wake.is_some())
    }

    fn change(&mut self, on: bool, time: f64) -> bool {
        self.set(0, Input::Bool(on));
        self.show(time)
    }

    fn element(&self, id: &str) -> u32 {
        find(&self.layout, &self.session, self.layout.root(), id)
            .unwrap_or_else(|| panic!("no element {id}"))
    }

    fn layer(&self, id: &str) -> usize {
        let e = self.element(id);
        self.list
            .layers
            .iter()
            .position(|layer| layer.element == e)
            .unwrap_or_else(|| panic!("{id} has no display layer"))
    }

    fn bounds(&self, id: &str) -> Frame {
        let at = self.layer(id);
        self.list
            .flight_groups()
            .iter()
            .rev()
            .filter(|group| {
                (group.start as usize..(group.start + group.count) as usize).contains(&at)
            })
            .fold(self.list.layers[at].frame, |frame, group| {
                group.transform.bounds(frame)
            })
    }

    fn local(&self, id: &str, origin: [f64; 2]) -> Frame {
        let rest = self.list.layers[self.layer(id)].frame;
        assert_eq!([rest.x, rest.y], origin);
        let frame = self.bounds(id);
        Frame {
            x: frame.x - rest.x,
            y: frame.y - rest.y,
            ..frame
        }
    }

    fn fills(&self, rgb: [f64; 3]) -> Vec<(Frame, f64, f64)> {
        let mut fills = Vec::new();
        let mut effects = Vec::new();
        let scene = self.list.drawing().unwrap_or(&self.scene);
        for (index, command) in scene.commands.iter().enumerate() {
            effects.retain(|(end, _)| index < *end);
            match command.step {
                Step::Group { effect, end } => effects.push((end as usize, effect)),
                Step::Fill { shell, color } if color[..3] == rgb => {
                    let mut frame = shell.frame;
                    let mut alpha = color[3];
                    for &(_, effect) in effects.iter().rev() {
                        match effect {
                            Effect::Transform(transform) => frame = transform.bounds(frame),
                            Effect::Opacity(value) => alpha *= value,
                            _ => {}
                        }
                    }
                    if alpha > 0.0 {
                        fills.push((frame, shell.radii[0], alpha));
                    }
                }
                _ => {}
            }
        }
        fills
    }
}

fn check_frame(frame: Frame, want: [f64; 4]) {
    let values = [frame.x, frame.y, frame.width, frame.height];
    assert!(
        values
            .into_iter()
            .zip(want)
            .all(|(a, b)| (a - b).abs() <= 0.01),
        "{values:?} != {want:?}"
    );
}

#[test]
fn swap_geometry() {
    let data = bytes(SWAP);
    let mut page = MatchedPage::new(&data);
    assert!(!page.show(0.0));
    page.set(0, Input::Bool(true));
    for (time, frame, radius, wakes) in [
        (1.0, [-90.0, -20.0, 40.0, 20.0], 4.0, true),
        (1.5, [-45.0, -10.0, 60.0, 40.0], 12.0, true),
        (2.0, [0.0, 0.0, 80.0, 60.0], 20.0, false),
    ] {
        assert_eq!(page.show(time), wakes, "at {time}");
        check_frame(page.local("new", [100.0, 40.0]), frame);
        let [(drawn, actual_radius, _)] = page.fills([0.0, 0.0, 1.0])[..] else {
            panic!("one blue rectangle at {time}")
        };
        check_frame(
            drawn,
            [frame[0] + 100.0, frame[1] + 40.0, frame[2], frame[3]],
        );
        assert!((actual_radius - radius).abs() <= 0.01);
    }
    assert!(!page.show(3.0));
}

#[test]
fn reverse_swap() {
    let data = bytes(SWAP);
    let mut page = MatchedPage::new(&data);
    page.show(0.0);
    page.change(true, 1.0);
    page.show(1.5);
    assert!(page.change(false, 1.5));
    check_frame(page.bounds("old"), [55.0, 30.0, 60.0, 40.0]);
    let [(frame, radius, _)] = page.fills([0.0, 0.0, 1.0])[..] else {
        panic!("one blue rectangle")
    };
    check_frame(frame, [55.0, 30.0, 60.0, 40.0]);
    assert!((radius - 12.0).abs() <= 0.01);
    page.show(2.5);
    check_frame(page.bounds("old"), [10.0, 20.0, 40.0, 20.0]);
}

#[test]
fn update_animation() {
    let data = bytes(PLAIN);
    let mut page = MatchedPage::new(&data);
    page.show(0.0);
    page.session.step(&[Event::Handler("turn", &[])]).unwrap();
    assert!(page.show(1.0));
    check_frame(page.local("new", [100.0, 40.0]), [-90.0, -20.0, 40.0, 20.0]);
    assert!(page.show(1.5));
    assert!((41.0..79.0).contains(&page.bounds("new").width));
    assert!(!page.show(2.0));
    check_frame(page.local("new", [100.0, 40.0]), [0.0, 0.0, 80.0, 60.0]);
    let mut still = MatchedPage::new(&data);
    still.show(0.0);
    assert!(!still.change(true, 1.0));
    check_frame(still.local("new", [100.0, 40.0]), [0.0, 0.0, 80.0, 60.0]);
}

#[test]
fn structural_animation() {
    let data = bytes(STRUCTURAL);
    let mut page = MatchedPage::new(&data);
    page.show(0.0);
    assert!(page.change(true, 1.0));
    check_frame(page.bounds("new"), [0.0, 0.0, 40.0, 20.0]);
    assert!(!page.show(2.0));
    check_frame(page.bounds("new"), [0.0, 0.0, 80.0, 60.0]);
}

#[test]
fn no_source() {
    for source in [NO_SOURCE_0, NO_SOURCE_1, NO_SOURCE_2] {
        let data = bytes(source);
        let mut page = MatchedPage::new(&data);
        page.show(0.0);
        assert!(!page.change(true, 1.0));
        check_frame(page.bounds("new"), [0.0, 0.0, 80.0, 60.0]);
    }
}

#[test]
fn one_destination() {
    let data = bytes(DOUBLE);
    let mut page = MatchedPage::new(&data);
    page.show(0.0);
    page.change(true, 1.0);
    check_frame(page.bounds("new"), [0.0, 0.0, 40.0, 20.0]);
    check_frame(page.bounds("other"), [0.0, 0.0, 90.0, 70.0]);
}

#[test]
fn selected_strip() {
    let data = bytes(STRIP);
    let mut page = MatchedPage::new(&data);
    page.show(0.0);
    let strip = page.element("strip");
    assert!(page.layout.scroll_by(strip, 50.0));
    page.show(1.0);
    page.set(1, Input::Int(3));
    assert!(page.show(2.0));
    check_frame(page.local("sel", [130.0, 0.0]), [-120.0, 0.0, 60.0, 4.0]);
    page.show(2.5);
    check_frame(page.local("sel", [130.0, 0.0]), [-60.0, 0.0, 60.0, 4.0]);
    assert!(!page.show(3.0));
}

#[test]
fn reduced_motion() {
    let data = bytes(SWAP);
    let mut page = MatchedPage::new(&data);
    page.reduced = true;
    page.show(0.0);
    page.change(true, 1.0);
    check_frame(page.local("new", [100.0, 40.0]), [0.0, 0.0, 80.0, 60.0]);
}

#[test]
fn drawn_swap() {
    let data = bytes(SWAP);
    let mut page = MatchedPage::new(&data);
    page.show(0.0);
    let old = page.fills([0.0, 0.0, 1.0]);
    assert_eq!(old.len(), 1);
    page.change(true, 1.0);
    assert_eq!(page.fills([0.0, 0.0, 1.0]), old);
    page.show(1.5);
    let middle = page.fills([0.0, 0.0, 1.0]);
    page.show(2.0);
    let end = page.fills([0.0, 0.0, 1.0]);
    assert_ne!(middle, old);
    assert_ne!(middle, end);
    page.show(3.0);
    assert_eq!(page.fills([0.0, 0.0, 1.0]), end);
}

#[test]
fn entering_parent() {
    let data = bytes(ENTRANCE);
    let mut page = MatchedPage::new(&data);
    page.show(0.0);
    assert!(page.change(true, 1.0));
    check_frame(page.local("new", [100.0, 0.0]), [-100.0, 0.0, 40.0, 40.0]);
    page.show(1.5);
    check_frame(page.local("new", [100.0, 0.0]), [-50.0, 0.0, 40.0, 40.0]);
}

fn check_red(page: &MatchedPage<'_>, frames: &[(f64, f64)]) {
    let mut fills = page.fills([1.0, 0.0, 0.0]);
    fills.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    assert_eq!(
        fills.len(),
        frames.len(),
        "{fills:?} while expecting {frames:?}, commands: {:?}",
        page.list.drawing().unwrap_or(&page.scene).commands
    );
    for ((frame, radius, opacity), &(x, alpha)) in fills.into_iter().zip(frames) {
        check_frame(frame, [x, 0.0, 40.0, 40.0]);
        assert_eq!(radius, 0.0);
        assert!((opacity - alpha).abs() <= 0.01, "{opacity} != {alpha}");
    }
}

#[test]
fn leaving_parent() {
    let data = bytes(EXIT);
    let mut page = MatchedPage::new(&data);
    page.show(0.0);
    page.change(true, 1.0);
    page.show(1.5);
    check_red(&page, &[(50.0, 1.0)]);
}

#[test]
fn repeated_rows() {
    let data = bytes(ROWS);
    let mut page = MatchedPage::new(&data);
    for step in 0..6 {
        page.show(f64::from(step) * 0.1);
    }
    page.change(true, 1.0);
    check_frame(page.local("new", [0.0, 80.0]), [0.0, -80.0, 40.0, 40.0]);
}

#[test]
fn suppressed_transitions() {
    for source in [SUPPRESSED_0, SUPPRESSED_1, SUPPRESSED_2, SUPPRESSED_3] {
        let data = bytes(source);
        let mut page = MatchedPage::new(&data);
        page.show(0.0);
        page.change(true, 1.0);
        page.show(1.5);
        check_red(&page, &[(50.0, 1.0)]);
        page.show(2.0);
        check_red(&page, &[(100.0, 1.0)]);
    }
}

#[test]
fn renamed_source() {
    let data = bytes(RENAMED);
    let mut page = MatchedPage::new(&data);
    page.show(0.0);
    assert!(!page.change(true, 1.0));
    check_frame(page.bounds("new"), [100.0, 0.0, 80.0, 60.0]);
    check_frame(page.bounds("stays"), [0.0, 0.0, 40.0, 20.0]);
}

#[test]
fn rapid_changes() {
    let data = bytes(SWAP);
    let mut page = MatchedPage::new(&data);
    page.show(0.0);
    for step in 1..=400 {
        let on = step % 3 != 0;
        page.change(on, f64::from(step) * 0.037);
        let frame = page.bounds(if on { "new" } else { "old" });
        assert!(
            (0.0..=90.0).contains(&frame.width) && frame.x.is_finite(),
            "step {step}: {frame:?}"
        );
    }
    page.change(true, 100.0);
    page.show(102.0);
    check_frame(page.local("new", [100.0, 40.0]), [0.0, 0.0, 80.0, 60.0]);
}

#[test]
fn singular_ancestors() {
    for source in [SINGULAR_0, SINGULAR_1, SINGULAR_2, SINGULAR_3, SINGULAR_4] {
        let data = bytes(source);
        let mut page = MatchedPage::new(&data);
        page.show(0.0);
        page.change(true, 1.0);
        for time in [1.0, 1.3, 1.7, 2.0, 2.5] {
            page.show(time);
            let frame = page.bounds("new");
            assert!(
                [frame.x, frame.y, frame.width, frame.height]
                    .into_iter()
                    .all(f64::is_finite)
            );
        }
        check_frame(page.local("new", [100.0, 40.0]), [0.0, 0.0, 60.0, 60.0]);
        page.show(3.0);
    }
}

impl loom_runtime::access::AccessHost for Cells {}

#[test]
fn matched_pages_request_frames_until_the_move_ends() {
    let mut surface = Surface {
        viewport: SIZE,
        ..Surface::default()
    };
    let on = Event::Set(SlotId(0), Input::Bool(true));
    for (source, event, moving) in [
        (SWAP, on.clone(), true),
        (PLAIN, Event::Handler("turn", &[]), true),
        (PLAIN, on.clone(), false),
        (STRUCTURAL, on.clone(), true),
        (ENTRANCE, on.clone(), true),
        (NO_SOURCE_0, on.clone(), false),
        (NO_SOURCE_1, on.clone(), false),
        (NO_SOURCE_2, on.clone(), false),
        (RENAMED, on, false),
    ] {
        surface.now = 0.0;
        let data = bytes(source);
        let mut page = Page::open_bytes(&data, Trust::App, &[], &[], surface, &mut Cells).unwrap();
        assert!(!page.snapshot().unwrap().moves_on);
        surface.now = 1.0;
        assert_eq!(
            page.step(&[event], &[], surface, &mut Cells)
                .unwrap()
                .moves_on,
            moving
        );
        if moving {
            for time in [1.5, 2.0, 3.0] {
                surface.now = time;
                assert_eq!(
                    page.step(&[], &[], surface, &mut Cells).unwrap().moves_on,
                    time < 2.0
                );
            }
        }
    }
}

#[test]
fn reversing_a_match_requests_another_frame_at_the_same_time() {
    let data = bytes(SWAP);
    let mut surface = Surface {
        viewport: SIZE,
        ..Surface::default()
    };
    let mut page = Page::open_bytes(&data, Trust::App, &[], &[], surface, &mut Cells).unwrap();
    let turn = |on| Event::Set(SlotId(0), Input::Bool(on));
    surface.now = 1.0;
    page.step(&[turn(true)], &[], surface, &mut Cells).unwrap();
    surface.now = 1.5;
    page.step(&[], &[], surface, &mut Cells).unwrap();
    assert!(page.step(&[turn(false)], &[], surface, &mut Cells).unwrap().moves_on);
    surface.now = 2.5;
    assert!(!page.step(&[], &[], surface, &mut Cells).unwrap().moves_on);
}

#[test]
fn a_scrolled_selection_requests_frames_during_its_move() {
    let data = bytes(STRIP);
    let mut surface = Surface {
        viewport: SIZE,
        ..Surface::default()
    };
    let mut page = Page::open_bytes(&data, Trust::App, &[], &[], surface, &mut Cells).unwrap();
    let snapshot = page.snapshot().unwrap();
    let layout = snapshot.layout;
    let strip = find(layout, snapshot.session, layout.root(), "strip").unwrap();
    let scroll = Scroll {
        instance: layout.instance(strip).unwrap(),
        distance: 50.0,
    };
    surface.now = 1.0;
    let scrolled = page.step(&[], &[scroll], surface, &mut Cells).unwrap();
    assert_eq!(scrolled.layout.layout.tree.offset(strip).x, 50.0);
    surface.now = 2.0;
    let pick = Event::Set(SlotId(1), Input::Int(3));
    assert!(
        page.step(&[pick], &[], surface, &mut Cells)
            .unwrap()
            .moves_on
    );
    for time in [2.5, 3.0] {
        surface.now = time;
        assert_eq!(
            page.step(&[], &[], surface, &mut Cells).unwrap().moves_on,
            time < 3.0
        );
    }
}

#[test]
fn clicks_and_access_find_the_destination_during_a_match() {
    use loom_runtime::controls::{
        Point,
        actions::Tap,
        batch::{Input as Pointer, TimedInput},
    };
    use loom_runtime::model::Value;

    let data = bytes(CLICK_ACCESS);
    let mut surface = Surface {
        viewport: SIZE,
        accessibility: true,
        ..Surface::default()
    };
    let mut page = Page::open_bytes(&data, Trust::App, &[], &[], surface, &mut Cells).unwrap();
    surface.now = 1.0;
    page.step(
        &[Event::Set(SlotId(0), Input::Bool(true))],
        &[],
        surface,
        &mut Cells,
    )
    .unwrap();
    surface.now = 1.1;
    page.step(&[], &[], surface, &mut Cells).unwrap();
    for (point, count) in [
        (Point { x: 20.0, y: 20.0 }, 0),
        (Point { x: 170.0, y: 120.0 }, 1),
    ] {
        let events = [
            Pointer::ClickPress { point, clicks: 1 },
            Pointer::Release {
                point,
                window_local: None,
                cancelled: false,
            },
        ]
        .map(|event| TimedInput {
            time: surface.now,
            event,
        });
        surface.now = 1.2;
        let (snapshot, _) = page
            .step_inputs(&[], &events, surface, &mut Cells, |_, _, _| Tap::default())
            .unwrap();
        assert_eq!(snapshot.session.state()[1], Value::Int(count));
    }
    let area = Frame {
        x: 0.0,
        y: 0.0,
        width: SIZE.width,
        height: SIZE.height,
    };
    let told = page.told(&Cells, area, &mut Cells).unwrap().unwrap();
    let frames: Vec<_> = told
        .iter()
        .filter(|node| node.label == "Box")
        .map(|node| node.frame)
        .collect();
    assert_eq!(
        frames,
        [Frame {
            x: 150.0,
            y: 100.0,
            width: 40.0,
            height: 40.0
        }]
    );
}

const SWAP: &str = concat!(
    "4c4f4f4d06000c00026f6e0723303030306666016d086475726174696f6e0576616c7565066c696e656172036e6577",
    "0a746f704c656164696e67036f6c6408696e66696e697479047475726e010204050001010100020101000201000500",
    "010106e8070100000107110007110005020a0003a0010b00037813000328490005032b000800030205063000050700",
    "02000302000508690003c8016700035001001300000101110009110005020a0003500b000328130003086900031467",
    "000328490005032b00080003020506300005090013000001030f0001260100020204020003020005080d00050a0f00",
    "050a010506010b000000070000",
);

const PLAIN: &str = concat!(
    "4c4f4f4d04000900026f6e0723303030306666016d036e65770a746f704c656164696e67036f6c6408696e66696e69",
    "7479047475726e0001010100020101000201000500010106e8070100000107110006110005020a0003a0010b000378",
    "1300032849000503300005040002000302000505690003c8016700035001001300000101110008110005020a000350",
    "0b00032813000308690003146700032849000503300005060013000001030f0001260100020204020003020005050d",
    "0005070f00050701050601080000000700",
);

const STRUCTURAL: &str = concat!(
    "4c4f4f4d06000800026f6e016d036e65770a746f704c656164696e6708696e66696e697479047475726e1373747275",
    "63747572616c416e696d6174696f6e0101070001010100020101000201000500010106e80701000001061100040a00",
    "03a0010b00037849000502300005030013000001001100030a0003500b000328490005020013000001020f00012601",
    "00020103020003020005040d0005050f00050501040501060000000800030200",
);

const NO_SOURCE_0: &str = concat!(
    "4c4f4f4d06000a00026f6e016d086475726174696f6e0576616c7565066c696e656172036e65770a746f704c656164",
    "696e6708696e66696e697479047475726e010203040001010100020101000201000500010106e80701000001051100",
    "030a0003500b00032849000502001100050a0003a0010b000378490005022b00080003020505300005060013000001",
    "010f00012601000102020003020005070d0005080f000508020003040109000000070000",
);

const NO_SOURCE_1: &str = concat!(
    "4c4f4f4d06000b00026f6e016d016e086475726174696f6e0576616c7565066c696e656172036e65770a746f704c65",
    "6164696e6708696e66696e697479047475726e010204050001010100020201000500010100010106e8070100000007",
    "1100030a0003500b000328490005020013000001000f000126010001011100050a0003a0010b000378490005032b00",
    "080003020506300005070013000001030f00012601010104020003020005080d0005090f00050902020506010a0000",
    "00070000",
);

const NO_SOURCE_2: &str = concat!(
    "4c4f4f4d06000900026f6e086475726174696f6e0576616c7565066c696e656172036e65770a746f704c656164696e",
    "6708696e66696e697479047475726e010202030001010100020201000500010100010106e80701000000071100030a",
    "0003500b000328490005000013000001000f000126010001011100050a0003a0010b000378490005002b0008000302",
    "0504300005050013000001030f00012601010104020003020005060d0005070f000507020205060108000000070000",
);

const DOUBLE: &str = concat!(
    "4c4f4f4d06000b00026f6e016d086475726174696f6e0576616c7565066c696e656172036e6577056f746865720a74",
    "6f704c656164696e6708696e66696e697479047475726e010203040001010100020101000201000500010106e80701",
    "000001071100050a0003a0010b000378490005022b0008000302050530000506001100050a0003b4010b00038c0149",
    "0005022b0008000302050530000507001300000200011100030a0003500b000328490005020013000001030f000126",
    "0100020204020003020005080d0005090f000509010506010a000000070000",
);

const STRIP: &str = concat!(
    "4c4f4f4d06000d00026f6e067069636b65640374616207236666303030300373656c086475726174696f6e0576616c",
    "7565066c696e6561720a746f704c656164696e6708696e66696e697479057374726970047475726e01020607000201",
    "0102030200040102000300050302000a02030200010106050201000500010106e80701000003091100030a0003780b",
    "00033c30010100110006110005040a0003780b000308490005052b00080003020508300005050013000001010f0001",
    "2601020102020001020005090200031000022700060803000302030403060308030a030c030e280100010401000101",
    "00030001051e00030d00050a0b00033c3000050b0106020003020005090d00050a0f00050a010708010c0000000700",
    "00",
);

const ENTRANCE: &str = concat!(
    "4c4f4f4d06000c00026f6e0723666630303030016d086475726174696f6e0576616c7565066c696e656172036e6577",
    "0a746f704c656164696e670d666164652f312f6c696e65617208696e66696e697479047475726e0102040500010101",
    "00020101000201000500010106e8070100000107110006110005020a0003500b000350490005032b00080003020506",
    "300005070002000302000508690003c8013300050901001300000101110004110005020a0003500b00035049000503",
    "0013000001030f0001260100020204020003020005080d00050a0f00050a010506010b000000070000",
);

const EXIT: &str = concat!(
    "4c4f4f4d06000b00026f6e0723666630303030016d086475726174696f6e0576616c7565066c696e6561720a746f70",
    "4c656164696e670e7c666164652f312f6c696e65617208696e66696e697479047475726e0102040500010101000201",
    "01000201000500010106e8070100000107110006110005020a0003500b000350690003c801490005032b0008000302",
    "0506001300000100110004110005020a0003500b0003504900050300020004020005070a0003780b00037833000508",
    "010213000001030f0001260100020104020003020005070d0005090f000509010506010a000000070000",
);

const ROWS: &str = concat!(
    "4c4f4f4d06000c00026f6e07233030666630300723666630303030016d086475726174696f6e0576616c7565066c69",
    "6e656172036e65770a746f704c656164696e6708696e66696e697479047475726e0102050600010101000301020009",
    "01000806020000030406050709020000030006050201000500010106e8070100000208110003110005020a0003c801",
    "0b00035000110006110005030a0003500b000350490005042b00080003020507300005080013000001010f00012601",
    "010102020001020005090200031000022700060303000302030428010001040d0002010003000d00050a0105020003",
    "020005090d00050a0f00050a010607010b000000070000",
);

const SUPPRESSED_0: &str = concat!(
    "4c4f4f4d06000b00026f6e0723666630303030016d086475726174696f6e0576616c7565066c696e6561721b666164",
    "652f312f6c696e6561727c666164652f312f6c696e6561720a746f704c656164696e6708696e66696e697479047475",
    "726e010204050001010100020101000201000500010106e8070100000106110007110005020a0003500b0003506900",
    "03c801490005032b0008000302050633000507001300000100110005110005020a0003500b00035049000503330005",
    "070013000001020f0001260100020103020003020005080d0005090f000509010405010a000000070000",
);

const SUPPRESSED_1: &str = concat!(
    "4c4f4f4d06000b00026f6e0723666630303030016d086475726174696f6e0576616c7565066c696e65617225736c69",
    "64654c6566742f312f6c696e6561727c736c6964654c6566742f312f6c696e6561720a746f704c656164696e670869",
    "6e66696e697479047475726e010204050001010100020101000201000500010106e807010000010611000711000502",
    "0a0003500b000350690003c801490005032b0008000302050633000507001300000100110005110005020a0003500b",
    "00035049000503330005070013000001020f0001260100020103020003020005080d0005090f000509010405010a00",
    "0000070000",
);

const SUPPRESSED_2: &str = concat!(
    "4c4f4f4d06000b00026f6e0723666630303030016d086475726174696f6e0576616c7565066c696e65617239736c69",
    "6465426f74746f6d46616465403130302f312f737072696e677c736c696465426f74746f6d46616465403130302f31",
    "2f737072696e670a746f704c656164696e6708696e66696e697479047475726e010204050001010100020101000201",
    "000500010106e8070100000106110007110005020a0003500b000350690003c801490005032b000800030205063300",
    "0507001300000100110005110005020a0003500b00035049000503330005070013000001020f000126010002010302",
    "0003020005080d0005090f000509010405010a000000070000",
);

const SUPPRESSED_3: &str = concat!(
    "4c4f4f4d06000b00026f6e0723666630303030016d086475726174696f6e0576616c7565066c696e656172236e6f6e",
    "652f312f6c696e6561722b7831307c6e6f6e652f312f6c696e6561722b7831300a746f704c656164696e6708696e66",
    "696e697479047475726e010204050001010100020101000201000500010106e8070100000106110007110005020a00",
    "03500b000350690003c801490005032b0008000302050633000507001300000100110005110005020a0003500b0003",
    "5049000503330005070013000001020f0001260100020103020003020005080d0005090f000509010405010a000000",
    "070000",
);

const RENAMED: &str = concat!(
    "4c4f4f4d06000c00026f6e01620161086475726174696f6e0576616c7565066c696e656172057374617973036e6577",
    "0a746f704c656164696e6708696e66696e697479047475726e01020405000101010003050100080400050207050005",
    "030101000201000500010106e80701000002051100050a0003500b0003284901002b00080003020506300005070011",
    "00060a0003a0010b000378690003c801490005032b00080003020506300005080013000001010f0001260101010202",
    "0003020005090d00050a0f00050a02000304010b000000070000",
);

const SINGULAR_0: &str = concat!(
    "4c4f4f4d06000b00026f6e0723303030306666016d086475726174696f6e0576616c7565066c696e656172036e6577",
    "0a746f704c656164696e6708696e66696e697479047475726e010204050001010100020101000201000500010106e8",
    "070100000108110006110005020a0003780b000378490005032b000800030205063000050700020005020005080a00",
    "03780b000378690003c80167000350010013000001011100030a0003500b0003284900050300020004020005080a00",
    "03780b0003782e000300010313000001040f0001260100020205020003020005080d0005090f000509010607010a00",
    "0000070000",
);

const SINGULAR_1: &str = concat!(
    "4c4f4f4d06000b00026f6e0723303030306666016d086475726174696f6e0576616c7565066c696e656172036e6577",
    "0a746f704c656164696e6708696e66696e697479047475726e010204050001010100020101000201000500010106e8",
    "070100000108110006110005020a0003780b000378490005032b000800030205063000050700020006020005080a00",
    "03780b0003782e000300690003c80167000350010013000001011100030a0003500b00032849000503000200030200",
    "05080a0003780b000378010313000001040f0001260100020205020003020005080d0005090f000509010607010a00",
    "0000070000",
);

const SINGULAR_2: &str = concat!(
    "4c4f4f4d06000b00026f6e0723303030306666016d086475726174696f6e0576616c7565066c696e656172036e6577",
    "0a746f704c656164696e6708696e66696e697479047475726e010204050001010100020101000201000500010106e8",
    "070100000108110006110005020a0003780b000378490005032b000800030205063000050700020006020005080a00",
    "03780b0003782f00039003690003c80167000350010013000001011100030a0003500b000328490005030002000402",
    "0005080a0003780b0003782f00034a010313000001040f0001260100020205020003020005080d0005090f00050901",
    "0607010a000000070000",
);

const SINGULAR_3: &str = concat!(
    "4c4f4f4d06000b00026f6e0723303030306666016d086475726174696f6e0576616c7565066c696e656172036e6577",
    "0a746f704c656164696e6708696e66696e697479047475726e010204050001010100020101000201000500010106e8",
    "070100000108110006110005020a0003780b000378490005032b000800030205063000050700020006020005080a00",
    "03780b0003782e000300690003c80167000350010013000001011100030a0003500b00032849000503000200040200",
    "05080a0003780b0003782e000300010313000001040f0001260100020205020003020005080d0005090f0005090106",
    "07010a000000070000",
);

const SINGULAR_4: &str = concat!(
    "4c4f4f4d06000b00026f6e0723303030306666016d086475726174696f6e0576616c7565066c696e656172036e6577",
    "0a746f704c656164696e6708696e66696e697479047475726e010204050001010100020101000201000500010106e8",
    "070100000108110006110005020a0003780b000378490005032b000800030205063000050700020006020005080a00",
    "03780b0003782f0003b401690003c80167000350010013000001011100030a0003500b000328490005030002000402",
    "0005080a0003780b00037816000300010313000001040f0001260100020205020003020005080d0005090f00050901",
    "0607010a000000070000",
);

const CLICK_ACCESS: &str = concat!(
    "4c4f4f4d06000c00026f6e06636c69636b730723303030306666016d03426f7806627574746f6e086475726174696f",
    "6e0576616c7565066c696e6561720a746f704c656164696e6708696e66696e69747901020708000201010203000002",
    "030101000302060001010001010001000611000a110005034900050431000505450005060a0003500b000350690003",
    "ac02670003c8012b00080003020509230300001300000100110006110005034900050431000505450005060a000350",
    "0b0003500013000001020f00012601010201030200030200050a0d00050b0f00050b0104050000070000",
);
