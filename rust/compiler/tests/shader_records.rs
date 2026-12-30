#![forbid(unsafe_code)]

use loom_compiler::shader::compile;
use loom_shader_program::{Binary, Expr, Function, Input, Intrinsic, Kind, Machine, Placement, Program, Quad, Sampler, Stmt, Type};

fn machine(source: &str, name: &str) -> Machine<8> {
    Machine::<8>::new(&compile(source, name).unwrap()).unwrap()
}

fn run_one(m: &mut Machine<8>, sampler: &mut Sampler<'_>) -> [f32; 4] {
    let out = m.run_with(1, sampler);
    [out[0][0], out[1][0], out[2][0], out[3][0]]
}

fn drawn(m: &mut Machine<8>, size: [f32; 2], width: usize, packed: &[f32], arguments: &[[f32; 4]], pixels: &mut [[f32; 4]]) {
    let placement = Placement { width, height: pixels.len() / width, size, time: 0., arguments, count: packed.len() / 20 };
    assert!(placement.draw_records(m, packed, pixels, &mut |_, _, _| [0.; 4], false));
}

const SAMPLES: &str = "LOOM_FILL(s) { return inputs.sample0(position); }";

#[test]
fn a_sampler_may_run_another_machine() {
    let (mut outer, mut inner) = (machine(SAMPLES, "s"), machine(SAMPLES, "s"));
    let color = run_one(&mut outer, &mut |_, _, _| run_one(&mut inner, &mut |_, _, _| [1., 2., 3., 4.]));
    assert_eq!(color, [1., 2., 3., 4.]);
}

#[test]
fn samplers_stay_separate_for_many_machines() {
    let mut machines: Vec<_> = (0..70).map(|_| machine(SAMPLES, "s")).collect();
    for (i, m) in machines.iter_mut().enumerate() {
        assert_eq!(run_one(m, &mut |_, _, _| [i as f32; 4]), [i as f32; 4]);
    }
}

#[test]
fn copies_of_a_machine_keep_their_own_registers() {
    let mut first = machine("LOOM_FILL(s) { return half4(position, u.time, u.args[0].x); }", "s");
    let mut other = first.clone();
    first.set_argument(0, [0.25, 0., 0., 0.]);
    let _ = first.run(1);
    assert_eq!(run_one(&mut other, &mut |_, _, _| [0.; 4]), [0.; 4]);
    assert_eq!(run_one(&mut first, &mut |_, _, _| [0.; 4])[3], 0.25);
}

#[test]
fn changing_a_copy_leaves_the_original_program_and_its_machines_alone() {
    let first = compile("LOOM_FILL(s) { return half4(1); }", "s").unwrap();
    let second = compile("LOOM_FILL(s) { return half4(2); }", "s").unwrap();
    let mut decoded = Program::from_value(&first.value().unwrap()).unwrap();
    assert_eq!(decoded, first);
    let mut original = Machine::<8>::new(&decoded).unwrap();
    decoded.functions = second.functions.clone();
    assert_eq!(decoded.metal_source("s").unwrap(), second.metal_source("s").unwrap());
    assert_eq!(Machine::<8>::new(&decoded).unwrap().run(1).map(|v| v[0]), [2.; 4]);
    assert_eq!(original.run(1).map(|v| v[0]), [1.; 4]);
    assert!(decoded.metal_source("invalid name").is_err());
    decoded.functions.clear();
    assert!(decoded.validate().is_err());
    assert!(decoded.wgsl_source().is_err());
}

#[test]
fn a_placement_runs_on_the_cpu() {
    let source = "LOOM_PLACE(dotsPlace) {
    float i = instance.index;
    float x = 4.0 + i * 8.0 + u.args[0].x;
    float4 look = i < 1.0 ? float4(1, 0, 0, 1) : float4(0, 0, 1, 1);
    return float4x4(float4(x, 4, 4, 0), look, float4(0), float4(i < 2.0 ? 1.0 : 0.0, 0, 0, 0));
}";
    let mut placer = machine(source, "dotsPlace");
    placer.set(Input::InstanceIndex, &[1.]);
    placer.set_argument(0, [2., 0., 0., 0.]);
    assert_eq!(placer.place().unwrap()[..4], [14., 4., 4., 0.]);
}

fn metal(source: &str, name: &str, arguments: &[[f32; 4]], expected: &[u8]) {
    let mut m = machine(source, name);
    m.set(Input::Size, &[32., 24.]);
    m.set(Input::Scale, &[1.]);
    for (i, &argument) in arguments.iter().enumerate() {
        m.set_argument(i, argument);
    }
    assert_eq!(expected.len(), 32 * 24 * 4);
    let mut worst = 0;
    for y in 0..24 {
        for x in 0..32 {
            m.set(Input::Position, &[x as f32 + 0.5, y as f32 + 0.5]);
            let color = m.run(1);
            for c in 0..4 {
                let cpu = (color[c][0].clamp(0., 1.) * 255.).round() as i32;
                worst = worst.max((cpu - i32::from(expected[(y * 32 + x) * 4 + c])).abs());
            }
        }
    }
    assert!(worst <= 3, "{name} is off by {worst}");
}

#[test]
fn the_cpu_evaluator_matches_the_pictures_of_metal() {
    let waves = "static float wave(float x, float k) { return 0.5 + 0.5 * sin(x * k); }
LOOM_FILL(parityWaves) {
    float2 p = position / u.size;
    float3 c = float3(wave(p.x, 9), wave(p.y, 5), wave(p.x + p.y, 3));
    for (int i = 0; i < 3; i++) { c = mix(c, c.yzx, 0.25); }
    float a = smoothstep(0.1, 0.9, p.y);
    return half4(half3(c * a), half(a));
}";
    let gradient = "LOOM_FILL(parityGradient) {
    float4 from = loom_color(u.args[0]);
    float4 to = loom_color(u.args[1]);
    float angle = u.args[2].x * 0.0174533;
    float2 p = position / u.size - 0.5;
    float t = clamp(p.x * cos(angle) - p.y * sin(angle) + 0.5, 0.0, 1.0);
    return half4(mix(from, to, t));
}";
    metal(waves, "parityWaves", &[], include_bytes!("fixtures/metal_waves.rgba"));
    let colors = [[0.2, 0.4, 0.9, 1.], [1., 0.3, 0.1, 0.8], [30., 0., 0., 0.]];
    metal(gradient, "parityGradient", &colors, include_bytes!("fixtures/metal_gradient.rgba"));
}

#[test]
fn packed_instances_use_their_cell_and_blend_in_order() {
    let mut m = machine("LOOM_INSTANCE(s) { return half4(instance.cellUV, instance.index, 0.5); }", "s");
    let quad: [f32; 20] = [1.0, 0.5, 2.0, 1.0, 1.0, 0.0, 1.0, 0.0, 0.25, 0.0, 0.5, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let mut pixels = [[0.0_f32; 4]; 2];
    drawn(&mut m, [2., 1.], 2, &[quad, quad].concat(), &[], &mut pixels);
    assert_eq!(pixels, [[0.5625, 0.75, 1.0, 0.75], [0.9375, 0.75, 1.0, 0.75]]);
}

#[test]
fn a_packed_instance_blends_over_the_picture_and_leaves_its_neighbour_alone() {
    let mut m = machine("LOOM_INSTANCE(s) { return half4(0.5, 0, 0, 0.5); }", "s");
    let quad: [f32; 20] = [0.5, 0.5, 1.0, 1.0, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let mut pixels = [[0.0, 0.0, 1.0, 1.0]; 2];
    drawn(&mut m, [2., 1.], 2, &quad, &[], &mut pixels);
    assert_eq!(pixels, [[0.5, 0.0, 0.5, 1.0], [0.0, 0.0, 1.0, 1.0]]);
}

#[test]
fn every_pixel_of_a_record_draw_matches_the_plain_algorithm() {
    let (width, height, size) = (45, 34, [30.0_f32, 17.0]);
    let scale = [1.5_f32, 2.0];
    let side = [6_usize, 5];
    let bgra: Vec<u8> = (0..side[0] * side[1] * 4).map(|i| (i * 73 % 256) as u8).collect();
    let source = "LOOM_INSTANCE(mixed) {
        if (instance.uv.x > 0.8) { return half4(instance.args); }
        return inputs.sample0(instance.cellUV) * half(instance.opacity * position.x / 20) + half4(instance.uv.y, instance.index, instance.cell, 0.2) * 0.1;
    }";
    let program = compile(source, "mixed").unwrap();
    for linear in [true, false] {
        let texel = |x: f32, y: f32| -> [f32; 4] {
            let column = (x as isize).max(0).min(side[0] as isize - 1) as usize;
            let row = (y as isize).max(0).min(side[1] as isize - 1) as usize;
            let i = (row * side[0] + column) * 4;
            [bgra[i + 2], bgra[i + 1], bgra[i], bgra[i + 3]].map(|v| f32::from(v) / 255.)
        };
        let sample = |uv: [f32; 2]| -> [f32; 4] {
            let x = [uv[0].clamp(0., 1.) * side[0] as f32, uv[1].clamp(0., 1.) * side[1] as f32];
            if !linear {
                return texel(x[0], x[1]);
            }
            let from = [(x[0] - 0.5).floor(), (x[1] - 0.5).floor()];
            let part = [x[0] - 0.5 - from[0], x[1] - 0.5 - from[1]];
            let (a, b) = (texel(from[0], from[1]), texel(from[0] + 1., from[1]));
            let (c, d) = (texel(from[0], from[1] + 1.), texel(from[0] + 1., from[1] + 1.));
            std::array::from_fn(|k| {
                let above = a[k] * (1. - part[0]) + b[k] * part[0];
                let below = c[k] * (1. - part[0]) + d[k] * part[0];
                above * (1. - part[1]) + below * part[1]
            })
        };
        for (shaded, tint) in [(true, 0.0_f32), (false, 0.0), (false, 0.5)] {
            let mut single = Machine::<8>::new(&program).unwrap();
            let mut packed = Vec::new();
            let mut plain = vec![[0.0_f32; 4]; width * height];
            for i in 0..9 {
                let n = i as f32;
                let center = [n * 3. + 1., 14. - n];
                let extent = [4. + n, if i == 4 { -6. } else { 9.25 }];
                let (angle, opacity) = (n * 0.7, 1. - n / 12.);
                let cell_rect = [(i % 2) as f32 * 0.5, 0.0, 0.5, 1.0];
                let args = [if i == 5 { f32::NAN } else { 2. }, 0.5, -1., 0.75];
                packed.extend([center[0], center[1], extent[0], extent[1], 1., angle, opacity, n]);
                packed.extend(cell_rect.iter().chain(&args).chain(&[0.0_f32; 4]));
                let (s, c) = (angle.sin(), angle.cos());
                for y in 0..height {
                    for x in 0..width {
                        let point = [(x as f32 + 0.5) / scale[0], (y as f32 + 0.5) / scale[1]];
                        let d = [point[0] - center[0], point[1] - center[1]];
                        let uv = [(d[0] * c + d[1] * s) / extent[0] + 0.5, (d[1] * c - d[0] * s) / extent[1] + 0.5];
                        if !(uv[0] >= 0. && uv[0] < 1. && uv[1] >= 0. && uv[1] < 1.) {
                            continue;
                        }
                        let cell = [cell_rect[0] + uv[0] * cell_rect[2], cell_rect[1] + uv[1] * cell_rect[3]];
                        let mut v = if tint > 0. {
                            let ink = sample(cell)[3];
                            [tint, 0.5 * tint, 0.25 * tint, tint].map(|channel| channel * ink * opacity)
                        } else {
                            sample(cell).map(|channel| channel * opacity)
                        };
                        if shaded {
                            single.set(Input::Position, &point);
                            single.set(Input::InstanceUv, &uv);
                            single.set(Input::InstanceCellUv, &cell);
                            single.set(Input::InstanceOpacity, &[opacity]);
                            single.set(Input::InstanceIndex, &[n]);
                            single.set(Input::InstanceCell, &[n]);
                            single.set(Input::InstanceArgs, &args);
                            let out = single.run_with(1, &mut |_, uv, _| sample(uv));
                            v = std::array::from_fn(|k| out[k][0]);
                        }
                        if v[0].is_nan() {
                            continue;
                        }
                        let v = v.map(|channel| channel.clamp(0., 1.));
                        let under = &mut plain[y * width + x];
                        *under = std::array::from_fn(|k| (v[k] + under[k] * (1. - v[3])).clamp(0., 1.));
                    }
                }
            }
            assert!(plain.iter().filter(|pixel| pixel[3] > 0.).count() > 300);
            let mut painted = vec![[0.0_f32; 4]; width * height];
            let quads = (0..packed.len() / 20).filter_map(|i| Quad::record(&packed, i, true));
            if shaded {
                let placement = Placement { width, height, size, time: 0., arguments: &[[1., 0.5, 0.25, tint]], count: packed.len() / 20 };
                let mut fragment = Machine::<8>::new(&program).unwrap();
                assert!(placement.draw_records(&mut fragment, &packed, &mut painted, &mut |_, uv, _| sample(uv), true));
            } else {
                assert!(Quad::textured(quads, width, size, [1., 0.5, 0.25, tint], &mut painted, sample));
            }
            assert_eq!(painted, plain, "shader {shaded}, linear {linear}, tint {tint}");
        }
    }
}

fn material() -> Program {
    let call = |k, x| Expr::Intrinsic(k, vec![x]);
    let op = |k, a, b| Expr::Binary(k, Box::new(a), Box::new(b));
    let part = |i, k| Expr::Swizzle(Box::new(Expr::Input(i)), vec![k]);
    let x = part(Input::SurfaceWorld, 0);
    let sum = op(Binary::Add, Expr::Local(0), call(Intrinsic::Sin, op(Binary::Multiply, x.clone(), Expr::Local(0))));
    let far = op(Binary::Greater, Expr::Local(0), part(Input::SurfaceNormal, 1));
    let color = [
        Expr::Local(0),
        call(Intrinsic::Fract, x.clone()),
        op(Binary::Divide, Expr::Input(Input::Time), part(Input::SurfaceColor, 3)),
        Expr::Swizzle(Box::new(Expr::Argument(Box::new(Expr::Int(3)))), vec![2]),
    ];
    let body = vec![
        Stmt::Assign(0, vec![], part(Input::SurfaceScreen, 1)),
        Stmt::Loop {
            slot: 1,
            start: 0,
            count: 6,
            step: 1,
            body: vec![Stmt::Branch(far, vec![Stmt::Exit], vec![]), Stmt::Assign(0, vec![], sum)],
        },
        Stmt::Branch(
            op(Binary::Less, x.clone(), Expr::Float(-2.)),
            vec![Stmt::Result(Some(Expr::Construct(Type::FLOAT4, vec![call(Intrinsic::Floor, x)])))],
            vec![],
        ),
        Stmt::Result(Some(Expr::Construct(Type::FLOAT4, color.into()))),
    ];
    Program {
        kind: Kind::Material,
        globals: vec![],
        global_values: vec![],
        functions: vec![Function { parameters: 0, locals: vec![Type::FLOAT, Type::INT], returns: Type::FLOAT4, body }],
    }
}

#[test]
fn four_points_of_a_material_get_the_colors_of_single_points() {
    let program = material();
    let mut single = Machine::<1>::new(&program).unwrap();
    let mut four = Machine::<4>::without_steps(&program).unwrap();
    assert_eq!(four.register_bytes(), 4 * single.register_bytes());
    let mut slots = vec![[0f32; 4]; 8 + Input::ALL.len() * 4];
    let mut seed = 7u32;
    let mut hits = [0; 3];
    for round in 0..2000 {
        for v in slots.as_flattened_mut() {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *v = (seed >> 8) as f32 / 1_048_576. - 8.;
        }
        let mask = round % 15 + 1;
        for (i, &input) in Input::ALL.iter().enumerate() {
            four.set_lanes(input, &slots[8 + 4 * i..][..input.ty().components().min(4)]);
        }
        (0..8).for_each(|i| four.set_argument(i, slots[i]));
        let out = four.run(mask);
        for lane in (0..4).filter(|lane| mask >> lane & 1 != 0) {
            for (i, &input) in Input::ALL.iter().enumerate() {
                let rows = &slots[8 + 4 * i..][..input.ty().components().min(4)];
                let values: Vec<_> = rows.iter().map(|row| [row[lane]]).collect();
                single.set_lanes(input, &values);
            }
            (0..8).for_each(|i| single.set_argument(i, slots[i]));
            let expected = single.run(1).map(|v| v[0].to_bits());
            assert_eq!(expected, std::array::from_fn(|k| out[k][lane].to_bits()), "{round} {lane}");
            let place = 8 + 4 * Input::SurfaceWorld as usize;
            hits[if slots[place][lane] < -2. { 0 } else { 1 + usize::from(out[0][lane] > 1.) }] += 1;
        }
    }
    assert!(hits.iter().all(|&n| n > 300), "{hits:?}");
}
