use std::{
    fs::{self, File, OpenOptions},
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, Read, Write},
    path::PathBuf,
};

const LIMIT: usize = 4 * 1024 * 1024;

pub struct PipelineFile {
    path: PathBuf,
    key: u64,
}

pub(crate) fn digest(data: impl Hash) -> u64 {
    let mut hash = DefaultHasher::new();
    data.hash(&mut hash);
    hash.finish()
}

impl PipelineFile {
    pub fn new(
        folder: PathBuf,
        install: &str,
        adapter: &str,
        driver: &str,
        info: &str,
    ) -> Option<Self> {
        if install.is_empty() || adapter.is_empty() {
            return None;
        }
        Some(Self {
            path: folder.join("loom-vulkan.bin"),
            key: digest((1u32, install, adapter, driver, info)),
        })
    }

    pub fn read_file(folder: PathBuf) -> Option<(u64, Vec<u8>)> {
        let path = folder.join("loom-vulkan.bin");
        let meta = path.symlink_metadata().ok()?;
        let load = || -> Option<(u64, Vec<u8>)> {
            if !meta.is_file() || !(17..=LIMIT as u64).contains(&meta.len()) {
                return None;
            }
            let file = File::open(&path).ok()?;
            let mut bytes = Vec::with_capacity(meta.len() as usize);
            file.take(LIMIT as u64 + 1).read_to_end(&mut bytes).ok()?;
            if bytes.len() != meta.len() as usize {
                return None;
            }
            let body = bytes.len() - 16;
            let key = u64::from_le_bytes(bytes[body..body + 8].try_into().ok()?);
            if bytes[body + 8..] != digest((key, &bytes[..body])).to_le_bytes() {
                return None;
            }
            bytes.truncate(body);
            Some((key, bytes))
        };
        load().or_else(|| {
            let _ = fs::remove_file(path);
            None
        })
    }

    pub fn accepts(&self, key: u64) -> bool {
        key == self.key
    }

    pub fn discard(&self) {
        let _ = fs::remove_file(&self.path);
    }

    #[cfg(test)]
    fn read(&self) -> Option<Vec<u8>> {
        let (key, bytes) = Self::read_file(self.path.parent()?.to_owned())?;
        if self.accepts(key) {
            return Some(bytes);
        }
        self.discard();
        None
    }

    pub fn save(&self, bytes: &[u8]) -> io::Result<()> {
        if bytes.is_empty() || bytes.len() > LIMIT - 16 {
            return Ok(());
        }
        let temp = self.path.with_extension("pending");
        let _ = fs::remove_file(&temp);
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp)?;
        let write = || -> io::Result<()> {
            file.write_all(bytes)?;
            file.write_all(&self.key.to_le_bytes())?;
            file.write_all(&digest((self.key, bytes)).to_le_bytes())?;
            drop(file);
            fs::rename(&temp, &self.path)
        };
        let result = write();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_same_install_adapter_and_driver_can_reuse_complete_data() {
        let dir = std::env::temp_dir().join(format!("pipeline-file-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let cache = |version, gpu, driver| {
            PipelineFile::new(dir.clone(), version, gpu, "vendor", driver).unwrap()
        };
        let a = cache("1", "mobile", "21");
        assert!(a.read().is_none());
        for b in [
            cache("2", "mobile", "21"),
            cache("1", "other", "21"),
            cache("1", "mobile", "22"),
        ] {
            a.save(b"first").unwrap();
            assert_eq!(a.read().unwrap(), b"first");
            assert!(b.read().is_none());
            assert!(!a.path.exists());
        }
        a.save(b"first").unwrap();
        a.save(b"second").unwrap();
        a.save(&vec![0; LIMIT]).unwrap();
        assert_eq!(a.read().unwrap(), b"second");
        let mut data = fs::read(&a.path).unwrap();
        data[1] ^= 1;
        for bytes in [&data[..], &data[..7], &vec![0; LIMIT + 1][..]] {
            fs::write(&a.path, bytes).unwrap();
            assert!(a.read().is_none());
            assert!(!a.path.exists());
        }
        fs::remove_dir(&dir).unwrap();
    }
}
