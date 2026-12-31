use crate::files;
use std::{
    fs, io,
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const LIMIT: &str = "project exceeds 4096 files, 2 MiB per file or 32 MiB total";

pub struct Snapshot(pub PathBuf);
impl Drop for Snapshot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
impl Snapshot {
    fn create() -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        let base = std::env::temp_dir().canonicalize()?;
        for _ in 0..256 {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let folder = base.join(format!("loom-project-{}-{id}", std::process::id()));
            match builder.create(&folder) {
                Ok(()) => return Ok(Self(folder)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::other("cannot create project snapshot"))
    }

    pub fn load(root: &Path) -> Result<Self, String> {
        let temp = Self::create().map_err(|e| e.to_string())?;
        let folder = temp.folder();
        fs::create_dir(&folder).map_err(|e| e.to_string())?;
        let mut pending = vec![root.to_owned()];
        let mut total = 0;
        let mut count = 0;
        while let Some(parent) = pending.pop() {
            for entry in fs::read_dir(&parent).map_err(|e| e.to_string())? {
                let entry = entry.map_err(|e| e.to_string())?;
                let path = entry.path();
                let name = entry.file_name();
                let Some(name) = name.to_str() else { continue };
                let kind = entry.file_type().map_err(|e| e.to_string())?;
                if name.starts_with('.') || kind.is_symlink() || path == temp.0 {
                    continue;
                }
                if kind.is_dir() {
                    if path.canonicalize().is_ok_and(|p| p.starts_with(root)) {
                        pending.push(path)
                    }
                    continue;
                }
                if !kind.is_file()
                    || ![
                        ".loom",
                        ".svg",
                        ".mock.json",
                        ".libraries.json",
                        "TelegramLibraries.json",
                        "Localizable.strings",
                    ]
                    .iter()
                    .any(|suffix| name.ends_with(suffix))
                {
                    continue;
                }
                if name == "Localizable.strings"
                    && entry.metadata().map_err(|e| e.to_string())?.len() > 2 << 20
                {
                    continue;
                }
                let source = path.canonicalize().map_err(|e| e.to_string())?;
                if !source.starts_with(root) {
                    continue;
                }
                count += 1;
                let bytes = files::bytes(&source, 2 << 20, true).map_err(|_| LIMIT.to_owned())?;
                total += bytes.len();
                if count > 4096 || total > 32 << 20 {
                    return Err(LIMIT.into());
                }
                let dest = folder.join(
                    path.strip_prefix(root)
                        .map_err(|_| "document unavailable in this project")?,
                );
                fs::create_dir_all(dest.parent().unwrap())
                    .and_then(|_| fs::write(dest, bytes))
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(temp)
    }
    pub fn folder(&self) -> PathBuf {
        self.0.join("Loom")
    }
    pub fn page(&self, name: &str) -> Result<PathBuf, String> {
        let path = Path::new(name);
        if name.contains([':', '\\'])
            || path.extension().is_none_or(|e| e != "loom")
            || path
                .components()
                .any(|p| !matches!(p, Component::Normal(_) | Component::CurDir))
        {
            return Err("use a project-relative .loom path with forward slashes".into());
        }
        let folder = self.folder();
        folder
            .join(path)
            .canonicalize()
            .ok()
            .filter(|p| p.starts_with(&folder) && p.is_file())
            .ok_or_else(|| "document unavailable in this project".into())
    }
}
