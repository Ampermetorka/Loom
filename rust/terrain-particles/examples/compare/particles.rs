use super::{CompareRng, CompareWriter};
use loom_terrain_particles::particles::{
    Batch, Bounds, Card, Frame, Heights, ParticleState, Spec, System, pack_glyphs, step,
};
use std::io::{self, Write};

const CENTRE: [f32; 3] = [0.0, 7.0, 0.0];
const WIND: [f32; 3] = [1.25, 0.0, -0.5];
const GRID_CENTER: [f32; 2] = [0.375, -0.625];
const TIMES: [f64; 6] = [0.0, 37.25, 4095.999, 4096.0, 4096.001, -4096.125];

pub(super) fn write(
    writer: &mut CompareWriter<impl Write>,
    rng: &mut CompareRng,
) -> io::Result<()> {
    let flat = heights(writer, false)?;
    let relief = heights(writer, true)?;
    let mut specs = [falling(), wrapped(), still()];
    for (index, spec) in specs.iter().enumerate() {
        let name = format!("prepared-{index}");
        let bounds = spec.bounds(CENTRE, WIND).map_err(io::Error::other)?;
        writer.floats(&format!("{name}.bounds.lo"), bounds.lo)?;
        writer.floats(&format!("{name}.bounds.hi"), bounds.hi)?;
        writer.words(&format!("{name}.glyphs"), pack_glyphs(spec.glyphs))?;
        writer.words(
            &format!("{name}.splash-glyphs"),
            pack_glyphs(spec.splash_glyphs),
        )?;
    }
    write_case(writer, "empty", &[], None, 0.0, 20_000)?;
    write_case(writer, "no-grid", &specs, None, TIMES[1], 20_000)?;
    write_case(writer, "flat", &specs, Some(&flat), TIMES[1], 20_000)?;
    for (index, time) in TIMES.into_iter().enumerate() {
        write_case(
            writer,
            &format!("relief-{index}"),
            &specs,
            Some(&relief),
            time,
            20_000,
        )?;
    }
    write_case(writer, "budget", &specs, Some(&relief), TIMES[1], 70)?;
    specs[0].count = 12_345;
    specs[1].count = 10_000;
    write_case(writer, "limit", &specs, Some(&flat), 4133.25, 20_000)?;

    for trial in 0..12 {
        let specs = std::array::from_fn::<_, 3, _>(|_| random_spec(rng));
        let time = f64::from(rng.unit_f32()) * 14000.0 - 4096.0;
        let height_map = [None, Some(&flat), Some(&relief)][trial % 3];
        write_case(
            writer,
            &format!("random-{trial}"),
            &specs,
            height_map,
            time,
            20_000,
        )?;
    }
    write_grid_edges(writer)?;
    write_age_edges(writer, &flat)
}

fn write_grid_edges(writer: &mut CompareWriter<impl Write>) -> io::Result<()> {
    let far = 24.0_f32;
    let inside = far.next_down();
    let obstacles = [
        ([-6.0, 0.0, 0.0], [-5.0, 2.0, 1.0]),
        ([f32::NAN, 0.0, 0.0], [1.0, 9.0, 1.0]),
        ([1.0, 0.0, 0.0], [0.0, 9.0, 1.0]),
        ([5.0, 0.0, 0.0], [6.0, 3.0, 1.0]),
        ([inside, 0.0, -4.0], [far, 2.0, -3.0]),
        ([inside.next_down(), 0.0, -1.0], [far, 3.0, 0.0]),
        ([4.0, 0.0, inside], [5.0, 4.0, far]),
        ([7.0, 0.0, inside.next_down()], [8.0, 5.0, far]),
        ([-25.0, 0.0, 2.0], [-far, 6.0, 3.0]),
        ([-25.0, 0.0, 5.0], [(-far).next_up(), 7.0, 6.0]),
        ([0.75, 0.0, 0.25], [0.25, 9.0, 0.75]),
    ]
    .map(|(lo, hi)| Bounds { lo, hi });
    let mut heights = Heights::default();
    heights
        .rebuild([0.0; 2], 1.0, |_, _| None, obstacles)
        .map_err(io::Error::other)?;
    writer.floats("grid-edges.origin", heights.grid().origin)?;
    writer.floats("grid-edges.cell", [heights.grid().cell])?;
    writer.floats("grid-edges.samples", heights.samples().iter().copied())?;
    let probes = [
        [inside, -3.5],
        [inside, -0.5],
        [4.5, inside],
        [7.5, inside],
        [-far, 2.5],
        [-far, 5.5],
        [0.5, 0.5],
    ];
    let sampled = probes
        .into_iter()
        .map(|[x, z]| heights.height(x, z))
        .collect::<Result<Vec<_>, _>>()
        .map_err(io::Error::other)?;
    writer.floats("grid-edges.sampled", sampled)
}

fn write_age_edges(writer: &mut CompareWriter<impl Write>, flat: &Heights) -> io::Result<()> {
    let life = 1.0_f32;
    let mut spec = Spec {
        count: 1,
        seed: 0,
        area: [0.1; 3],
        life: [life; 2],
        cycle: [2.0; 2],
        ..Spec::default()
    };
    let phase_offset = 9_182_653.0 / 8_388_608.0;
    for (name, age) in [
        ("age-before-life-end", life.next_down()),
        ("age-at-life-end", life),
        ("age-after-life-end", life.next_up()),
    ] {
        write_case(
            writer,
            name,
            &[spec],
            None,
            f64::from(age) - phase_offset,
            1,
        )?;
    }
    spec.collide = true;
    spec.velocity_low = [0.0, -8.0, 0.0];
    spec.velocity_high = spec.velocity_low;
    spec.splash_glyphs = b".";
    spec.splash_count = 1;
    spec.splash_life = 0.125;
    let landing = 0.875_f32;
    for (name, age) in [
        ("age-before-landing", landing.next_down()),
        ("age-at-landing", landing),
        ("age-after-landing", landing.next_up()),
        ("age-at-splash-end", life),
        ("age-after-splash-end", life.next_up()),
    ] {
        write_case(
            writer,
            name,
            &[spec],
            Some(flat),
            f64::from(age) - phase_offset,
            1,
        )?;
    }
    Ok(())
}

fn heights(writer: &mut CompareWriter<impl Write>, relief: bool) -> io::Result<Heights> {
    let name = if relief { "grid-relief" } else { "grid-flat" };
    let obstacles = [
        Bounds {
            lo: [-6.0, -0.5, -12.0],
            hi: [-2.0, 2.5, 6.0],
        },
        Bounds {
            lo: [-3.0, 0.5, -3.0],
            hi: [1.5, 3.75, 4.0],
        },
        Bounds {
            lo: [2.0, -3.0, 0.0],
            hi: [12.0, 1.125, 6.0],
        },
        Bounds {
            lo: [-30.0, -1.0, 10.0],
            hi: [-15.0, 1.75, 24.0],
        },
        Bounds {
            lo: [-1.0, 6.0, 0.0],
            hi: [10.0, 9.0, 11.0],
        },
        Bounds {
            lo: [-1.0, 0.0, 1.0],
            hi: [3.0, 30.0, 4.0],
        },
        Bounds {
            lo: [28.0, -1.0, 10.0],
            hi: [30.0, 5.0, 14.0],
        },
    ];
    let obstacles = if relief { obstacles.as_slice() } else { &[] };
    let mut heights = Heights::default();
    let update = [
        (0.0, GRID_CENTER, 18.0),
        (0.125, GRID_CENTER, 18.0),
        (0.25, GRID_CENTER, 18.0),
        (0.2501, GRID_CENTER, 18.0),
        (0.255, [1.875, -0.625], 18.0),
        (0.255, [2.0, -0.625], 18.0),
        (0.125, [2.0, -0.625], 18.0),
        (0.125, [2.0, -0.625], 19.0),
        (0.125, GRID_CENTER, 18.0),
    ];
    for (index, (time, center, extent)) in update.into_iter().enumerate() {
        let updated = heights
            .update(
                center,
                extent,
                time,
                |x, z| {
                    (relief && (-16.0..=16.0).contains(&x) && (-16.0..=16.0).contains(&z))
                        .then_some(1.5 + x * 0.0625 + z * 0.03125)
                },
                obstacles.iter().copied(),
            )
            .map_err(io::Error::other)?;
        writer.word(&format!("{name}.update-{index}"), u32::from(updated))?;
    }
    writer.floats(&format!("{name}.origin"), heights.grid().origin)?;
    writer.floats(&format!("{name}.cell"), [heights.grid().cell])?;
    writer.floats(
        &format!("{name}.samples"),
        heights.samples().iter().copied(),
    )?;
    let samples = [
        [-100.0, 100.0],
        [-4.0, -10.0],
        [-2.0, 0.0],
        [5.0, 3.0],
        [-1.0, -20.0],
        [-24.0, 20.0],
    ];
    let sampled = samples
        .map(|[x, z]| heights.height(x, z))
        .into_iter()
        .collect::<Result<Vec<_>, _>>()
        .map_err(io::Error::other)?;
    writer.floats(&format!("{name}.sampled"), sampled)?;
    Ok(heights)
}

fn write_case(
    writer: &mut CompareWriter<impl Write>,
    name: &str,
    specs: &[Spec<'_>],
    heights: Option<&Heights>,
    time: f64,
    budget: usize,
) -> io::Result<()> {
    let systems = specs
        .iter()
        .map(|spec| System::prepare(spec, CENTRE, WIND, heights.map(Heights::grid)))
        .collect::<Result<Vec<_>, _>>()
        .map_err(io::Error::other)?;
    let frame = Frame {
        time,
        budget,
        eye: [0.0, 9.0, 18.0],
        ..Frame::default()
    };
    let samples = heights.map(|heights| heights.samples().as_slice());
    let batch = Batch::new(&systems, &frame, samples).map_err(io::Error::other)?;
    let states = (0..batch.len())
        .map(|index| batch.state(index))
        .collect::<Result<Vec<_>, _>>()
        .map_err(io::Error::other)?;
    let mut cards = Vec::new();
    step(&systems, &frame, samples, &mut cards).map_err(io::Error::other)?;

    writer.word(&format!("{name}.count"), states.len() as u32)?;
    writer.words(
        &format!("{name}.hash"),
        states.iter().map(|state| state.hash),
    )?;
    for (field, component) in [
        (
            "life",
            (|state: &ParticleState| state.life) as fn(&ParticleState) -> f32,
        ),
        ("age", |state: &ParticleState| state.age),
        ("phase", |state: &ParticleState| state.phase),
        ("landing", |state: &ParticleState| {
            state.landing.unwrap_or(-1.0)
        }),
    ] {
        writer.floats(&format!("{name}.{field}"), states.iter().map(component))?;
    }
    for (field, component) in [
        (
            "start",
            (|state: &ParticleState| state.start) as fn(&ParticleState) -> [f32; 3],
        ),
        ("velocity", |state: &ParticleState| state.velocity),
        ("position-at-age", |state: &ParticleState| {
            state.position_at_age
        }),
        ("velocity-at-age", |state: &ParticleState| {
            state.velocity_at_age
        }),
    ] {
        write_vectors(writer, &format!("{name}.{field}"), &states, component)?;
    }
    writer.word(&format!("{name}.cards.count"), cards.len() as u32)?;
    for (field, component) in [
        (
            "centre",
            (|card: &Card| card.centre) as fn(&Card) -> [f32; 3],
        ),
        ("across", |card: &Card| card.across),
        ("along", |card: &Card| card.along),
        ("color", |card: &Card| card.color),
    ] {
        write_vectors(writer, &format!("{name}.cards.{field}"), &cards, component)?;
    }
    writer.words(
        &format!("{name}.cards.code"),
        cards.iter().map(|card| u32::from(card.code)),
    )?;
    writer.words(
        &format!("{name}.cards.narrow"),
        cards.iter().map(|card| u32::from(card.is_narrow)),
    )?;
    writer.words(
        &format!("{name}.cards.lit"),
        cards.iter().map(|card| u32::from(card.is_lit)),
    )
}

fn write_vectors<T>(
    writer: &mut CompareWriter<impl Write>,
    field: &str,
    values: &[T],
    component: fn(&T) -> [f32; 3],
) -> io::Result<()> {
    for (axis, coordinate) in ["x", "y", "z"].into_iter().enumerate() {
        writer.floats(
            &format!("{field}.{coordinate}"),
            values.iter().map(|value| component(value)[axis]),
        )?;
    }
    Ok(())
}

fn falling() -> Spec<'static> {
    Spec {
        count: 61,
        seed: 0x5326_a80d,
        area: [24.0, 4.0, 24.0],
        velocity_low: [-1.0, -8.0, -0.75],
        velocity_high: [1.0, -4.0, 0.75],
        gravity: [0.0, -9.81, 0.0],
        wind: 0.6,
        drag: 0.35,
        wander: 0.2,
        life: [1.75, 2.5],
        cycle: [2.5, 3.25],
        size: [0.08, 0.03],
        stretch: 0.12,
        color_start: 0xfff0_d7b0,
        color_end: 0xffae_8050,
        glyphs: b"|!i",
        spin: [-0.2, 0.2],
        far_fade: 0.7,
        collide: true,
        bounce: 0.25,
        splash_glyphs: b".,'",
        splash_count: 3,
        splash_size: 0.09,
        splash_life: 0.35,
        ..Spec::default()
    }
}

fn wrapped() -> Spec<'static> {
    Spec {
        count: 37,
        seed: 0xffff_fffe,
        follow_camera: true,
        area: [5.0, 2.0, 9.0],
        velocity_low: [-20.0, -20.0, -11.0],
        velocity_high: [15.0, -11.0, 3.0],
        gravity: [4.0, -13.0, 2.0],
        drag: 0.001,
        life: [0.02, 0.75],
        cycle: [0.5, 1.5],
        size: [0.2, 0.0],
        color_start: 0x0052_e5f9,
        color_end: 0xffe6_0e15,
        glyphs: b"abcdefghijklmnopqrs",
        spin: [-5.0, 4.0],
        far_fade: 1.0,
        collide: true,
        splash_glyphs: b"xyz",
        splash_count: 1,
        lit: false,
        ..Spec::default()
    }
}

fn still() -> Spec<'static> {
    Spec {
        count: 9,
        seed: 0,
        area: [0.1; 3],
        glyphs: b"",
        cycle: [0.0; 2],
        stretch: 1.0,
        ..Spec::default()
    }
}

fn random_spec(rng: &mut CompareRng) -> Spec<'static> {
    let seed = rng.next_u32();
    let count = 11 + (rng.next_u32() % 41) as usize;
    let flags = rng.next_u32();
    let area = std::array::from_fn(|_| 0.1 + rng.unit_f32() * 14.0);
    let vx = rng.unit_f32() * 6.0;
    let vy = rng.unit_f32() * 4.0;
    let vz = rng.unit_f32() * 4.0;
    let drag = rng.unit_f32() * 1.75;
    let wander = rng.unit_f32();
    let wind = rng.unit_f32();
    let life = 0.5 + rng.unit_f32() * 1.5;
    let stretch = rng.unit_f32();
    let bounce = rng.unit_f32();
    let far_fade = rng.unit_f32();
    let color_start = rng.next_u32();
    let color_end = rng.next_u32();
    Spec {
        count,
        seed,
        follow_camera: flags & 1 != 0,
        lit: flags & 2 != 0,
        collide: flags & 4 != 0,
        splash_count: (flags >> 3 & 3) as usize,
        area,
        velocity_low: [-vx, -8.0 - vy, -vz],
        velocity_high: [vx, -8.0 + vy, vz],
        gravity: [-3.5, -9.0, 1.5],
        drag,
        wander,
        wind,
        life: [life, life + 0.7],
        cycle: [life + 0.1, life + 1.4],
        spin: [-0.75, 0.6],
        stretch,
        bounce,
        far_fade,
        color_start,
        color_end,
        splash_glyphs: b".+",
        ..Spec::default()
    }
}
