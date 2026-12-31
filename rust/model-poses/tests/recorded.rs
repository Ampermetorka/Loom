#![forbid(unsafe_code)]
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

#[path = "../../ascii-3d/tests/swift/mod.rs"]
mod swift;

use loom_model_payload::{Limits, decode};
use loom_model_poses::{Layer, Model, Player, Scratch, Vertex};
use loom_scene_3d::{Submesh, Trust};
use loom_wire_bytes::crc32;
use std::fmt::Display;
use swift::Swift;

const NARROW_FACES: [(&str, u32, u32); 2] = [
    ("model 102, mesh 0", 0x3aa4_68bb, 0x48f2_4735),
    ("model 2890, mesh 0", 0xefaa_3859, 0x690b_8b9d),
];

#[derive(Default)]
struct Words(Vec<u8>);

impl Words {
    fn word(&mut self, word: u32) {
        self.0.extend(word.to_le_bytes());
    }

    fn float(&mut self, value: f32) {
        self.word(if value.is_nan() {
            0x7fc0_0000
        } else {
            value.to_bits()
        });
    }

    fn floats(&mut self, values: &[f32]) {
        values.iter().for_each(|&value| self.float(value));
    }

    fn vertices(&mut self, mesh: &Submesh<'_>, shape: Option<&[Vertex]>) {
        for i in 0..mesh.positions.len() {
            let [u, v] = mesh.uv.get(i).copied().unwrap_or_default();
            self.floats(&shape.map_or(mesh.positions[i], |shape| shape[i].position));
            self.float(u);
            self.floats(&shape.map_or(mesh.normals[i], |shape| shape[i].normal));
            self.float(v);
            self.floats(mesh.weights.get(i).unwrap_or(&[1., 0., 0., 0.]));
            for j in i * 4..i * 4 + 4 {
                self.word(
                    mesh.joints
                        .get(j)
                        .map_or(0, |&joint| u16::from_le_bytes(joint).into()),
                );
            }
            self.word(mesh.cards.get(i).copied().unwrap_or_default());
            self.word(
                mesh.colors
                    .as_chunks()
                    .0
                    .get(i)
                    .map_or(0, |&color| !u32::from_le_bytes(color)),
            );
        }
    }
}

struct Answers {
    swift: Swift,
    left: u32,
    narrow: usize,
}

impl Answers {
    fn check(&mut self, name: impl Display, fill: impl FnOnce(&mut Words)) {
        let mut words = Words::default();
        fill(&mut words);
        self.left = self
            .left
            .checked_sub(1)
            .unwrap_or_else(|| panic!("{name}: no answer in Swift"));
        let name = name.to_string();
        match NARROW_FACES.get(self.narrow) {
            Some(&(mesh, old, new)) if mesh == name => {
                let swift = match self.swift.word() {
                    u32::MAX => self.swift.word(),
                    size => crc32(self.swift.take(size as usize)),
                };
                assert_eq!([swift, crc32(&words.0)], [old, new], "{name}");
                self.narrow += 1;
            }
            _ => self.swift.check(name, &words.0),
        }
    }
}

fn number(text: &str) -> Option<f32> {
    u32::from_str_radix(text, 16).ok().map(f32::from_bits)
}

fn block(swift: &mut Swift) -> Vec<u8> {
    let size = swift.word();
    swift.take(size as usize).to_vec()
}

fn check_model(name: &str, model: &Model<'_>, answers: &mut Answers) {
    for (i, mesh) in model.asset().meshes.iter().enumerate() {
        answers.check(format!("{name}, mesh {i}"), |w| {
            w.vertices(mesh, None);
            mesh.indices.iter().for_each(|&index| w.word(index));
            w.floats(&mesh.bounds.lo);
            w.floats(&mesh.bounds.hi);
            w.word(mesh.indices.len() as u32 / 3);
            w.word(mesh.material as u32);
            w.word((!mesh.joints.is_empty()).into());
            w.word((!mesh.cards.is_empty()).into());
        });
    }
    answers.check(format!("{name}, bounds"), |w| {
        for bounds in [model.asset().bounds.expect("bounds"), model.bounds()] {
            w.floats(&bounds.lo);
            w.floats(&bounds.hi);
        }
    });
    answers.check(format!("{name}, clips"), |w| {
        model
            .clips()
            .iter()
            .for_each(|clip| w.float(clip.duration()))
    });
    for i in 0..model.bind().len() {
        let joint = model.joint(&format!("j{i}")).expect("a joint");
        let part = model.asset().part(&format!("j{i}")).expect("a part");
        answers.check(format!("{name}, part {i}"), |w| {
            for (mesh, range) in part.pieces {
                [mesh, range.start, range.len()]
                    .into_iter()
                    .for_each(|v| w.word(v as u32));
            }
            w.word(joint as u32);
            w.word(part.triangles as u32);
            w.floats(&part.bounds.lo);
            w.floats(&part.bounds.hi);
        });
    }
}

fn change(player: &mut Player, model: &Model<'_>, step: &[&str]) {
    let float = |i: usize| number(step[i]).expect("a number");
    match step[0] {
        "play" => {
            if let Some(clip) = model.clip(step[1]) {
                player.play(
                    model,
                    clip,
                    step[2] == "1",
                    float(3),
                    number(step[4]),
                    number(step[5]),
                );
            }
        }
        "stop" => player.stop(),
        "speed" => player.set_speed(float(1)),
        "time" => player.set_time(model, float(1)),
        "walk" => player.set_locomotion(model, step[1].parse().ok(), float(2)),
        "advance" => {
            player.advance(model, float(1));
        }
        "layers" => {
            let layer = |f: &[&str]| Layer {
                clip: model.clip(f[0]).unwrap_or(usize::MAX),
                weight: number(f[1]).expect("a weight"),
                joint: (f[2] != "-").then(|| model.joint(f[2]).unwrap_or(usize::MAX)),
                sync: f[3] == "1",
                looped: f[4] == "1",
                additive: f[5] == "1",
            };
            player.set_layers(model, &step[1..].chunks(6).map(layer).collect::<Vec<_>>());
        }
        step => panic!("{step}"),
    }
}

fn check_steps(name: &str, model: &Model<'_>, steps: &str, answers: &mut Answers) {
    let mut player = Player::new(model);
    let mut scratch = Scratch::default();
    let mut skin = vec![[[0.; 4]; 4]; model.bind().len()];
    player.evaluate(model, &mut scratch, &mut skin);
    let mut shapes = vec![Vec::new(); model.asset().meshes.len()];
    for (at, line) in steps.lines().enumerate() {
        let step: Vec<&str> = line.split(' ').collect();
        let name = format!("{name}, step {at}, {line}");
        match step[0] {
            "pose" => {
                player.evaluate(model, &mut scratch, &mut skin);
                answers.check(&name, |w| {
                    for pose in scratch.local() {
                        w.floats(&pose.translation);
                        w.floats(&pose.rotation);
                        w.floats(&pose.scale);
                    }
                    scratch
                        .global()
                        .iter()
                        .chain(&skin)
                        .for_each(|matrix| w.floats(matrix.as_flattened()));
                    (0..shapes.len()).for_each(|i| w.floats(player.weights(model, i)));
                });
            }
            "morph" => {
                if player.is_dirty() {
                    player.evaluate(model, &mut scratch, &mut skin);
                }
                for (i, shape) in shapes.iter_mut().enumerate() {
                    let mesh = &model.asset().meshes[i];
                    let moved = model
                        .morph(i)
                        .is_some_and(|morph| morph.apply(player.weights(model, i), mesh, shape));
                    answers.check(format!("{name} of mesh {i}"), |w| {
                        if moved {
                            w.vertices(mesh, Some(shape));
                        }
                    });
                }
            }
            "bounds" => {
                let hidden: usize = step[1].parse().expect("a mask");
                let bounds = model.posed_bounds(&skin, |i| hidden >> i & 1 == 1);
                answers.check(&name, |w| {
                    if let Some(bounds) = bounds {
                        w.floats(&bounds.lo);
                        w.floats(&bounds.hi);
                    }
                });
            }
            _ => change(&mut player, model, &step),
        }
        answers.check(format!("{name}, state"), |w| {
            w.word(player.clip().map_or(u32::MAX, |clip| clip as u32));
            w.floats(&[player.time(), player.speed()]);
            [
                player.is_looped(),
                player.is_playing(),
                player.is_blending(),
                player.is_active(model),
            ]
            .into_iter()
            .for_each(|flag| w.word(flag.into()));
        });
    }
}

#[test]
fn models_move_as_in_swift_except_for_the_normals_of_narrow_faces() {
    let swift = Swift::new(
        include_bytes!("swift.zlib"),
        "d190a4e6e413d63fc66375c9331dc7fefa5fc6b2\n",
    );
    let mut answers = Answers {
        swift,
        left: 0,
        narrow: 0,
    };
    for _ in 0..answers.swift.word() {
        let name = format!("model {}", answers.swift.word());
        let (payload, steps) = (block(&mut answers.swift), block(&mut answers.swift));
        let steps = str::from_utf8(&steps).expect("steps");
        answers.left = answers.swift.word();
        let Ok(model) =
            decode(&payload, Limits::STANDARD).and_then(|model| Model::new(&model, Trust::App))
        else {
            assert_eq!(answers.left, 0, "{name}: refused");
            continue;
        };
        assert_ne!(answers.left, 0, "{name}: refused in Swift");
        check_model(&name, &model, &mut answers);
        check_steps(&name, &model, steps, &mut answers);
        assert_eq!(answers.left, 0, "{name}: answers that no step asked for");
    }
    answers.swift.finish();
    assert_eq!(answers.narrow, NARROW_FACES.len());
}
