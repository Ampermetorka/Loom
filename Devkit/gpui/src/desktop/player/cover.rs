use crate::desktop::{drag_out::uri, pasteboard::png};
use std::{
    fs::{self, DirBuilder},
    hash::{BuildHasher, RandomState},
    os::unix::fs::DirBuilderExt,
    path::{self, Path, PathBuf},
};

const SIDE: u32 = 512;
const MAX_SIDE: u32 = 4096;
const MAX_PIXELS: u64 = 4 * 1024 * 1024;

pub(super) struct Cover {
    folder: PathBuf,
    uri: String,
}

fn prepare(width: u32, height: u32, premultiplied: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let side = width.max(height);
    if width == 0
        || height == 0
        || side > MAX_SIDE
        || u64::from(width) * u64::from(height) > MAX_PIXELS
        || premultiplied.len() != (width as usize).checked_mul(height as usize)?.checked_mul(4)?
    {
        return None;
    }
    if side <= SIDE {
        return Some((width, height, premultiplied.to_vec()));
    }
    let small_width = ((u64::from(width) * u64::from(SIDE) + u64::from(side) / 2) / u64::from(side)).max(1) as u32;
    let small_height = ((u64::from(height) * u64::from(SIDE) + u64::from(side) / 2) / u64::from(side)).max(1) as u32;
    let source = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(width, height, premultiplied.to_vec())?;
    let resized = image::imageops::resize(&source, small_width, small_height, image::imageops::FilterType::Triangle);
    Some((small_width, small_height, resized.into_raw()))
}

impl Cover {
    pub(super) fn new(parent: &Path, width: u32, height: u32, premultiplied: &[u8]) -> Option<Self> {
        let (width, height, pixels) = prepare(width, height, premultiplied)?;
        let picture = png(width, height, &pixels)?;
        let folder = path::absolute(parent).ok()?.join(format!("loom-mpris-{:016x}", RandomState::new().hash_one(())));
        DirBuilder::new().mode(0o700).create(&folder).ok()?;
        let file = folder.join("cover.png");
        let cover = Self { uri: uri(&file), folder };
        if fs::write(file, picture).is_err() {
            let _ = fs::remove_dir_all(&cover.folder);
            return None;
        }
        Some(cover)
    }

    pub(super) fn uri(&self) -> &str {
        &self.uri
    }
}

impl Drop for Cover {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, os::unix::fs::PermissionsExt};

    #[test]
    fn a_cover_is_a_private_local_png() {
        let cover = Cover::new(&env::temp_dir(), 2, 1, &[255, 0, 0, 255, 0, 64, 0, 128]).unwrap();
        let file = cover.folder.join("cover.png");
        assert_eq!(cover.uri(), format!("file://{}", file.display()));
        assert!(cover.uri().starts_with("file:///") && cover.folder.file_name().unwrap().to_str().unwrap().starts_with("loom-mpris-"));
        assert_eq!(fs::metadata(&cover.folder).unwrap().permissions().mode() & 0o777, 0o700);
        let names: Vec<_> = fs::read_dir(&cover.folder).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        assert_eq!(names, ["cover.png"]);
        assert_eq!(fs::read(&file).unwrap()[..8], *b"\x89PNG\r\n\x1a\n");
        let picture = image::open(file).unwrap().into_rgba8();
        assert_eq!((picture.dimensions(), picture.into_raw()), ((2, 1), vec![255, 0, 0, 255, 0, 128, 0, 128]));
    }

    #[test]
    fn a_cover_takes_only_its_own_folder_along() {
        let [cover, other] = [(); 2].map(|()| Cover::new(&env::temp_dir(), 1, 1, &[0; 4]).unwrap());
        let (folder, kept) = (cover.folder.clone(), other.folder.clone());
        assert_ne!(folder, kept);
        drop(cover);
        assert!(!folder.exists() && kept.join("cover.png").is_file());
        drop(other);
        assert!(!kept.exists());
    }

    #[test]
    fn a_picture_with_wrong_sizes_is_no_cover() {
        for (width, height, bytes) in [
            (0, 1, 0),
            (1, 0, 0),
            (4097, 1, 4097 * 4),
            (1, 4097, 4097 * 4),
            (4096, 1025, 4),
            (u32::MAX, u32::MAX, 4),
            (513, 1, 4),
            (513, 1, 513 * 4 + 1),
            (2, 1, 4),
            (1, 1, 5),
        ] {
            assert!(Cover::new(&env::temp_dir(), width, height, &vec![0; bytes]).is_none(), "{width} {height} {bytes}");
        }
        assert!(Cover::new(&env::temp_dir(), 512, 5, &[0; 512 * 5 * 4]).is_some());
    }

    #[test]
    fn a_large_picture_is_resized_to_bounded_dimensions() {
        let (width, height, pixels) = prepare(1, 1, &[255, 0, 0, 255]).unwrap();
        assert_eq!((width, height, pixels), (1, 1, vec![255, 0, 0, 255]));

        let large = vec![128u8; 513 * 5 * 4];
        let (width, height, pixels) = prepare(513, 5, &large).unwrap();
        assert_eq!((width, height, pixels.len()), (512, 5, 512 * 5 * 4));

        let cover = Cover::new(&env::temp_dir(), 513, 5, &large).unwrap();
        let file = cover.folder.join("cover.png");
        let picture = image::open(file).unwrap().into_rgba8();
        assert_eq!(picture.dimensions(), (512, 5));
    }

    #[test]
    fn without_a_temporary_folder_there_is_no_cover() {
        let cover = Cover::new(&env::temp_dir(), 1, 1, &[0; 4]).unwrap();
        let file = cover.folder.join("cover.png");
        assert!(Cover::new(&file, 1, 1, &[0; 4]).is_none());
        assert!(Cover::new(&cover.folder.join("missing"), 1, 1, &[0; 4]).is_none());
        assert!(file.is_file());
    }
}
