use super::*;
use loom_scene_3d::{Assets, demo_model};

#[test]
fn the_vignette_keeps_alpha_and_matches_the_radial_gain_on_every_pixel() {
    let mut effect = loom_raster_3d::Vignette::default();
    let rgba = [77, 123, 6, 160];
    for (w, h) in [(1, 1), (3, 3), (31, 23), (128, 96), (97, 129)] {
        for strength in [0.25, 0.5, 1.] {
            let mut pixels = rgba.repeat(w * h);
            assert!(effect.apply(strength, w, h, &mut pixels));
            for (i, pixel) in pixels.chunks_exact(4).enumerate() {
                let x = ((i % w) as f64 + 0.5) / w as f64 - 0.5;
                let y = (((i / w) as f64 + 0.5) / h as f64 - 0.5) * 1.12;
                let t = ((x.hypot(y) - 0.3) / 0.49).clamp(0., 1.);
                let gain = 1. - f64::from(strength) * t * t * (3. - 2. * t);
                for k in 0..3 {
                    let expected = (f64::from(rgba[k]) * gain).round_ties_even() as u8;
                    assert!(pixel[k].abs_diff(expected) <= 1, "{w}x{h} at {i}");
                }
                assert_eq!(pixel[3], 160);
            }
        }
    }
}

#[test]
fn a_ripple_tracks_its_hero_and_the_vignette_leaves_the_center_alone() {
    let pond = |material, vignette| {
        Stage::new(&format!(r##"
 Scene3D(camera: .perspective(fov: 40, position: [0,4,8], target: [0,0,0]), background: "#202020", shadows: false, vignette: {vignette}) {{
 Light(.ambient, intensity: 0.3)
 Light(.point, color: "#ffb060", intensity: 3, range: 6).position([0,1.2,-3])
 Mesh(.plane).size([20,1,20]).material({material})
 Mesh(.box).size(0.3).position([1.5,0.15,1]).color("#fff").id("hero")
 }}.frame(width: 240,height: 180)"##)).at_time(1.)
    };
    let plain = r##".lambert("#0c2030")"##;
    let ground = pond(plain, 0.);
    let shaded = pond(plain, 0.6);
    let water = pond(r##".water("#0c2030", ripples: ["hero"])"##, 0.);
    assert_eq!(water.uniform(22)[2], 1.);
    assert_eq!(water.uniform(23), [1.5, 0., 1., 1.]);
    assert_eq!(shaded.uniform(22)[1], 0.6);
    assert!(water.lively);
    assert!(luma(&shaded.at(2, 2)) * 4 < luma(&ground.at(2, 2)) * 3);
    assert!((luma(&shaded.at(240, 180)) - luma(&ground.at(240, 180))).abs() <= 3);
    let mut tones = std::collections::BTreeSet::new();
    let (mut bright, mut mid, mut glints) = (0, 0, 0);
    let (mut lo, mut hi) = ([usize::MAX; 2], [0; 2]);
    for y in 0..360 {
        for x in 0..480 {
            let pixel = water.at(x, y);
            let delta = luma(&pixel) - luma(&ground.at(x, y));
            if y >= 180 && x % 2 == 0 && y % 2 == 0 {
                glints += usize::from(delta > 60);
                tones.insert(luma(&pixel) / 16);
            }
            if i32::from(pixel[0]) <= i32::from(pixel[2]) + 60 {
                continue;
            }
            if delta > 250 {
                bright += 1;
                lo = [lo[0].min(x), lo[1].min(y)];
                hi = [hi[0].max(x), hi[1].max(y)];
            } else if delta > 90 {
                mid += 1;
            }
        }
    }
    assert!(glints > 40 && tones.len() > 6);
    assert!(bright > 20 && mid < bright * 2, "{bright} bright {mid} mid");
    assert!(hi[1] - lo[1] > 2 * (hi[0] - lo[0]));
}

#[test]
fn shadow_strength_and_contact_occlusion_affect_only_shaded_ground() {
    let rig = Assets::<Rest>::default()
        .asset("rig.glb", None, Some(&demo_model(true)), Trust::App)
        .unwrap();
    let draw = |extra| {
        let mut stage = Stage::new(&format!(
            r##"
 Scene3D(camera: .perspective(fov: 40, position: [0,9,9], target: [0,0,0]), background: "#000000"{extra}) {{
 Light(.ambient, intensity: 0.5)
 Light(.directional, intensity: 1, direction: [1,-1,0])
 Mesh(.plane).size([30,1,30]).color("#707070")
 Mesh(.box).size([2,2,2]).position([-3,1,0]).color("#707070")
 Model("rig.glb").play("idle").speed(0).position([3,0,0]).id("hero")
 }}.frame(width: 240,height: 180)"##
        ));
        stage
            .scene
            .model_resource("rig.glb", Some(rig.clone()))
            .unwrap();
        stage.at_time(0.)
    };
    let plain = draw(", contactShadows: false");
    let strong = draw(", shadowStrength: 1, shadowAmbient: 0.3");
    let contact = draw("");
    assert_eq!(plain.uniform(22)[3], 0.);
    assert!(strong.uniform(22)[3] > 0.);
    assert_eq!(&strong.uniform(27)[2..], &[1., 0.3]);
    let sample = |picture: &Picture, x, z| {
        let matrix = std::array::from_fn(|i| picture.uniform(i));
        let [u, v, _, w] = loom_raster_3d::math::transform(matrix, [x, 0., z, 1.]);
        luma(&picture.at(
            ((1. + u / w) * 240.) as usize,
            ((1. - v / w) * 180.) as usize,
        ))
    };
    assert!(sample(&plain, -1.1, 0.3) * 10 < sample(&plain, 0., 3.) * 9);
    assert!(sample(&strong, -1.1, 0.3) * 10 < sample(&plain, -1.1, 0.3) * 6);
    assert!((sample(&strong, 0., 3.) - sample(&plain, 0., 3.)).abs() <= 6);
    let darker = (240..480)
        .flat_map(|x| (140..230).map(move |y| (x, y)))
        .filter(|&(x, y)| luma(&contact.at(x, y)) * 20 < luma(&plain.at(x, y)) * 19)
        .count();
    assert!(darker > 20, "{darker} pixels");
}
