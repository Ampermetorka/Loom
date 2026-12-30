use std::path::{Path, PathBuf};
use std::{env, fs, io};

use loom_physics_2d::Kernels;

pub fn kernels() -> Kernels {
    if env::var_os("PORTABLE").is_some() { Kernels::default() } else { loom_bridge::physics_2d_kernels() }
}

pub fn words() -> io::Result<(Vec<u32>, PathBuf)> {
    let paths: Vec<_> = env::args_os().skip(1).map(PathBuf::from).collect();
    let [script, result] = &paths[..] else {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "two paths expected: SCRIPT RESULT"));
    };
    let script = fs::read(script)?;
    let (words, rest) = script.as_chunks::<4>();
    if !rest.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "the script is not whole words"));
    }
    Ok((words.iter().copied().map(u32::from_le_bytes).collect(), result.clone()))
}

pub fn write(path: &Path, words: &[u32]) -> io::Result<()> {
    let bytes: Vec<u8> = words.iter().copied().flat_map(u32::to_le_bytes).collect();
    fs::write(path, bytes)
}
