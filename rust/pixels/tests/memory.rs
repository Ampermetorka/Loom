#![forbid(unsafe_code)]

use loom_pixels::{Canvas, Element, Place, coverage};
use std::process::Command;

const WIDTH: usize = 2000;
const HEIGHT: usize = 1000;
const LIMIT: usize = 64 << 20;

fn draw_wide_shapes() {
    let mut whole = vec![0.0; WIDTH * HEIGHT];
    for shapes_on_a_row in [3, 3000] {
        let mut program = Vec::new();
        for index in 0..3000 {
            let (wide, top) = (WIDTH as f64, f64::from(index / shapes_on_a_row));
            program.extend([1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]);
            program.extend([0.0, top, wide, 2.0]);
        }
        coverage(&program, WIDTH, HEIGHT, false, &mut whole).unwrap();
        assert_eq!(whole[WIDTH + WIDTH / 2], 1.0);
    }
}

fn draw_many_edges() {
    let place = Place { a: 1.0, b: 0.0, c: 0.0, d: 1.0, tx: 0.0, ty: 0.0 };
    for (count, height) in [(1000, HEIGHT / 2), (20_000, HEIGHT / 10)] {
        let (step, bottom) = ((WIDTH - 3) as f64 / count as f64, height as f64);
        let line = |index: usize| {
            let left = index as f64 * step;
            let ends = [Element::Line([left, 0.0]), Element::Line([left + 3.0, bottom])];
            if index.is_multiple_of(2) { ends } else { [ends[1], ends[0]] }
        };
        let path: Vec<Element> = (0..count).flat_map(line).collect();
        let mut canvas = Canvas::new(0, 0, WIDTH, height).unwrap();
        canvas.fill_path(&path, [1.0; 4], true, &place, 1.0);
        assert!(!canvas.is_clear());
    }
}

#[test]
fn many_shapes_and_edges_take_little_memory() {
    let number = |text: &str| text.split_whitespace().find_map(|word| word.parse::<usize>().ok());
    if cfg!(target_os = "macos") && std::env::var_os("LOOM_PIXELS_MEMORY").is_none() {
        let test = std::env::current_exe().unwrap();
        let run = Command::new("/usr/bin/time").arg("-l").arg(test).env("LOOM_PIXELS_MEMORY", "1").output().unwrap();
        assert!(run.status.success());
        let report = String::from_utf8(run.stderr).unwrap();
        let peak = report.lines().find(|line| line.contains("maximum resident")).and_then(number).unwrap();
        assert!(peak < LIMIT, "{peak} bytes");
        return;
    }
    draw_wide_shapes();
    draw_many_edges();
    if cfg!(target_os = "linux") {
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        let peak = status.lines().find(|line| line.starts_with("VmHWM:")).and_then(number).unwrap() * 1024;
        assert!(peak < LIMIT, "{peak} bytes");
    }
}
