mod outline;
mod wave;

use std::io::{self, BufRead, BufWriter, Write};

pub struct Tokens<'a>(std::str::SplitWhitespace<'a>);

impl<'a> Tokens<'a> {
    pub fn word(&mut self) -> &'a str {
        self.0.next().expect("a token")
    }

    pub fn next_word(&mut self) -> Option<&'a str> {
        self.0.next()
    }

    pub fn double(&mut self) -> f64 {
        f64::from_bits(u64::from_str_radix(self.word(), 16).expect("hex bits"))
    }

    pub fn optional(&mut self) -> Option<&'a str> {
        Some(self.word()).filter(|word| *word != "-")
    }

    pub fn optional_double(&mut self) -> Option<f64> {
        self.optional()
            .map(|word| f64::from_bits(u64::from_str_radix(word, 16).expect("hex bits")))
    }

    pub fn optional_int(&mut self) -> Option<i64> {
        self.optional()
            .map(|word| word.parse().expect("an integer"))
    }

    pub fn rest(self) -> impl Iterator<Item = &'a str> {
        self.0
    }
}

pub fn d(value: f64) -> String {
    format!("{:016x}", value.to_bits())
}

pub fn f(value: f32) -> String {
    format!("{:08x}", value.to_bits())
}

pub fn floats(values: &[f32]) -> String {
    values.iter().map(|v| f(*v)).collect::<Vec<_>>().join(" ")
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut output = BufWriter::new(io::stdout().lock());
    for line in io::stdin().lock().lines() {
        let line = line?;
        let mut tokens = Tokens(line.split_whitespace());
        let result = match tokens.word() {
            "w" => wave::run(tokens),
            "o" => outline::run(tokens),
            other => return Err(format!("mode {other}").into()),
        };
        writeln!(output, "{result}")?;
    }
    Ok(())
}
