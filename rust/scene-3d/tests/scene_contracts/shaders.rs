use super::*;
use loom_runtime::{
    model::SlotId,
    session::{Event, Input},
};

const LENS: &str = r##"
shader screenLens """
LOOM_MATERIAL(screenLens) {
    if (u.args[0].w > 0) { return loom_color(u.args[0]); }
    return surface.screen.x < 0.5 ? half4(1, 0, 0, 1) : half4(0, 0, 1, 1);
}
"""

state tint = "#FF0000"
Scene3D(camera: .perspective(fov: 40, position: [0, 0, 6], target: [0, 0, 0]), background: "#000000", shadows: false) {
    Light(.ambient, intensity: 1)
    Mesh(.box).size([6, 6, 0.2]).material(.shader("screenLens", args: [tint]))
    Mesh(.box).size([0.6, 0.6, 0.6]).position([0, -1, 1]).material(.unlit).color("#00FF00")
}.frame(width: 120, height: 80)
"##;

const LOCAL: &str = r##"
shader sides """
LOOM_MATERIAL(sides) {
    float3 tint = surface.local.x < 0 ? float3(1, 0, 0) : loom_color(u.args[0]).rgb;
    float facing = dot(surface.localNormal, float3(0, 0, 1)) * step(0.5, dot(surface.localView, float3(0, 0, 1)));
    float3 axis = surface.model * float3(1, 0, 0);
    return half4(half3(tint * facing * axis.x), 1);
}
"""
Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0]), background: "#000000", shadows: false) {
    Mesh(geometry: ["positions": [-1, -1, 0, -0.2, -1, 0, -0.2, 1, 0, -1, 1, 0, 0.2, -1, 0, 1, -1, 0, 1, 1, 0, 0.2, 1, 0], "indices": [0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7]])
        .material(.shader("sides", args: ["#00FF00"]))
}.frame(width: 100, height: 100)
"##;

const SPRITES: &str = r##"
shader paint """
LOOM_INSTANCE(paint) { return half4(half3(instance.args.rgb), 1.0h); }
"""
shader paintPlace """
LOOM_PLACE(paintPlace) {
    float4 at = u.args[0];
    return float4x4(float4(u.size.x * at.x, u.size.y * at.y, u.size.y * at.z, 0.0), u.args[1], float4(0.0), float4(1.0, 0.0, 0.0, 0.0));
}
"""
state shade = 0.0
Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0]), background: "clear", shadows: false) {
    Sprites3D("paint", [0.5, 0.5, 0.8, 0], [1, 0, 0, 1], instances: 1, place: "paintPlace", depth: .back)
    Mesh(.box).size([1, 1, 1]).material(.unlit).color("#00FF00")
    Sprites3D("paint", [0.5, 0.5, 0.1, 0], [0, 0, shade, 1], instances: 1, place: "paintPlace", depth: .front).animation(duration: 1, curve: "linear")
}.frame(width: 100, height: 100)
"##;

const HALVES: &str = r##"
shader halves """
LOOM_MATERIAL(halves) {
    return surface.local.x < 0 ? half4(1, 0, 0, 1) : half4(loom_color(u.args[0]));
}
"""
Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0]), background: "#000000", shadows: false) {
    Mesh(geometry: ["positions": [-1, -1, 0, 1, -1, 0, 1, 1, 0, -1, 1, 0], "indices": [0, 1, 2, 0, 2, 3]])
        .material(.shader("halves", args: ["#00FF00"]))
}.frame(width: 100, height: 100)
"##;

fn capture(
    scene: &mut DocumentScene,
    page: &Session<'_>,
    dt: f64,
    [width, height]: [usize; 2],
) -> Vec<u8> {
    scene.driver.raster_size = Some([width, height]);
    let root = DocumentScene::containers(page, 0, None, 1)[0];
    let frame = scene
        .frame_session(
            page,
            1,
            root,
            dt,
            [width as f32 / 2., height as f32 / 2.],
            &mut NoPhysics,
            &mut Rest,
        )
        .unwrap();
    assert!(!Draw::describes(frame.picture));
    Renderer::default()
        .draw(frame.picture, width, height)
        .unwrap()
        .pixels
        .to_vec()
}

fn rgb(pixels: &[u8], width: usize, x: usize, y: usize) -> [u8; 3] {
    let at = 4 * (y * width + x);
    pixels[at..at + 3].try_into().unwrap()
}

#[test]
fn the_screen_lens_respects_tint_and_depth_when_its_argument_changes() {
    let mut page = open(LENS);
    let mut scene = DocumentScene::new(Trust::App);
    let tinted = capture(&mut scene, &page, 0., [240, 160]);
    assert_eq!(rgb(&tinted, 240, 120, 40), [255, 0, 0]);
    assert_eq!(rgb(&tinted, 240, 120, 124), [0, 255, 0]);
    page.step(&[Event::Set(SlotId(0), Input::Text("clear"))])
        .unwrap();
    let split = capture(&mut scene, &page, 0., [240, 160]);
    assert_eq!(rgb(&split, 240, 40, 40), [255, 0, 0]);
    assert_eq!(rgb(&split, 240, 200, 40), [0, 0, 255]);
    assert_eq!(rgb(&split, 240, 120, 124), [0, 255, 0]);
}

#[test]
fn a_local_view_normal_and_axis_shade_two_disjoint_quads() {
    let pixels = capture(
        &mut DocumentScene::new(Trust::App),
        &open(LOCAL),
        0.,
        [200; 2],
    );
    for (x, color) in [(70, [255, 0, 0]), (100, [0; 3]), (130, [0, 255, 0])] {
        assert_eq!(rgb(&pixels, 200, x, 100), color);
    }
}

#[test]
fn a_user_material_draws_custom_geometry_in_the_page_fallback() {
    let bytes = compile(HALVES).unwrap();
    let page =
        Session::open_restricted(&bytes, loom_runtime::model::Trust::User, &[], &[]).unwrap();
    let pixels = capture(&mut DocumentScene::new(Trust::User), &page, 0., [200; 2]);
    assert_eq!(rgb(&pixels, 200, 70, 100), [255, 0, 0]);
    assert_eq!(rgb(&pixels, 200, 130, 100), [0, 255, 0]);
    assert_eq!(rgb(&pixels, 200, 10, 10), [0; 3]);
}

#[test]
fn the_front_sprite_tweens_while_the_mesh_still_covers_the_back_sprite() {
    let bytes = compile(SPRITES).unwrap();
    let mut page =
        Session::open_restricted(&bytes, loom_runtime::model::Trust::User, &[], &[]).unwrap();
    let mut scene = DocumentScene::new(Trust::User);
    let sample = |pixels: &[u8], blue: u8| {
        assert_eq!(rgb(pixels, 200, 30, 100), [255, 0, 0]);
        assert_eq!(rgb(pixels, 200, 85, 100), [0, 255, 0]);
        assert_eq!(rgb(pixels, 200, 2, 2), [0; 3]);
        assert_eq!(pixels[(2 * 200 + 2) * 4 + 3], 0);
        let [r, g, b] = rgb(pixels, 200, 100, 100);
        assert_eq!([r, g], [0, 0]);
        assert!(b.abs_diff(blue) <= 3, "{b} vs {blue}");
    };
    sample(&capture(&mut scene, &page, 0., [200; 2]), 0);
    page.step(&[Event::Set(SlotId(0), Input::Double(1.))])
        .unwrap();
    capture(&mut scene, &page, 0., [200; 2]);
    for step in 1..=10 {
        let pixels = capture(&mut scene, &page, 0.1, [200; 2]);
        if step == 5 {
            sample(&pixels, 127);
        }
        if step == 10 {
            sample(&pixels, 255);
        }
    }
}

#[test]
fn a_user_material_reaches_the_metal_list_with_its_geometry_and_color() {
    let bytes = compile(HALVES).unwrap();
    let page =
        Session::open_restricted(&bytes, loom_runtime::model::Trust::User, &[], &[]).unwrap();
    let root = DocumentScene::containers(&page, 0, None, 1)[0];
    let mut scene = DocumentScene::new(Trust::User);
    scene.driver.lists = true;
    let frame = scene
        .frame_session(&page, 1, root, 0., [100.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    let mut frames = Frames::default();
    let shot = Shot {
        size: [200; 2],
        ..Shot::default()
    };
    let draw = frames.draw(frame.picture, &shot).unwrap();
    metal::check(draw.commands(), draw.bytes().len(), draw.resources()).unwrap();
    let program = draw
        .resources()
        .iter()
        .find_map(|resource| match resource {
            metal::Resource::Program(p) => Some(p),
            _ => None,
        })
        .unwrap();
    assert!(
        program
            .text(str::to_owned)
            .starts_with("33 loom3dMaterialVertex halves\n")
    );
    let mut commands = draw
        .commands()
        .iter()
        .skip_while(|c| !matches!(c, Command::Program { id, .. } if *id == program.id()));
    let offset = commands
        .find_map(|c| match c {
            Command::Buffer {
                index: 4,
                stride: 176,
                offset,
                ..
            } => Some(*offset + 48),
            _ => None,
        })
        .unwrap();
    let color: [f32; 4] = std::array::from_fn(|i| {
        let at = offset + 4 * i;
        f32::from_le_bytes(draw.bytes()[at..at + 4].try_into().unwrap())
    });
    assert_eq!(color, [0., 1., 0., 1.]);
    assert!(commands.any(|c| matches!(
        c,
        Command::Indexed {
            count: 6,
            instances: 1
        }
    )));
}
