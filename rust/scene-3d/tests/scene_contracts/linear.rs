use super::*;

fn shot(nodes: &str, linear: bool) -> Picture {
    shot_at_width(nodes, linear, 80)
}

fn shot_at_width(nodes: &str, linear: bool, width: usize) -> Picture {
    let mut stage = Stage::new(&format!(
        "Scene3D(camera: .perspective(fov: 45, position: [0, 0, 5], target: [0, 0, 0]), shadows: false, linear: {linear}) {{ {nodes} }}.frame(width: 40, height: 40)"
    ));
    let half = (0..1024)
        .flat_map(|i| {
            if i % 32 < 16 {
                [255, 0, 0, 255]
            } else {
                [0, 0, 255, 255]
            }
        })
        .collect();
    for (name, pixels) in [("half", half), ("spark", vec![255; 4096])] {
        stage
            .scene
            .driver
            .texture(name, Some(&Texture::sprite(32, 32, pixels).unwrap()));
    }
    let picture = stage.render(0., [width, 80]);
    assert!(
        matches!(picture.draw.commands()[0],Command::Surface{linear:value,..} if value==linear)
    );
    picture
}

fn near(actual: [u8; 4], expected: [u8; 4]) {
    assert!(
        actual
            .into_iter()
            .zip(expected)
            .all(|(a, b)| a.abs_diff(b) <= 2),
        "{actual:?} vs {expected:?}"
    );
}

#[test]
fn the_point_light_reaches_the_shader_in_world_units() {
    let level = |distance| {
        let view = shot(
            &format!(
                r##"Light(.point, intensity: 4, range: 1000).position([0, 0, {distance}]) Mesh(.plane).size(3).rotation([90, 0, 0]).material(.gloss("#ffffff", roughness: 1))"##
            ),
            true,
        );
        assert_eq!(view.uniform(7)[3], 1.);
        assert_eq!(view.uniform(10), [0., 0., distance, 1000.]);
        assert_eq!(view.uniform(14), [4., 4., 4., 0.]);
        let value = f32::from(view.at(40, 40)[0]) / 255.;
        ((value + 0.055) / 1.055).powf(2.4)
    };
    assert!((level(4.) / level(8.) - 4.).abs() < 0.3);
}

#[test]
fn ambient_is_linear_and_unlit_color_survives_encoding() {
    for (intensity, material, expected) in [
        (1., r##".unlit("#336699")"##, [51, 102, 153, 255]),
        (
            0.5,
            r##".gloss("#ffffff", roughness: 1)"##,
            [188, 188, 188, 255],
        ),
    ] {
        let view = shot(
            &format!(
                "Light(.ambient, intensity: {intensity}) Mesh(.box).size(1).material({material})"
            ),
            true,
        );
        assert_eq!(view.uniform(7), [intensity, intensity, intensity, 0.]);
        assert!(
            view.at(40, 40)
                .into_iter()
                .zip(expected)
                .all(|(a, b)| a.abs_diff(b) <= 1)
        );
        assert_eq!(view.at(2, 2), [0; 4]);
    }
}

#[test]
fn the_sprite_sheet_carries_both_cells_at_half_time() {
    let view = shot(
        r#"Emitter3D(image: "half", frames: [2, 1], fps: 0.5, rate: 1, life: 9, velocity: 0, size: 0.5, warmUp: 1.99)"#,
        true,
    );
    assert_eq!(view.cards(), [1]);
    let [red, green, blue, alpha] = view.at(40, 40);
    assert!(red > 60 && blue > 60 && red.abs_diff(blue) < 6);
    assert_eq!([green, alpha], [0, 255]);
}

#[test]
fn emitters_select_distinct_blend_pipelines_and_respect_opaque_depth() {
    let mut pipelines = std::collections::BTreeSet::new();
    for linear in [true, false] {
        for additive in [true, false] {
            let settings = if additive {
                r#"rate: 2, intensity: 0.25, blend: "additive", warmUp: 1.2"#
            } else {
                r##"rate: 1, color: "#ff8000", warmUp: 1.5"##
            };
            let view = shot(
                &format!(
                    r#"Emitter3D(image: "spark", life: 9, velocity: 0, size: 0.5, {settings})"#
                ),
                linear,
            );
            assert_eq!(view.cards(), [if additive { 2 } else { 1 }]);
            assert_eq!(view.at(4, 4), [0; 4]);
            if !additive {
                near(view.at(40, 40), [255, 128, 0, 255]);
            } else if linear {
                near(view.at(40, 40), [188, 188, 188, 255]);
            }
            let pipeline = view
                .draw
                .commands()
                .iter()
                .find_map(|command| match command {
                    Command::Pipeline(p) => Some(*p as u8),
                    _ => None,
                })
                .unwrap();
            assert!(pipelines.insert(pipeline));
        }
    }
    let hidden = shot(
        r##"Light(.ambient, intensity: 1) Mesh(.box).size(1).position([0, 0, 2]).material(.unlit("#00ff00")) Emitter3D(image: "spark", rate: 1, life: 9, velocity: 0, size: 0.2, warmUp: 1.5)"##,
        true,
    );
    assert_eq!(hidden.cards(), [1]);
    near(hidden.at(40, 40), [0, 255, 0, 255]);
}

#[test]
fn texture_offsets_change_the_gloss_buffer_and_emission_lights_dark_pixels() {
    let surface = |offset| {
        shot(
            &format!(
                r##"Light(.ambient, intensity: 1) Mesh(.plane).size(3).rotation([90, 0, 0]).material(.gloss("#ffffff", roughness: 1, texture: ["asset": "half", "wrap": "repeat", "offset": [{offset}, 0]]))"##
            ),
            true,
        )
    };
    let still = surface(0.);
    let slid = surface(0.5);
    assert!(&still.draw.bytes()[1024..] != &slid.draw.bytes()[1024..]);
    near(still.at(30, 40), [255, 0, 0, 255]);
    near(still.at(50, 40), [0, 0, 255, 255]);
    near(slid.at(30, 40), [0, 0, 255, 255]);
    let glow = shot(
        r##"Light(.ambient, intensity: 0) Mesh(.plane).size(3).rotation([90, 0, 0]).material(.gloss("#000000", emissive: "half", emission: 0.5, roughness: 1))"##,
        true,
    );
    near(glow.at(30, 40), [188, 0, 0, 255]);
}

#[test]
fn one_instanced_draw_keeps_both_ends_of_each_particle_stream() {
    for rate in [100, 160, 3000] {
        let stream = |width| {
            shot_at_width(
                &format!(
                    r#"Emitter3D(image: "spark", rate: {rate}, life: 9, velocity: 1, direction: [1, 0, 0], size: 0.1, warmUp: 1.5)"#
                ),
                true,
                width,
            )
        };
        let view = stream(80);
        assert_eq!(view.cards(), [rate * 3 / 2]);
        let offset = view
            .draw
            .commands()
            .iter()
            .find_map(|command| match command {
                Command::Buffer {
                    offset,
                    stride: 64,
                    count,
                    ..
                } if *count == rate * 3 / 2 => Some(*offset),
                _ => None,
            })
            .unwrap();
        let places = (0..rate * 3 / 2).map(|i| view.vector(offset + 64 * i)[0]);
        assert!(places.clone().any(|x| x < 0.02));
        assert!(places.clone().any(|x| x > 1.47));
        near(view.at(67, 40), [255; 4]);
        assert_eq!(view.at(74, 40)[3], 0);
        let within_cpu_overdraw_budget = if rate == 3000 { stream(640) } else { view };
        let center = within_cpu_overdraw_budget.width / 2;
        near(within_cpu_overdraw_budget.at(center + 2, 40), [255; 4]);
    }
}
