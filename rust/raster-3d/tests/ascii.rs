#![forbid(unsafe_code)]

use loom_raster_3d::{IDENTITY, Instance, Mesh, Renderer, Scene, Surface, Target, Vertex};
use std::sync::Arc;

const CLEAR: [u8; 4] = [255, 0, 0, 128];

fn mesh(corners: &[([f32; 3], [f32; 3])], indices: Vec<u32>, color: u32, ascii_style: u8) -> Instance {
    let vertex = |&(position, normal)| Vertex { position, normal, color: u32::MAX, uv: [0.; 2] };
    Instance {
        mesh: Mesh::new(corners.iter().map(vertex).collect(), indices).unwrap(),
        transform: IDENTITY,
        color,
        surface: Surface { ascii_style, ..Surface::new(0, 0, 0) },
    }
}

fn triangle(side: f32, z: f32, color: u32, style: u8) -> Instance {
    let corners = [[-side, -side, z], [side, -side, z], [0., side, z]];
    mesh(&corners.map(|at| (at, [0., 0., 1.])), vec![0, 1, 2], color, style)
}

#[test]
fn one_center_sample_controls_color_depth_and_info() {
    let mut renderer = Renderer::default();
    let mut scene = Scene::default();
    scene.view.ascii = true;
    scene.view.eye = [0., 0., 8.25];
    scene.view.background = 0x8000_00ff;
    let far = triangle(1., 0.75, 0xff00_00ff, 0);
    let near = triangle(0.125, 0.25, 0xff00_ff00, 3);
    let late = triangle(0.125, 0.25, 0xffff_0000, 0);
    for [first, second] in [[&far, &near], [&near, &far]] {
        scene.instances = [first, second, &late].map(Instance::clone).into();
        let image = renderer.draw(&scene, 1, 1).unwrap();
        assert_eq!(image.pixels, [0, 255, 0, 255]);
        assert_eq!(image.depth, [0.25]);
        assert_eq!(image.info, [[128, 3, 0, 189]]);
    }
    scene.instances.clear();
    let image = renderer.draw(&scene, 1, 1).unwrap();
    assert_eq!(image.pixels, [128, 0, 0, 255]);
    assert_eq!(image.depth, [1.]);
    assert_eq!(image.info, [CLEAR]);
    scene.view.ascii = false;
    scene.instances.push(near);
    assert_eq!(renderer.draw(&scene, 1, 1).unwrap().pixels, [128, 0, 0, 128]);
}

#[test]
fn distance_and_normal_are_perspective_correct_and_depth_is_linear_on_the_screen() {
    let mut scene = Scene::default();
    scene.view.ascii = true;
    scene.view.view_proj = [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., -1., -1.], [0., 0., -1., 0.]];
    let side = [1., 0., 0.];
    let corners = [([-2., -2., -2.], side), ([2., -2., -2.], side), ([0., 8., -8.], [0., 1., 0.])];
    scene.instances.push(mesh(&corners, vec![0, 1, 2], u32::MAX, 0));
    let mut renderer = Renderer::default();
    let image = renderer.draw(&scene, 1, 1).unwrap();
    assert_eq!(image.depth, [0.6875]);
    assert_eq!(image.info, [[73, 0, 0, 197]]);
}

#[test]
fn every_pixel_of_a_row_keeps_its_own_info() {
    let mut scene = Scene::default();
    scene.view.ascii = true;
    scene.view.eye = [0., 0., 8.];
    scene.view.view_proj = [[0.0625, 0., 0., 0.], [0., 2., 0., 0.], [0., 0., -0.0625, 0.], [0., 0., 0.4375, 1.]];
    let mut colors = [0xff00_0000u32; 32];
    let mut info = [CLEAR; 32];
    let mut start = 1;
    for width in 1..=6u8 {
        let (end, z) = (start + usize::from(width), f32::from(width - 1));
        let (left, right) = (start as f32 - 16., end as f32 - 16.);
        let color = 0xff00_0000 | u32::from(width) * 0x0011_2233;
        let corners = [[left, -1., z], [right, -1., z], [right, 1., z], [left, 1., z]];
        let corners = corners.map(|at| (at, [0., 0., 1.]));
        scene.instances.push(mesh(&corners, vec![0, 1, 2, 0, 2, 3], color, width));
        for x in start..end {
            let distance = (x as f32 - 15.5).hypot(z - 8.);
            colors[x] = color;
            info[x] = [(distance / (distance + 8.) * 255.).round_ties_even() as u8, width, 0, 189];
        }
        start = end + 1;
    }
    let mut renderer = Renderer::default();
    let image = renderer.draw(&scene, 32, 1).unwrap();
    assert_eq!(image.pixels, colors.map(u32::to_le_bytes).as_flattened());
    assert_eq!(image.info, info);
}

#[test]
fn one_band_is_staged_for_a_lane_and_the_last_band_may_be_partial() {
    let (width, height, band) = (512, 16 * 16 + 7, 16);
    let mut pixels = vec![0; width * height * 4];
    let mut depth = vec![0.; width * height];
    let mut info = vec![[0; 4]; width * height];
    let mut renderer = Renderer::default();
    let mut draw = |background, bands: Option<std::ops::Range<usize>>| {
        let mut scene = Scene::default();
        scene.view.ascii = true;
        scene.view.background = background;
        let start = bands.as_ref().map_or(0, |bands| bands.start) * band * width;
        let (pixels, depth, info) = (&mut pixels[start * 4..], &mut depth[start..], &mut info[start..]);
        renderer.draw_into(&Arc::new(scene), Target { bands, width, height, pixels, depth, info }).unwrap();
        renderer.bytes()
    };
    assert!(draw(0xff00_00ff, None) + width * height * 12 < width * height * 20);
    draw(0xff00_ff00, Some(3..17));
    for row in 0..height {
        let last = (row + 1) * width - 1;
        let color = if row < 3 * band { [255, 0, 0, 255] } else { [0, 255, 0, 255] };
        assert_eq!(pixels[last * 4..][..4], color, "{row}");
        assert_eq!(info[last], CLEAR);
        assert_eq!(depth[last], 1.);
    }
}
