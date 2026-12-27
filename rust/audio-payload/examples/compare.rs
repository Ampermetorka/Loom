use loom_audio_payload::{
    Error, Limits, Payload, Pcm, decode_adts, decode_caf, decode_file, decode_flac,
    decode_interchange, decode_movie, decode_ogg, decode_wave, open_file,
};
use std::io::{self, BufRead, BufWriter, Write};

fn read_file(input: &[u8], limits: Limits) -> Result<Payload, Error> {
    let sound = open_file(input, limits)?;
    let mut samples = vec![f32::NAN; sound.frames() * sound.channels()];
    let frames = sound.read(input, &mut samples)?;
    samples.truncate(frames * sound.channels());
    Ok(Payload {
        rate: sound.rate(),
        channels: sound.channels() as i64,
        frames: frames as i64,
        samples,
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut output = BufWriter::new(io::stdout().lock());
    for line in io::stdin().lock().lines() {
        let line = line?;
        let mut fields = line.split(' ');
        let mode = fields.next().ok_or("mode")?;
        let limits = match fields.next() {
            Some("0") => Limits::UNTRUSTED,
            Some("1") => Limits::PLUGIN,
            Some("2") => Limits::STANDARD,
            _ => return Err("limits".into()),
        };
        let hex = fields.next().ok_or("input")?;
        let mut input = Vec::with_capacity(hex.len() / 2);
        for pair in hex.as_bytes().chunks_exact(2) {
            input.push(u8::from_str_radix(std::str::from_utf8(pair)?, 16)?);
        }
        let result = match mode {
            "s" => {
                let sound = read_file(&input, limits);
                let bytes = |sound: Result<Payload, Error>| sound.and_then(|sound| sound.encode());
                assert_eq!(bytes(sound), bytes(decode_file(&input, limits)));
                read_file(&input, limits)
            }
            "p" => Pcm::parse(&input, limits).and_then(|p| p.decode()),
            "o" => decode_ogg(&input, limits),
            "a" => decode_adts(&input, limits),
            "w" => decode_wave(&input, limits),
            "f" => decode_flac(&input, limits),
            "c" => decode_caf(&input, limits),
            "m" => decode_movie(&input, limits),
            "i" => decode_interchange(&input, limits),
            _ => return Err("mode".into()),
        }
        .and_then(|p| p.encode());
        match result {
            Ok(bytes) => {
                for byte in bytes {
                    write!(output, "{byte:02x}")?;
                }
            }
            Err(error) => {
                let name = match error {
                    Error::Truncated => "truncated",
                    Error::BadMagic => "badMagic",
                    Error::UnsupportedVersion => "unsupportedVersion",
                    Error::BadFormat => "badFormat",
                    Error::LimitExceeded => "limitExceeded",
                    Error::BadSamples => "badSamples",
                    Error::TrailingBytes => "trailingBytes",
                };
                write!(output, "!{name}")?;
            }
        }
        writeln!(output)?;
    }
    Ok(())
}
