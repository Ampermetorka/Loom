#![deny(unsafe_code)]

use std::io;
use std::time::Instant;

use loom_physics_2d::world::World;

#[path = "support/files.rs"]
mod files;
#[path = "support/script.rs"]
mod script;

use script::Input;

#[derive(Default)]
struct Bench {
    world: World,
    bodies: Vec<i32>,
    times: Vec<u32>,
    phases: [f64; 6],
}

impl Bench {
    fn run(&mut self, op: u32, input: &mut Input<'_>) -> bool {
        match op {
            0 => {
                let mut settings = input.settings();
                if let Some(workers) = std::env::var("WORKERS").ok().and_then(|text| text.parse().ok()) {
                    settings.workers = workers;
                }
                self.world = World::new(settings);
                self.world.set_kernels(files::kernels());
                self.world.set_profiling(std::env::var_os("PHASES").is_some());
            }
            1 => self.bodies.push(self.world.create_body(&input.body())),
            2 => {
                let body = input.reference(&self.bodies);
                let def = input.shape();
                self.world.add_shape(body, &input.geometry(), &def);
            }
            3 => {
                self.world.create_joint(&input.joint(&self.bodies));
            }
            4 => self.bodies.push(self.world.ground_body()),
            21 => {
                let (dt, substeps) = (input.f32(), input.i32());
                let start = Instant::now();
                self.world.step(dt, substeps);
                self.times.push(start.elapsed().as_nanos() as u32);
                let p = self.world.profile();
                let phases = [p.pairs, p.collide, p.solve, p.finalize, p.continuous, p.sleep];
                self.phases.iter_mut().zip(phases).for_each(|(sum, ms)| *sum += ms);
            }
            _ => return false,
        }
        true
    }

    fn report(&self) -> Vec<u32> {
        let mut words = vec![self.times.len() as u32];
        words.extend(&self.times);
        words.extend([self.world.memory_bytes() / 1024, self.world.contacts().len()].map(|n| n as u32));
        for &id in &self.bodies {
            let p = self.world.position(id);
            words.extend([p.x, p.y, self.world.angle(id)].map(f32::to_bits));
        }
        words
    }
}

fn main() -> io::Result<()> {
    let (words, result) = files::words()?;
    let mut bench = Bench::default();
    script::records(&words, |op, input| bench.run(op, input))?;
    files::write(&result, &bench.report())?;
    if std::env::var_os("PHASES").is_some() {
        let names = ["pairs", "collide", "solve", "finalize", "continuous", "sleep"];
        names.iter().zip(bench.phases).for_each(|(name, ms)| print!("{name} {ms:.1} "));
        println!("ms");
        let mut held: Vec<_> = bench.world.memory_report().into_iter().filter(|(_, bytes)| *bytes > 65536).collect();
        held.sort_by_key(|(_, bytes)| std::cmp::Reverse(*bytes));
        held.iter().for_each(|(name, bytes)| print!("{name} {}K, ", bytes / 1024));
        println!();
        println!("{:?}", bench.world.solver_stats());
    }
    Ok(())
}
