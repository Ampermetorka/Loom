use loom_svg::{Limits, compile_counting};
use std::fmt::Write as _;
use std::io::{self, BufRead, BufWriter, Write};
use std::time::Instant;

fn hex(out: &mut String, bytes: &[u8]) {
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
}

fn unhex(text: &str) -> Result<String, Box<dyn std::error::Error>> {
    let mut out = Vec::with_capacity(text.len() / 2);
    for pair in text.as_bytes().as_chunks::<2>().0 {
        out.push(u8::from_str_radix(std::str::from_utf8(pair)?, 16)?);
    }
    Ok(String::from_utf8(out)?)
}

fn time(arguments: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let sources = arguments[1..]
        .iter()
        .map(std::fs::read_to_string)
        .collect::<Result<Vec<_>, _>>()?;
    let mut times = Vec::new();
    let mut bytes = 0usize;
    for _ in 0..arguments[0].parse()? {
        let start = Instant::now();
        for source in &sources {
            let mut steps = 0;
            if let Ok(result) = compile_counting(source, &Limits::APP, &mut steps) {
                bytes += result.vector.encoded().len();
            }
        }
        times.push(start.elapsed().as_secs_f64() * 1e3);
    }
    times.sort_by(f64::total_cmp);
    let status = std::fs::read_to_string("/proc/self/status")?;
    let peak = status
        .lines()
        .find(|l| l.starts_with("VmHWM"))
        .and_then(|l| l.split_whitespace().nth(1))
        .ok_or("peak")?;
    println!(
        "{} {} {peak} {bytes}",
        times[times.len() / 2],
        times[times.len() - 1]
    );
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments.first().is_some_and(|a| a == "time") {
        return time(&arguments[1..]);
    }
    let mut output = BufWriter::new(io::stdout().lock());
    for line in io::stdin().lock().lines() {
        let line = line?;
        let (mode, source) = line.split_once(' ').ok_or("line")?;
        let source = unhex(source)?;
        let limits = match mode {
            "0" => Limits::APP,
            "1" => Limits::UNTRUSTED,
            "2" => Limits::SKIN_ICON,
            _ => return Err("limits".into()),
        };
        let mut steps = 0;
        let mut text = String::new();
        match compile_counting(&source, &limits, &mut steps) {
            Ok(result) => {
                let _ = write!(text, "ok {steps} ");
                hex(&mut text, &result.vector.encoded());
                text.push(' ');
                for (index, warning) in result.warnings.iter().enumerate() {
                    if index > 0 {
                        text.push(',');
                    }
                    hex(&mut text, warning.as_bytes());
                }
            }
            Err(error) => {
                let _ = write!(text, "error {steps} ");
                hex(&mut text, error.message.as_bytes());
            }
        }
        writeln!(output, "{text}")?;
    }
    Ok(())
}
