#![forbid(unsafe_code)]
use loom_render::scene_pictures::{
    GlyphMask, ModelLibrary, PanelTexture, Pipelines, ScenePictures, Wanted,
    metal::{self, Command, Draw, Resource},
};
use loom_runtime::{
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::{SlotId, Trust},
    page::{Page, Snapshot, Surface},
    session::{Event, Input},
};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

struct Lines;
impl loom_runtime::access::AccessHost for Lines {}
impl TextHost for Lines {
    fn text(&mut self, item: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer {
            size: Size { width: item.text.encode_utf16().count() as f64 * 8., height: 16. },
            reusable: true,
        }
    }
    fn image(&mut self, _: &str) -> Size {
        Size { width: 16., height: 16. }
    }
}

fn compiled(source: &str) -> Vec<u8> {
    use loom_compiler::{Options, libraries::Libraries};
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(source, &options).unwrap().document.encoded().unwrap()
}

fn sized(width: f64, height: f64) -> Surface {
    Surface { viewport: Size { width, height }, ..Surface::default() }
}

fn open(bytes: &[u8], width: f64, height: f64) -> Page<'_> {
    Page::open_bytes(bytes, Trust::App, &[], &[], sized(width, height), &mut Lines).unwrap()
}

fn step(page: &mut Page<'_>, tick: usize, width: f64, height: f64) {
    page.step(&[], &[], Surface { now: tick as f64 / 60., ..sized(width, height) }, &mut Lines).unwrap();
}

fn mask(_: char, [width, height]: [usize; 2], _: bool) -> Option<Vec<u8>> {
    Some(vec![255; width * height])
}

fn ready() -> ScenePictures {
    let mut pictures = ScenePictures::default();
    pictures.pipelines = Some(Arc::new(|_| true));
    pictures.glyph_mask = Some(mask);
    pictures
}

fn waiting(has: u64) -> (Arc<AtomicU64>, Pipelines) {
    let asked = Arc::new(AtomicU64::new(0));
    let seen = asked.clone();
    (asked, Arc::new(move |wanted| {
        let Wanted::Pipelines(wanted) = wanted else { return true };
        seen.fetch_or(wanted, Ordering::Relaxed);
        wanted & !has == 0
    }))
}

fn list(pictures: &ScenePictures) -> &Arc<Draw> {
    assert!(pictures.images().is_empty());
    assert_eq!(pictures.raster_bytes(), 0);
    let [scene] = pictures.lists() else { panic!("{} lists", pictures.lists().len()) };
    &scene.draw
}

fn number(draw: &Draw, offset: usize) -> f32 {
    f32::from_bits(word(draw, offset))
}

fn word(draw: &Draw, offset: usize) -> u32 {
    u32::from_le_bytes(draw.bytes()[offset..offset + 4].try_into().unwrap())
}

fn sides(draw: &Draw) -> [usize; 2] {
    let Command::Surface { size, .. } = draw.commands()[0] else { panic!("{:?}", draw.commands()[0]) };
    size
}

fn buffer(draw: &Draw, wanted: u8, of_vertices: bool) -> [usize; 2] {
    let found = draw.commands().iter().find_map(|command| match command {
        Command::Buffer { stage, index, offset, count, .. }
            if *index == wanted && (*stage as u8 == 0) == of_vertices => Some([*offset, *count]),
        _ => None,
    });
    found.unwrap_or_else(|| panic!("no buffer {wanted}"))
}

fn record(draw: &Draw) -> usize {
    buffer(draw, 1, true)[0]
}

#[test]
fn a_scene_is_a_list_of_commands_and_stays_as_it_is_while_it_rests() {
    let bytes = compiled(
        r##"
Scene3D(camera: .perspective(fov: 45, position: [0, 0, 6], target: [0, 0, 0]), shadows: false) {
    Mesh(.box).material(.unlit("#ff8800"))
}.frame(width: 200, height: 120)"##,
    );
    let page = open(&bytes, 200., 120.);
    let snap = page.snapshot().unwrap();
    let mut pictures = ready();
    assert!(pictures.prepare(&snap, 1.).unwrap());
    let first = list(&pictures).clone();
    assert_eq!(sides(&first), [200, 120]);
    assert_eq!(first.bytes().len(), 1024 + 80);
    assert_eq!(number(&first, 8 * 16 + 8), 6.);
    assert_eq!(word(&first, record(&first) + 64), 0xff0088ff);
    let [Resource::Mesh(_)] = first.resources() else { panic!("{:?}", first.resources()) };
    let mesh = first.resources()[0].upload().unwrap();
    let [kind, stride, vertices, indices, _] = mesh.shape.map(|part| part as usize);
    assert_eq!((kind, stride, mesh.bytes.len()), (0, 20, vertices * 20 + indices * 4));
    assert!(!snap.session.scene_moving());
    assert!(!pictures.prepare(&snap, 1.).unwrap());
    assert!(Arc::ptr_eq(list(&pictures), &first));
    assert!(pictures.prepare(&snap, 2.).unwrap());
    let scaled = list(&pictures);
    assert_eq!(sides(scaled), [400, 240]);
    assert_eq!(scaled.resources()[0].id(), first.resources()[0].id());
    pictures.pipelines = None;
    assert!(pictures.prepare(&snap, 2.).unwrap());
    assert!(pictures.lists().is_empty());
    assert_eq!(pictures.images()[0].pixels.len(), 400 * 240 * 4);
}

#[test]
fn a_scene_is_a_picture_until_its_pipelines_are_ready_and_after_a_refusal() {
    let bytes = compiled("Scene3D(shadows: false) { Mesh(.box) }.frame(width: 100, height: 100)");
    let page = open(&bytes, 100., 100.);
    let snap = page.snapshot().unwrap();
    let (mut pictures, asked) = (ready(), waiting(0));
    pictures.pipelines = Some(asked.1);
    assert!(pictures.prepare(&snap, 1.).unwrap());
    let wanted = asked.0.load(Ordering::Relaxed);
    assert_eq!(wanted.count_ones(), 1);
    assert_eq!((pictures.lists().len(), pictures.images().len()), (0, 1));
    pictures.pipelines = Some(waiting(wanted).1);
    let snap = Snapshot { resources: snap.resources + 1, ..snap };
    assert!(pictures.prepare(&snap, 1.).unwrap());
    let shown = list(&pictures).clone();
    assert_eq!(shown.pipelines(), wanted);
    pictures.refuse(&shown);
    assert!(pictures.prepare(&snap, 1.).unwrap());
    assert!(pictures.lists().is_empty());
    assert_eq!(pictures.images()[0].pixels.len(), 100 * 100 * 4);
}

#[test]
fn the_page_steps_the_world_and_reuses_the_mesh_between_frames() {
    let bytes = compiled(
        r##"
Scene3D(camera: .perspective(fov: 45, position: [0, 0, 6], target: [0, 0, 0]), shadows: false) {
    Mesh(.box).move([1, 0, 0])
}.frame(width: 100, height: 100)"##,
    );
    let mut page = open(&bytes, 100., 100.);
    let mut pictures = ready();
    pictures.prepare(&page.snapshot().unwrap(), 1.).unwrap();
    let first = list(&pictures).clone();
    for tick in 1..=30 {
        step(&mut page, tick, 100., 100.);
        pictures.prepare(&page.snapshot().unwrap(), 1.).unwrap();
    }
    let last = list(&pictures);
    assert_eq!(first.resources()[0].id(), last.resources()[0].id());
    let x = |draw: &Draw| number(draw, record(draw) + 48);
    assert_eq!(x(&first), 0.);
    assert!((x(last) - 0.5).abs() < 0.02, "{}", x(last));
}

#[test]
fn the_page_keeps_physics_when_a_picture_becomes_a_list() {
    let bytes = compiled(
        r##"
Scene3D(camera: .perspective(fov: 45, position: [0, 0, 6], target: [0, 0, 0]), shadows: false) {
    Mesh(.sphere).position([0, 1, 0]).body3d(.dynamic)
}.frame(width: 100, height: 100)"##,
    );
    let mut page = open(&bytes, 100., 100.);
    let mut pictures = ScenePictures::default();
    pictures.draw_seconds = Some(0.);
    pictures.prepare(&page.snapshot().unwrap(), 1.).unwrap();
    assert_eq!(pictures.images().len(), 1);
    let mut height = Vec::new();
    for tick in 1..=30 {
        step(&mut page, tick, 100., 100.);
        if tick == 15 {
            pictures.pipelines = Some(Arc::new(|_| true));
        }
        pictures.prepare(&page.snapshot().unwrap(), 1.).unwrap();
        if tick == 15 || tick == 30 {
            let draw = list(&pictures);
            height.push(number(draw, record(draw) + 52));
        }
    }
    assert!((0.62..0.76).contains(&height[0]), "{height:?}");
    assert!((-0.34..-0.12).contains(&height[1]), "{height:?}");
}

#[test]
fn model_previews_are_rendered_from_the_page_and_reject_incomplete_inputs() {
    use loom_render::scene_pictures::{demo_model, model_pixels};
    let bytes = compiled(
        r##"
Scene3D(camera: .perspective(fov: 35, position: [0, 1, 5], target: [0, 1, 0]), shadows: false) {
    Model("driver-model.glb")
}.frame(width: 120, height: 120)"##,
    );
    let page = open(&bytes, 120., 120.);
    let snapshot = page.snapshot().unwrap();
    let data = demo_model(false);
    let pixels = model_pixels(&snapshot, [120.; 2], [240; 2], &data).unwrap();
    assert_eq!(pixels.len(), 240 * 240 * 4);
    assert!(pixels.chunks_exact(4).any(|p| p != &pixels[..4]));
    assert!(model_pixels(&snapshot, [120.; 2], [0; 2], &data).is_none());
    assert!(model_pixels(&snapshot, [120.; 2], [usize::MAX; 2], &data).is_none());
    for invalid in [&[][..], &[0, 1, 2]] {
        let clear = model_pixels(&snapshot, [120.; 2], [240; 2], invalid).unwrap();
        assert_eq!(clear.len(), 240 * 240 * 4);
        assert!(clear.iter().all(|&pixel| pixel == 0));
    }
    assert!(model_pixels(&snapshot, [f32::NAN; 2], [240; 2], &data).is_none());
}

#[test]
fn lens_passes_follow_scene_size_and_skip_zero_blur() {
    for blur in [0, 6] {
        let bytes = compiled(&format!(
            "Scene3D(tiltShift: [0.55, 0.12, {blur}], vignette: 0.5) {{ Mesh(.box) }}.frame(width: 200, height: 120)"
        ));
        let page = open(&bytes, 200., 120.);
        let mut pictures = ready();
        assert!(pictures.prepare(&page.snapshot().unwrap(), 2.).unwrap());
        let draw = list(&pictures);
        assert_eq!(number(draw, 22 * 16 + 4), 0.5);
        let Command::Surface { size, is_read, .. } = draw.commands()[0] else { panic!() };
        assert_eq!((size, is_read), ([400, 240], blur > 0));
        let halves = draw.commands().iter().filter_map(|command| match command {
            Command::Target { size, samples: 1, is_passing: false, .. } if size[0] < 400 => Some(*size),
            _ => None,
        });
        let sizes: Vec<_> = halves.collect();
        assert_eq!(sizes.first().copied(), (blur > 0).then_some([200, 120]), "{sizes:?}");
    }
}

#[test]
fn linear_material_and_lights_use_the_mounted_scene() {
    let bytes = compiled(
        r##"
        Scene3D(linear: true) {
            Mesh(.box).position([1, 0, 0]).material(.unlit("#ff8000"))
            Light(.point, color: "#ff8000", intensity: 2, range: 7).position([0, 1, 0])
        }.frame(width: 200, height: 120)
    "##,
    );
    let page = open(&bytes, 200., 120.);
    let mut pictures = ready();
    assert!(pictures.prepare(&page.snapshot().unwrap(), 1.).unwrap());
    let draw = list(&pictures);
    assert!(matches!(draw.commands()[0], Command::Surface { linear: true, .. }));
    assert_eq!(number(draw, 7 * 16 + 12), 1.);
    assert_eq!(number(draw, 10 * 16 + 12), 7.);
    assert_eq!(number(draw, 14 * 16), 2.);
    assert!((number(draw, 14 * 16 + 4) - 0.43172).abs() < 1e-5);
    let block = record(draw);
    assert_eq!(buffer(draw, 0, false), [block, 1]);
    assert_eq!(number(draw, block + 48), 1.);
    assert_eq!(number(draw, block + 64), 1.);
    assert!((number(draw, block + 68) - 0.21586).abs() < 1e-5);
    assert_eq!([112, 116, 136, 144].map(|at| number(draw, block + at)), [0., 1., 0., 0.]);
    assert_eq!(draw.resources().len(), 2);
}

#[test]
fn page_model_clips_move_the_joints_and_rest_at_zero_speed() {
    use loom_render::scene_pictures::{ModelLibrary, Trust as SceneTrust, demo_model};
    let data = demo_model(true);
    let model = ModelLibrary::default().asset("hero", None, Some(&data), SceneTrust::App).unwrap();
    let scarf = r#".speed(0).springBones(["scarf_1", "scarf_2", "scarf_3"], wind: [9, 0, 0])"#;
    for (pose, pieces, is_moving) in [
        (".speed(0)", 4, false),
        (".speed(1)", 4, true),
        (scarf, 4, true),
        (r#".part("head").speed(1)"#, 1, true),
    ] {
        let bytes = compiled(&format!(
            r#"
            Scene3D(camera: .perspective(fov: 35, position: [0, 1, 5], target: [0, 1, 0]), shadows: false) {{
                Model("hero").play("walk"){pose}
            }}.frame(width: 120, height: 120)
        "#
        ));
        let mut page = open(&bytes, 120., 120.);
        let mut pictures = ready();
        pictures.models.push(("hero".into(), model.clone()));
        pictures.prepare(&page.snapshot().unwrap(), 1.).unwrap();
        let first = list(&pictures).clone();
        let drawn = first.commands().iter().filter(|command| matches!(command, Command::Indexed { .. }));
        assert_eq!(drawn.count(), pieces, "{pose}");
        let [joints, count] = buffer(&first, 3, true);
        assert_eq!(count, 26);
        for i in 0..pieces {
            assert_eq!([72, 76].map(|at| word(&first, record(&first) + i * 80 + at)), [0, 26]);
        }
        for tick in 1..=12 {
            step(&mut page, tick, 120., 120.);
            pictures.prepare(&page.snapshot().unwrap(), 1.).unwrap();
        }
        let next = list(&pictures);
        assert_eq!(Arc::ptr_eq(&first, next), !is_moving, "{pose}");
        let poses = [&first, next].map(|draw| &draw.bytes()[joints..joints + 26 * 64]);
        assert_eq!(poses[0] != poses[1], is_moving, "{pose}");
    }
}

#[test]
fn a_linear_scene_without_authored_lights_uses_the_linear_default() {
    let bytes = compiled("Scene3D(linear: true) { Mesh(.box) }.frame(width: 120, height: 120)");
    let page = open(&bytes, 120., 120.);
    let mut pictures = ready();
    assert!(pictures.prepare(&page.snapshot().unwrap(), 1.).unwrap());
    let draw = list(&pictures);
    for i in 0..3 {
        assert_eq!(number(draw, 7 * 16 + i * 4), 0.2);
        assert_eq!(number(draw, 9 * 16 + i * 4), 0.8);
    }
}

#[test]
fn a_still_surface_of_letters_has_its_table_and_no_clock() {
    let bytes = compiled(
        r##"
        Scene3D(background: "#000") {
            Mesh(.box).material(.glyphs("#a08060", alphabet: "stone"))
        }.frame(width: 120, height: 120)
    "##,
    );
    let page = open(&bytes, 120., 120.);
    let snap = page.snapshot().unwrap();
    let mut pictures = ready();
    assert!(pictures.prepare(&snap, 1.).unwrap());
    let draw = list(&pictures);
    let [table, count] = buffer(draw, 3, false);
    assert_eq!(count, 1);
    assert_eq!(&draw.bytes()[table + 32..table + 42], b"##ooo+++::");
    assert!(draw.resources().iter().any(|resource| matches!(resource, Resource::Sheet(_))));
    assert!(!pictures.prepare(&snap, 1.).unwrap());
    let id = snap.session.instances()[0].identity.0;
    assert!(!snap.session.mounted_scene(id).unwrap().wants_frame(false, false));
}

#[test]
fn a_scene_shown_with_letters_waits_for_its_pipelines_and_takes_the_grid_of_the_surface() {
    let bytes = compiled(
        r##"Scene3D(shadows: false) { Mesh(.box) }.ascii(true, cell: [8, 12], palette: ["clear", "#12345600", "#ff8800"]).frame(width: 200, height: 120)"##,
    );
    let page = open(&bytes, 200., 120.);
    let snap = page.snapshot().unwrap();
    let (mut pictures, asked) = (ready(), waiting(!metal::ASCII));
    pictures.pipelines = Some(asked.1);
    pictures.prepare(&snap, 1.).unwrap();
    assert_eq!((pictures.lists().len(), pictures.images().len()), (0, 1));
    assert_eq!(asked.0.load(Ordering::Relaxed), metal::ASCII);
    pictures.pipelines = Some(waiting(metal::ASCII).1);
    assert!(pictures.prepare(&snap, 2.).unwrap());
    assert!(pictures.prepare(&snap, 1.).unwrap());
    let draw = list(&pictures);
    let sizes: Vec<_> = draw
        .commands()
        .iter()
        .filter_map(|command| match command {
            Command::Target { slot, size, samples: 1, .. } => Some(format!("{slot:?} {}x{}", size[0], size[1])),
            _ => None,
        })
        .collect();
    let scene = ["Shadow 1x1", "Scene 150x80", "Info 150x80", "SceneDepth 150x80", "Dog 150x80", "Edge 150x80"];
    assert_eq!(sizes, [&scene[..], &["Ink 25x10", "Paper 25x10"]].concat());
    let numbers = draw.commands().iter().rev().find_map(|command| match command {
        Command::Buffer { index: 0, offset, .. } => Some(*offset),
        _ => None,
    });
    let numbers = numbers.unwrap();
    assert_eq!([0, 4, 8, 12].map(|at| number(draw, numbers + at)), [25., 10., 8., 12.]);
    assert_eq!(number(draw, numbers + 4 * 16 + 12), 3.);
    let letters = draw.resources().iter().find(|resource| matches!(resource, Resource::Sheet(_))).unwrap();
    let [format, width, height, layers, levels] = letters.upload().unwrap().shape;
    assert_eq!([format, width, height % 12, layers, levels], [10, 8, 0, 1, 1]);
}

#[test]
fn exposure_of_a_node_and_its_smaller_letters_reach_the_surface() {
    let bytes = compiled(r##"
        Scene3D(camera: .perspective(fov: 45, position: [0,0,6], target: [0,0,0]), shadows: false) {
            Mesh(.box).size(2).ascii(.hero, detail: 3, tint: "#12ccff", tintMix: 0.25, exposure: 1.5)
        }.ascii(true, cell: [8, 12]).frame(width: 200, height: 120)
    "##);
    let page = open(&bytes, 200., 120.);
    let mut pictures = ready();
    pictures.prepare(&page.snapshot().unwrap(), 1.).unwrap();
    let draw = list(&pictures);
    let look = word(draw, record(draw) + 68);
    assert_eq!([look >> 28 & 7, look >> 26 & 3], [6, 1]);
    let fine = draw.commands().iter().find_map(|command| match command {
        Command::Scissor { left, top, width, height } => Some([*left, *top, *width, *height]),
        _ => None,
    });
    let [left, top, width, height] = fine.unwrap();
    assert!(left > 0 && top > 0 && width > 0 && height > 0, "{fine:?}");
    let numbers = draw.commands().iter().rev().find_map(|command| match command {
        Command::Buffer { index: 0, offset, .. } => Some(*offset),
        _ => None,
    });
    let numbers = numbers.unwrap();
    assert_eq!([0, 4].map(|at| number(draw, numbers + 14 * 16 + at)), [3., 1.]);
    assert_eq!([0, 12].map(|at| number(draw, numbers + 24 * 16 + at)), [1.5, 3.]);
    assert_eq!(number(draw, numbers + 32 * 16 + 12), 0.25);
}

#[test]
fn a_scene_below_the_fold_makes_no_list_until_it_is_scrolled_into_view() {
    let bytes = compiled(
        r##"
state shown = false
VStack {
    if !shown { Rect().frame(width: 100, height: 400) }
    Scene3D(shadows: false) { Mesh(.box) }.frame(width: 100, height: 100)
}.frame(width: 100, height: 100, alignment: .top).clip()"##,
    );
    let mut page = open(&bytes, 100., 100.);
    let mut pictures = ready();
    pictures.prepare(&page.snapshot().unwrap(), 1.).unwrap();
    assert!(pictures.lists().is_empty() && pictures.images().is_empty());
    let shown = [Event::Set(SlotId(0), Input::Bool(true))];
    page.step(&shown, &[], sized(100., 100.), &mut Lines).unwrap();
    pictures.prepare(&page.snapshot().unwrap(), 1.).unwrap();
    assert_eq!(sides(list(&pictures)), [100, 100]);
}

const DIAMOND: &str = r##"
shader glow """
LOOM_MATERIAL(glow) { return half4(half3(float3(0, u.args[0].x, 0) * surface.color.rgb * (0.5 + 0.5 * sin(u.time))), 1); }
"""
shader seat """
LOOM_PLACE(seat) { return float4x4(float4(instance.index * 4, 9, 6, 0), float4(1, 0, 0, 1) * u.args[0].x, float4(0), float4(1, 0, 0, 0)); }
"""
shader spark """
LOOM_INSTANCE(spark) { return half4(half4(instance.args) * half(instance.opacity)); }
"""
Scene3D(camera: .perspective(fov: 45, position: [0, 0, 6], target: [0, 0, 0]), shadows: false) {
    Sprites3D("spark", 1, instances: 12, place: "seat", depth: .back)
    Mesh(.box).material(.shader("glow", args: [1]))
}.frame(width: 200, height: 120)"##;

fn programs(draw: &Draw) -> Vec<Arc<metal::Program>> {
    let programs = draw.resources().iter().filter_map(|resource| match resource {
        Resource::Program(program) => Some(program.clone()),
        _ => None,
    });
    programs.collect()
}

#[test]
fn the_shaders_of_a_document_are_in_the_list_and_no_processor_paints_them() {
    let bytes = compiled(DIAMOND);
    let page = open(&bytes, 200., 120.);
    let snap = page.snapshot().unwrap();
    let mut pictures = ready();
    assert!(pictures.prepare(&snap, 2.).unwrap());
    let draw = list(&pictures).clone();
    let own = programs(&draw);
    assert_eq!(own.len(), 2);
    let texts: Vec<_> = own.iter().map(|program| program.text(str::to_owned)).collect();
    let find = |head: &str| texts.iter().find(|text| text.starts_with(head)).unwrap_or_else(|| panic!("{texts:?}"));
    assert!(find("33 loom3dMaterialVertex glow\n").contains("LOOM_MATERIAL(glow)"));
    let sprites = find("34 seat spark\n");
    assert!(sprites.contains("LOOM_PLACE(seat)") && sprites.contains("LOOM_INSTANCE(spark)"));
    let [paint, _] = buffer(&draw, 4, false);
    let numbers = |from: usize, count: usize| (0..count).map(|i| number(&draw, from + i * 4)).collect::<Vec<_>>();
    assert_eq!(numbers(paint, 4), [0., 0., 6., 1.]);
    assert_eq!(numbers(paint + 32, 2), [400., 240.]);
    assert_eq!(numbers(paint + 44, 5), [2., 1., 0., 0., 0.]);
    let [seat, _] = buffer(&draw, 0, true);
    assert_eq!(numbers(seat, 2), [200., 120.]);
    assert_eq!(numbers(seat + 12, 5), [2., 1., 0., 0., 0.]);
    assert_eq!(numbers(seat + 144, 4), [2., 2., 400., 240.]);
    assert!(draw.commands().contains(&Command::Strip { instances: 12 }));
}

#[test]
fn a_document_is_painted_here_until_its_shaders_are_built() {
    let bytes = compiled(DIAMOND);
    let page = open(&bytes, 200., 120.);
    let snap = page.snapshot().unwrap();
    let mut pictures = ready();
    pictures.pipelines = None;
    assert!(pictures.prepare(&snap, 1.).unwrap());
    let painted = pictures.images()[0].pixels.clone();
    let asked = Arc::new(AtomicU64::new(0));
    let seen = asked.clone();
    let mut pictures = ready();
    pictures.pipelines = Some(Arc::new(move |wanted| {
        !matches!(wanted, Wanted::Program(_)) || seen.fetch_add(1, Ordering::Relaxed) == u64::MAX
    }));
    assert!(pictures.prepare(&snap, 1.).unwrap());
    assert_eq!(asked.load(Ordering::Relaxed), 2);
    assert!(pictures.lists().is_empty());
    assert!(pictures.images()[0].pixels == painted);
    let middle = (60 * 200 + 100) * 4;
    assert!(painted[middle + 1] > 90 && painted[middle] < 9, "{:?}", &painted[middle..middle + 4]);
    pictures.pipelines = Some(Arc::new(|_| true));
    assert!(pictures.prepare(&snap, 2.).unwrap());
    assert_eq!(programs(list(&pictures)).len(), 2);
}

#[test]
fn letters_are_blurred_beside_the_sharp_band() {
    for letters in ["", ".ascii(true, cell: [8, 12])"] {
        let bytes = compiled(&format!(
            "Scene3D(tiltShift: [0.55, 0.12, 6]) {{ Mesh(.box) }}{letters}.frame(width: 200, height: 120)"
        ));
        let page = open(&bytes, 200., 120.);
        let mut pictures = ready();
        assert!(pictures.prepare(&page.snapshot().unwrap(), 2.).unwrap());
        let draw = list(&pictures);
        let passes: Vec<_> = draw.commands().iter().filter_map(|command| match command {
            Command::Pipeline(p) => Some(format!("{p:?}")),
            _ => None,
        }).collect();
        let down = passes.iter().position(|p| p == "BlurDown");
        let up = passes.iter().position(|p| p == "BlurUp");
        assert!(down.is_some() && down < up, "{letters} {passes:?}");
        if !letters.is_empty() {
            assert!(passes[..down.unwrap()].iter().any(|p| p.contains("Ascii")), "{passes:?}");
        }
    }
}

fn scene(page: &Page<'_>) -> u64 {
    page.snapshot().unwrap().session.instances().iter().find(|e| e.kind == 24).unwrap().identity.0
}

fn lists_in_a_second(page: &mut Page<'_>, pictures: &mut ScenePictures, began: usize) -> usize {
    let mut shown = pictures.lists().first().map(|list| list.draw.clone());
    let mut count = 0;
    for tick in began * 120 + 1..=(began + 1) * 120 {
        let surface = Surface { now: tick as f64 / 120., ..sized(200., 150.) };
        page.step(&[], &[], surface, &mut Lines).unwrap();
        pictures.prepare(&page.snapshot().unwrap(), 1.).unwrap();
        let next = pictures.lists().first().map(|list| list.draw.clone());
        count += usize::from(!shown.iter().zip(&next).all(|(old, new)| Arc::ptr_eq(old, new)));
        shown = next;
    }
    count
}

#[test]
fn ambient_motion_runs_at_60_hz_until_the_person_acts() {
    let bytes = compiled(r##"
state z = 8
Scene3D(camera: .perspective(fov: 40, position: [0, 4, z], target: [0, 0, 0]), background: "#000") {
    Light(.directional, intensity: 1, direction: [0, -1, -0.5])
    Mesh(.box).material(.glyphs("#ffffff", live: ["rate": 0.5])).sway(amount: 0.2)
    Mesh(.plane).size([8, 1, 8]).material(.water("#246"))
}.frame(width: 200, height: 150)"##);
    let mut page = open(&bytes, 200., 150.);
    let mut pictures = ready();
    pictures.draw_seconds = Some(0.);
    pictures.prepare(&page.snapshot().unwrap(), 1.).unwrap();
    lists_in_a_second(&mut page, &mut pictures, 0);
    let calm = lists_in_a_second(&mut page, &mut pictures, 1);
    assert!((59..=61).contains(&calm), "{calm}");
    let scene = scene(&page);
    page.scene_pointer(scene, 0, [100., 75.]);
    page.scene_pointer(scene, 2, [100., 75.]);
    let used = lists_in_a_second(&mut page, &mut pictures, 2);
    assert!((117..=120).contains(&used), "{used}");
    lists_in_a_second(&mut page, &mut pictures, 3);
    let calm = lists_in_a_second(&mut page, &mut pictures, 4);
    assert!((59..=61).contains(&calm), "{calm}");
    let surface = Surface { now: 5., ..sized(200., 150.) };
    page.step(&[Event::Set(SlotId(0), Input::Double(6.))], &[], surface, &mut Lines).unwrap();
    let moved = lists_in_a_second(&mut page, &mut pictures, 5);
    assert!((117..=120).contains(&moved), "{moved}");
}

#[test]
fn a_ticking_scene_slows_down_to_its_idle_rate_until_input() {
    for (idle, rate) in [(30, 30), (0, 120)] {
        let bytes = compiled(&format!(r##"
state t = 0.0
on tick(dt) {{ t += dt }}
Scene3D(camera: .perspective(fov: 40, position: [0, 4, 8], target: [0, 0, 0]), background: "#000", idleFps: {idle}) {{
    Light(.directional, intensity: 1, direction: [0, -1, -0.5])
    Mesh(.box).position([0, t, 0])
}}.frame(width: 200, height: 150)"##));
        let mut page = open(&bytes, 200., 150.);
        let mut pictures = ready();
        pictures.draw_seconds = Some(0.);
        pictures.prepare(&page.snapshot().unwrap(), 1.).unwrap();
        lists_in_a_second(&mut page, &mut pictures, 0);
        let calm = lists_in_a_second(&mut page, &mut pictures, 1);
        assert!(calm.abs_diff(rate) <= 3, "{calm} {rate}");
        let scene = scene(&page);
        page.scene_pointer(scene, 0, [100., 75.]);
        let used = lists_in_a_second(&mut page, &mut pictures, 2);
        assert!((117..=120).contains(&used), "{used}");
        page.scene_pointer(scene, 2, [100., 75.]);
        lists_in_a_second(&mut page, &mut pictures, 3);
        lists_in_a_second(&mut page, &mut pictures, 4);
        let calm = lists_in_a_second(&mut page, &mut pictures, 5);
        assert!(calm.abs_diff(rate) <= 3, "{calm} {rate}");
        page.session().scene_keys().unwrap()[1].press_named("a", true).unwrap();
        lists_in_a_second(&mut page, &mut pictures, 6);
        let steered = lists_in_a_second(&mut page, &mut pictures, 7);
        assert!((117..=120).contains(&steered), "{steered}");
    }
}

#[test]
fn a_held_key_brings_the_full_rate_back_on_the_processor_too() {
    let bytes = compiled(r##"
Scene3D(camera: .perspective(fov: 40, position: [0, 4, 8], target: [0, 0, 0]), background: "#000", idleFps: 30) {
    Light(.directional, intensity: 1, direction: [0, -1, -0.5])
    Mesh(.box).sway(amount: 0.2)
}.frame(width: 80, height: 60)"##);
    let page = open(&bytes, 80., 60.);
    let snap = page.snapshot().unwrap();
    let mut pictures = ScenePictures::default();
    pictures.draw_seconds = Some(0.);
    pictures.prepare(&snap, 1.).unwrap();
    let mut rate = |start: usize| {
        let steps = (start * 120..(start + 3) * 120).map(|tick| pictures.step(&snap, 0, tick as f64 / 120.).unwrap());
        (1. / steps.last().unwrap()).round()
    };
    assert_eq!(rate(1), 30.);
    page.session().scene_keys().unwrap()[1].press_named("a", true).unwrap();
    assert_eq!(rate(4), 60.);
}

#[test]
fn a_material_on_the_surface_reads_the_pictures_and_numbers_of_the_page() {
    use loom_render::scene_pictures::ShownTexture;
    use loom_scene_3d::FillPicture;
    let bytes = compiled(r##"
shader channels """
LOOM_MATERIAL(channels) { return half4(inputs.sample0(surface.local.xy).rgb * inputs.sample1(float2(0.5, 0.5)).r, 1); }
"""
Scene3D(shadows: false) {
    Mesh(.box).material(.shader("channels", textures: [["asset": "pair", "filter": "nearest"], ["values": [0.25, 1], "width": 2, "height": 1]]))
}.frame(width: 100, height: 100)"##);
    let page = open(&bytes, 100., 100.);
    let snap = page.snapshot().unwrap();
    let mut pictures = ready();
    let picture = |color: u8| FillPicture::new(2, 1, &[color; 8], false).unwrap();
    let mut show = |shown: &FillPicture| {
        pictures.await_sprite();
        let give = |_: loom_render::scene_pictures::NamedTexture<'_>| Ok(Some(ShownTexture { picture: Some(shown.clone()), ..ShownTexture::default() }));
        pictures.prepare_with_sprites(&snap, 1., false, |_, _| Ok(None), |_| None, give).unwrap();
        list(&pictures).clone()
    };
    let uploads = |draw: &Draw| -> Vec<_> {
        let shapes = draw.resources().iter().filter_map(|resource| resource.upload().ok());
        shapes.filter(|upload| upload.shape[1] == 2 && upload.shape[0] > 0).map(|upload| (upload.shape[0], upload.bytes)).collect()
    };
    let first = picture(200);
    let draw = show(&first);
    let numbers: Vec<u8> = [0.25f32, 1.].into_iter().flat_map(f32::to_le_bytes).collect();
    let mut found = uploads(&draw);
    found.sort();
    assert_eq!(found, [(55, numbers), (70, vec![200; 8])]);
    let ids = |draw: &Draw| draw.resources().iter().map(Resource::id).collect::<Vec<_>>();
    assert_eq!(ids(&show(&first)), ids(&draw));
    assert_ne!(ids(&show(&picture(90))), ids(&draw));
}

#[test]
fn every_scene_the_mac_compares_is_a_list_and_a_picture_of_the_same_size() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../Tests/Fixtures/scene3d");
    let mut names: Vec<_> = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()).collect();
    names.sort();
    assert_eq!(names.len(), 19);
    let maps = std::fs::read(format!("{folder}/../models/maps.payload")).unwrap();
    let maps = ModelLibrary::default().asset("", None, Some(&maps), loom_render::scene_pictures::Trust::App).unwrap();
    let spark = PanelTexture::sprite(8, 8, [255, 160, 40, 255].repeat(64)).unwrap();
    let letter: GlyphMask = |_, [width, height], _| {
        Some((0..width * height).map(|i| if (i % width * 4 / width).abs_diff(i / width * 4 / height) < 2 { 255 } else { 0 }).collect())
    };
    for name in names {
        let bytes = compiled(&std::fs::read_to_string(&name).unwrap());
        let mut page = open(&bytes, 200., 160.);
        step(&mut page, 1, 200., 160.);
        let snap = page.snapshot().unwrap();
        let mut pictures = ready();
        pictures.glyph_mask = Some(letter);
        pictures.models.push(("maps.glb".into(), maps.clone()));
        let show = |pictures: &mut ScenePictures, capture| {
            let sprite = |name: &str| (name == "spark").then(|| spark.clone());
            pictures.prepare_with_sprites(&snap, 2., capture, |_, _| Ok(None), sprite, |_| Ok(None)).unwrap()
        };
        show(&mut pictures, false);
        assert!(pictures.images().is_empty(), "{name:?}");
        assert_eq!(sides(list(&pictures)), [400, 320], "{name:?}");
        show(&mut pictures, true);
        let [image] = pictures.images() else { panic!("{name:?}: {} pictures", pictures.images().len()) };
        assert_eq!([image.width, image.height], [400, 320], "{name:?}");
        if let Some(folder) = std::env::var_os("LOOM_SHOTS") {
            let mut out = b"P6 400 320 255\n".to_vec();
            out.extend(image.pixels.chunks(4).flat_map(|p| [p[0], p[1], p[2]]));
            std::fs::write(std::path::Path::new(&folder).join(name.with_extension("ppm").file_name().unwrap()), out).unwrap();
        }
        let corner = &image.pixels[..4];
        let painted = image.pixels.chunks(4).filter(|pixel| *pixel != corner).count();
        assert!(painted > 400 * 320 / 20, "{name:?} paints {painted} pixels");
    }
}

#[path = "metal_scene/transfer.rs"]
mod transfer;
