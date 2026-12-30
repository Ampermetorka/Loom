#![forbid(unsafe_code)]

use loom_terrain_particles::Error;
use loom_terrain_particles::particles::{Batch, Bounds, Card, Frame, Heights, Spec, System};
use loom_terrain_particles::terrain::{CHUNK_SIDE, ColorStop, Grid, GridParams, Noise};
use loom_terrain_particles::tiles::{
    SMOOTH_WORD_COUNT, TileEntry, TileScratch, append_smooth_page,
};
use std::env;
use std::hint::black_box;
use std::process::ExitCode;
use std::thread;
use std::time::Instant;

const PAGE_SIZE: usize = 16;
const CELL: f32 = 0.75;
const NOISE: Noise = Noise {
    seed: 93,
    amplitude: 28.0,
    scale: 37.0,
    octaves: 5,
};
const STOPS: [ColorStop; 5] = [
    ColorStop {
        height: 2.0,
        color: 0xff56_4c34,
    },
    ColorStop {
        height: 8.0,
        color: 0xff51_9379,
    },
    ColorStop {
        height: 14.0,
        color: 0xff38_6945,
    },
    ColorStop {
        height: 20.0,
        color: 0xff6a_7078,
    },
    ColorStop {
        height: 26.0,
        color: 0xffd6_e3e5,
    },
];
const OBSTACLES: [Bounds; 3] = [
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
];

struct Checksum(u64);

impl Checksum {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn words(&mut self, words: impl IntoIterator<Item = u32>) {
        for word in words {
            self.0 = (self.0 ^ u64::from(word)).wrapping_mul(0x0100_0000_01b3);
        }
    }

    fn floats(&mut self, floats: impl IntoIterator<Item = f32>) {
        self.words(floats.into_iter().map(f32::to_bits));
    }
}

fn run_jobs<T: Send>(
    mut jobs: impl ExactSizeIterator<Item = T>,
    run: impl Fn(T) -> Result<(), Error> + Sync,
) -> Result<(), Error> {
    let Some(first) = jobs.next() else {
        return Ok(());
    };
    if jobs.len() == 0 {
        return run(first);
    }
    let mut results = [Ok(()); 3];
    thread::scope(|scope| {
        for (job, result) in jobs.zip(&mut results) {
            let run = &run;
            scope.spawn(move || *result = run(job));
        }
        run(first)
    })?;
    results.into_iter().collect()
}

struct Page {
    words: Vec<u32>,
    tiles: Vec<TileEntry>,
}

struct TerrainOutput {
    heights: Vec<f32>,
    pages: Vec<Page>,
    scratch: Vec<TileScratch>,
}

impl TerrainOutput {
    fn new(size: usize, threads: usize) -> Self {
        let chunks = size.div_ceil(CHUNK_SIDE).pow(2);
        let pages: Vec<_> = (0..chunks)
            .step_by(PAGE_SIZE)
            .map(|start| {
                let tiles = (chunks - start).min(PAGE_SIZE);
                Page {
                    words: Vec::with_capacity(tiles * SMOOTH_WORD_COUNT),
                    tiles: Vec::with_capacity(tiles),
                }
            })
            .collect();
        let scratch = (0..threads.min(pages.len()))
            .map(|_| TileScratch::default())
            .collect();
        Self {
            heights: vec![0.0; (size + 1).pow(2)],
            pages,
            scratch,
        }
    }

    fn build(&mut self, size: usize) -> Result<(), Error> {
        NOISE.heights(size, size, CELL, &mut self.heights)?;
        let params = GridParams {
            width: size,
            depth: size,
            cell: CELL,
            step: 0.5,
            blocks: false,
            stops: &STOPS,
            steep: Some(0xff60_6b79),
        };
        let grid = Grid::new(params, &self.heights)?;
        let pages_per_lane = self.pages_per_lane();
        let jobs = self.pages.chunks_mut(pages_per_lane).zip(&mut self.scratch);
        run_jobs(jobs.enumerate(), |(lane, (pages, scratch))| {
            let start = lane * pages_per_lane * PAGE_SIZE;
            for (index, page) in pages.iter_mut().enumerate() {
                let start = start + index * PAGE_SIZE;
                page.words.clear();
                page.tiles.clear();
                append_smooth_page(
                    &grid,
                    start..(start + PAGE_SIZE).min(grid.chunk_count()),
                    scratch,
                    &mut page.words,
                    &mut page.tiles,
                )?;
            }
            Ok(())
        })
    }

    fn pages_per_lane(&self) -> usize {
        self.pages.len().div_ceil(self.scratch.len())
    }

    fn summarize(&self) -> String {
        let mut checksum = Checksum::new();
        let (mut count, mut words, mut triangles) = (0, 0, 0);
        checksum.floats(self.heights.iter().copied());
        for page in &self.pages {
            words += page.words.len();
            checksum.words(page.words.iter().copied());
            for tile in &page.tiles {
                count += 1;
                triangles += tile.triangles;
                checksum.floats(tile.lo);
                checksum.floats(tile.hi);
                checksum.words([tile.triangles as u32, tile.offset]);
            }
        }
        let heights = self.heights.len();
        let bytes = 4 * (heights + words + count * 8);
        format!(
            r#"{{"count":{count},"payload_bytes":{bytes},"checksum":"{:016x}","height_samples":{heights},"packed_words":{words},"triangles":{triangles}}}"#,
            checksum.0
        )
    }
}

fn particle_system(count: usize, heights: Option<&Heights>) -> Result<System, Error> {
    let spec = Spec {
        count,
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
        collide: heights.is_some(),
        bounce: 0.25,
        splash_glyphs: b".,'",
        splash_count: 3,
        splash_size: 0.09,
        splash_life: 0.35,
        ..Spec::default()
    };
    System::prepare(
        &spec,
        [0.0, 7.0, 0.0],
        [1.25, 0.0, -0.5],
        heights.map(Heights::grid),
    )
}

fn step_particles(
    batch: &Batch<'_>,
    cards: &mut Vec<Card>,
    lanes: &mut [Vec<Card>],
) -> Result<(), Error> {
    if lanes.is_empty() {
        return batch.step_range(0..batch.len(), cards);
    }
    let lane_size = batch.len().div_ceil(lanes.len());
    run_jobs(lanes.iter_mut().enumerate(), |(lane, output)| {
        let start = lane * lane_size;
        batch.step_range(start..(start + lane_size).min(batch.len()), output)
    })?;
    cards.clear();
    for lane in lanes {
        cards.extend_from_slice(lane);
    }
    Ok(())
}

fn summarize_particles(cards: &[Card]) -> String {
    let mut checksum = Checksum::new();
    let mut splashes = 0;
    for card in cards {
        checksum.floats(card.centre);
        checksum.floats(card.across);
        checksum.floats(card.along);
        checksum.floats(card.color);
        checksum.words([u32::from(card.code), u32::from(card.is_narrow)]);
        splashes += usize::from(b".,'".contains(&card.code));
    }
    let count = cards.len();
    let bytes = count * (12 * 4 + 2);
    format!(
        r#"{{"count":{count},"payload_bytes":{bytes},"checksum":"{:016x}","splash_cards":{splashes}}}"#,
        checksum.0
    )
}

fn measure(
    warmup: usize,
    samples: usize,
    mut run: impl FnMut() -> Result<(), Error>,
) -> Result<Vec<u128>, Error> {
    let mut times = Vec::with_capacity(samples);
    for index in 0..warmup + samples {
        let start = Instant::now();
        run()?;
        let elapsed = start.elapsed().as_nanos();
        if index >= warmup {
            times.push(elapsed);
        }
    }
    Ok(times)
}

fn peak_rss() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

fn benchmark(
    workload: &str,
    threads: usize,
    small: bool,
    warmup: usize,
    samples: usize,
) -> Result<(Vec<u128>, String, usize), Error> {
    if matches!(workload, "terrain" | "terrain-parallel") {
        let size = if small { CHUNK_SIDE } else { 512 };
        let mut output = TerrainOutput::new(size, threads);
        let times = measure(warmup, samples, || {
            output.build(black_box(size))?;
            black_box(&output);
            Ok(())
        })?;
        let threads = output.pages.len().div_ceil(output.pages_per_lane());
        return Ok((times, output.summarize(), threads));
    }
    let count: usize = if small { 128 } else { 20_000 };
    let collide = matches!(workload, "particles-collision" | "particles-obstacles");
    let mut heights = None;
    if collide {
        let obstacles: &[Bounds] = if workload == "particles-obstacles" {
            &OBSTACLES
        } else {
            &[]
        };
        let mut ground = Heights::default();
        ground.rebuild([0.0; 2], CELL, |_, _| None, obstacles.iter().copied())?;
        heights = Some(ground);
    }
    let systems = [particle_system(count, heights.as_ref())?];
    let frame = Frame {
        time: 4096.0 + 37.25,
        eye: [0.0, 9.0, 18.0],
        ..Frame::default()
    };
    let height_samples = heights.as_ref().map(|ground| ground.samples().as_slice());
    let cards_per_particle = if collide { 4 } else { 1 };
    let mut cards = Vec::with_capacity(count * cards_per_particle);
    let mut lanes: Vec<_> = (0..threads)
        .filter(|_| threads > 1)
        .map(|_| Vec::with_capacity(count.div_ceil(threads) * cards_per_particle))
        .collect();
    let times = measure(warmup, samples, || {
        let batch = Batch::new(
            black_box(systems.as_slice()),
            black_box(&frame),
            black_box(height_samples),
        )?;
        step_particles(&batch, &mut cards, &mut lanes)?;
        black_box(&cards);
        Ok(())
    })?;
    Ok((times, summarize_particles(&cards), lanes.len().max(1)))
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    let [workload, warmup, samples] = args.as_slice() else {
        return usage();
    };
    let threads = match env::var("LOOM_BENCH_THREADS").as_deref() {
        Err(env::VarError::NotPresent) if workload == "terrain-parallel" => 4,
        Err(env::VarError::NotPresent) | Ok("1") => 1,
        Ok("2") => 2,
        Ok("4") => 4,
        _ => return usage(),
    };
    let (Ok(warmup @ 0..=1000), Ok(samples @ 1..=10_000)) = (warmup.parse(), samples.parse())
    else {
        return usage();
    };
    if !matches!(
        workload.as_str(),
        "terrain"
            | "terrain-parallel"
            | "particles-collision"
            | "particles-control"
            | "particles-obstacles"
    ) {
        return usage();
    }

    let small = env::var("LOOM_BENCH_SMALL").as_deref() == Ok("1");
    match benchmark(workload, threads, small, warmup, samples) {
        Ok((times, result, threads)) => {
            let rss = peak_rss().map_or_else(|| "null".to_owned(), |value| value.to_string());
            println!(
                r#"{{"samples_ns":{times:?},"peak_rss_kib":{rss},"threads":{threads},"result":{result}}}"#
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{workload}: {error}");
            ExitCode::FAILURE
        }
    }
}

fn usage() -> ExitCode {
    eprintln!(
        "Usage: bench <terrain|terrain-parallel|particles-collision|particles-control|particles-obstacles> <warmup> <samples>"
    );
    eprintln!(
        "LOOM_BENCH_THREADS sets the Rust thread limit to 1, 2, or 4. Defaults to 4 for terrain-parallel and 1 for other workloads."
    );
    eprintln!("Set LOOM_BENCH_SMALL=1 to use the small scene.");
    ExitCode::from(2)
}
