use super::*;
use loom_raster_3d::{Glyph, metal::Resource};
use loom_runtime::{layout::style::key::NODE3D, model::Value};
use loom_scene_3d::{Alphabet, ParticleSettings, particle_budget};

#[test]
fn blank_glyphs_are_rejected_and_extended_scalars_keep_first_use_order() {
    let page = |glyphs| format!(r#"Scene3D {{ Particles3D(count: 20, glyphs: "{glyphs}") }}"#);
    compile(&page("₿")).unwrap();
    assert!(compile(&page("   ")).is_err());
    let mut alphabet = Alphabet::new(&[], true).unwrap();
    assert_eq!(alphabet.text("a₿b€₿", 16), [b'a', 128, b'b', 129, 128]);
    assert_eq!(alphabet.table, ['₿', '€']);
}

#[test]
fn splash_and_mesh_letters_share_the_particle_alphabet() {
    let page = open(
        r##"Scene3D(background: "#000") {
 Particles3D(count: 20, glyphs: "₿*$", collide: true, splash: "°.").id("coins")
 Mesh(.box).material(.glyphs("#fff", alphabet: "█▓₿")).id("wall")
 GlyphGrass(area: [2, 2], glyphs: "↑/").id("grass")
 }.frame(width: 200, height: 100)"##,
    );
    let values = page.values();
    let coins = page.properties().iter().find(|p| p.key == NODE3D).unwrap();
    let Value::Record(id) = coins.value else {
        panic!()
    };
    let (keys, fields) = values.record(id).unwrap();
    let spec = fields[keys
        .iter()
        .position(|&k| values.string(k).unwrap() == "particles")
        .unwrap()];
    let mut alphabet = Alphabet::new(&[], true).unwrap();
    let particles = ParticleSettings::read(values, spec, &mut alphabet);
    assert_eq!(particles.glyphs, [128, b'*', b'$']);
    assert_eq!(particles.splashes, [129, b'.']);
    assert_eq!(alphabet.text("█▓₿", 16), [130, 131, 128]);
    assert_eq!(alphabet.text("↑/", 16), [132, b'/']);
    assert_eq!(alphabet.table, ['₿', '°', '█', '▓', '↑']);
}

#[test]
fn the_scene_reports_dropped_glyphs_without_reassigning_codes() {
    let mut alphabet = Alphabet::new(&[], true).unwrap();
    let letters: Vec<_> = ('\u{2800}'..'\u{2850}').collect();
    for part in letters.chunks(16) {
        alphabet.text(&part.iter().collect::<String>(), 16);
    }
    assert_eq!(alphabet.table, letters[..64]);
    assert_eq!(alphabet.dropped, 16);
    assert_eq!(alphabet.text("⠀*", 16), [128, b'*']);
    assert_eq!(Alphabet::default().text("₿*", 16), [b'*']);
    for n in [255, 256, 10000] {
        let result = alphabet.text(&format!("{}*", "😀".repeat(n)), 16);
        assert_eq!(result, if n == 255 { b"*".as_slice() } else { &[] });
    }
}

fn sheet(view: &Picture) -> &Resource {
    let resource = view
        .draw
        .resources()
        .iter()
        .find(|r| matches!(r, Resource::Sheet(_)))
        .unwrap();
    assert!(view.draw.commands().contains(&Command::Texture {
        index: 2,
        id: resource.id(),
        is_decoded: false
    }));
    resource
}

#[test]
fn the_sheet_caches_the_requested_masks_and_leaves_other_extended_slots_blank() {
    let mut stage = Stage::new(
        r##"state alphabet = "₿█"
 Scene3D(shadows: false) { Mesh(.box).material(.glyphs("#fff", alphabet: alphabet)) }.frame(width: 100,height: 100)"##,
    );
    let first = stage.render(0., [80; 2]);
    let upload = sheet(&first).upload().unwrap();
    assert_eq!(&upload.shape[1..], &[40, 64, 3 * (94 + 64), 7]);
    let extra = &upload.bytes[3 * 94 * Glyph::ALPHA_BYTES..];
    assert!(extra.len() <= 700_000);
    let ink: Vec<_> = extra
        .chunks_exact(Glyph::ALPHA_BYTES)
        .enumerate()
        .filter(|(_, mask)| mask.iter().any(|&v| v > 0))
        .collect();
    assert_eq!(ink.len(), 2);
    assert_eq!(ink[0].0 % 64, 0);
    assert_eq!(ink[1].0 % 64, 1);
    assert!(
        ink[1].1.iter().filter(|&&v| v > 0).count() > ink[0].1.iter().filter(|&&v| v > 0).count()
    );
    let next = stage.render(1. / 60., [80; 2]);
    assert_eq!(sheet(&first).id(), sheet(&next).id());
    stage
        .session
        .step(&[loom_runtime::session::Event::Set(
            loom_runtime::model::SlotId(0),
            loom_runtime::session::Input::Text("♥★"),
        )])
        .unwrap();
    let changed = stage.render(0., [80; 2]);
    assert_ne!(sheet(&first).id(), sheet(&changed).id());
}

#[test]
fn extended_ink_draws_on_both_the_box_and_the_particles() {
    let render = |glyphs, alphabet| {
        Stage::new(&format!(r##"
 Scene3D(camera: .perspective(fov: 40, position: [0, 2.2, 6], target: [0, 1, 0]), background: "#000000", shadows: false) {{
 Light(.ambient, intensity: 0.9)
 Mesh(.box).size([2, 2, 2]).position([-1.6, 1, 0]).material(.glyphs("#ffd040", alphabet: "{alphabet}", scale: 4, ink: 3))
 Particles3D(count: 60, at: [1.6, 1.2, 0], area: [1.6, 1.6, 0.4], life: 30, size: 0.5, color: "#f7931a", glyphs: "{glyphs}", lit: false)
 }}.frame(width: 240, height: 180)"##)).at_time(0.5)
    };
    let unicode = render("₿", "█▓");
    let dots = render(".", ".");
    assert_eq!(sheet(&dots).upload().unwrap().shape[3], 282);
    assert_eq!(sheet(&unicode).upload().unwrap().shape[3], 474);
    for right in [true, false] {
        let lit = |view: &Picture| {
            view.pixels
                .chunks_exact(4)
                .enumerate()
                .filter(|(i, p)| (i % view.width > view.width / 2) == right && luma(p) > 200)
                .count()
        };
        assert!(
            lit(&unicode) > 3 * lit(&dots),
            "{} vs {}",
            lit(&unicode),
            lit(&dots)
        );
    }
}

#[test]
fn material_one_hundred_uses_its_own_cutout() {
    let draw = |count| {
        let decoys:String=(0..count).map(|i|format!(r##"Mesh(.box).position([{},0,0]).material(.glyphs("#fff", alphabet: "a{i}", scale: 3)) "##,40+i*2)).collect();
        Stage::new(&format!(r##"Scene3D(camera: .perspective(fov: 30, position: [0, 3, 5], target: [0, 0, 0]), background: "#000000", shadows: false) {{
 Light(.ambient, intensity: 1)
 {decoys}
 Mesh(.box).size([2, 2, 2]).material(.glyphs("#ffffff", alphabet: ".", scale: 3, fill: 0, cutout: 0.5))
 }}.frame(width: 200, height: 150)"##)).render(0.,[400,300])
    };
    let alone = draw(0);
    let crowded = draw(99);
    assert!(crowded.draw.commands().iter().any(|c| matches!(
        c,
        Command::Buffer {
            index: 3,
            count: 100,
            ..
        }
    )));
    assert!(
        alone
            .pixels
            .chunks_exact(4)
            .filter(|p| luma(p) > 200)
            .count()
            > 50
    );
    assert!(alone.pixels == crowded.pixels);
}

#[test]
fn seventy_two_candidates_become_one_ranked_batch_with_a_shared_limit() {
    let systems:String=(0..70).rev().map(|i|format!(r#"Particles3D(count: 100, at: [0, 1, -{i}], area: [0.1, 0.1, 0.1], life: 5).id("p{i}") "#)).collect();
    let mut stage = Stage::new(&format!(
        r##"Scene3D(camera: .perspective(fov: 50, position: [0, 2, 10], target: [0, 1, 0]), background: "#000", shadows: false) {{
 Particles3D(count: 100, at: [0, 1, 400], area: [1, 1, 1], life: 1).id("behind")
 {systems}
 Particles3D(count: 50, follow: "camera", area: [10,4,1], life: 3).id("air")
 }}.frame(width: 240,height: 180)"##
    ));
    assert_eq!(
        stage
            .session
            .properties()
            .iter()
            .filter(|p| p.key == NODE3D)
            .count(),
        72
    );
    let picture = stage.render(0., [160, 120]);
    assert_eq!(picture.cards(), [4750]);
    let offset = picture
        .draw
        .commands()
        .iter()
        .find_map(|c| match c {
            Command::Buffer {
                stride: 52,
                offset,
                count: 4750,
                ..
            } => Some(*offset),
            _ => None,
        })
        .unwrap();
    for i in 0..4750 {
        let z = picture.vector(offset + i * 52)[2];
        if i < 50 {
            assert!((-6.0..6.).contains(&z), "{i} {z}");
        } else {
            assert_eq!(z.round(), -(((i - 50) / 100) as f32));
        }
    }
    assert_eq!(particle_budget(Trust::Untrusted), 3000);
    stage.scene = DocumentScene::new(Trust::Untrusted);
    stage.scene.driver.glyph_mask = Some(mask);
    assert_eq!(stage.render(0., [160, 120]).cards(), [3000]);
}
