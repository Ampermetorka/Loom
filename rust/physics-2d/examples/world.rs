#![deny(unsafe_code)]

use std::io;

#[path = "support/files.rs"]
mod files;
#[path = "support/replay.rs"]
mod replay;
#[path = "support/script.rs"]
mod script;

fn main() -> io::Result<()> {
    let (words, result) = files::words()?;
    files::write(&result, &replay::replay(&words, files::kernels())?)
}
