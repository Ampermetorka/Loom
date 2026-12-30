use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::Path,
};

pub fn learned_words(file: &Path) -> Vec<String> {
    let Ok(data) = fs::read(file) else {
        return Vec::new();
    };
    let is_newline = |letter| matches!(letter, '\n'..='\r' | '\u{85}' | '\u{2028}' | '\u{2029}');
    String::from_utf8_lossy(&data)
        .split(is_newline)
        .map(|line| {
            line.trim_matches(|letter: char| {
                letter.is_whitespace() || matches!(letter, '\u{200B}' | '\u{FEFF}')
            })
        })
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

pub fn keep_word(word: &str, file: &Path) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut kept = OpenOptions::new()
        .read(true)
        .append(true)
        .create(true)
        .open(file)?;
    let mut last = *b"\n";
    if kept.seek(SeekFrom::End(0))? > 0 {
        kept.seek(SeekFrom::End(-1))?;
        kept.read_exact(&mut last)?;
    }
    let start = if last == *b"\n" { "" } else { "\n" };
    kept.write_all(format!("{start}{word}\n").as_bytes())
}
