use super::{
    Board, System, bitmap,
    staged::{Copy, Desk, Picture},
    types,
};
use crate::desktop::clipboard::file_path;
use crate::desktop::pasteboard::{
    locked,
    packed::{FileEntry, QuickState},
};
use image::ImageFormat;
use std::{sync::Mutex, thread::LocalKey};

static COPY: Mutex<Option<Copy>> = Mutex::new(None);

pub(in crate::desktop::pasteboard) struct Host<S: System + 'static>(pub(in crate::desktop::pasteboard) &'static LocalKey<Board<S>>);

pub(in crate::desktop::pasteboard) fn png(width: u32, height: u32, premultiplied: &[u8]) -> Option<Vec<u8>> {
    bitmap::encoded(usize::try_from(width).ok()?, usize::try_from(height).ok()?, premultiplied)
}

fn names(kinds: &[String]) -> Vec<&str> {
    kinds.iter().map(String::as_str).collect()
}

fn address(path: &str) -> String {
    let path = path.replace('/', "\\");
    let rooted = path.strip_prefix('\\').filter(|rest| !rest.starts_with('\\'));
    types::address(rooted.unwrap_or(&path))
}

fn premultiplied(png: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let picture = image::load_from_memory_with_format(png, ImageFormat::Png).ok()?.to_rgba8();
    let (width, height) = (usize::try_from(picture.width()).ok()?, usize::try_from(picture.height()).ok()?);
    let mut pixels = picture.into_raw();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        for channel in &mut pixel[..3] {
            *channel = ((u32::from(*channel) * alpha + 127) / 255) as u8;
        }
    }
    Some((width, height, pixels))
}

impl<S: System + 'static> Host<S> {
    fn desk<T>(&self, run: impl FnOnce(&mut Desk<S>) -> T) -> T {
        let mut copy = locked(&COPY);
        self.0.with(|board| run(&mut Desk { board, copy: copy.get_or_insert_with(Copy::default) }))
    }

    pub(in crate::desktop::pasteboard) fn quick_state(&self) -> QuickState {
        self.desk(|desk| QuickState {
            change_count: i64::from(desk.board.sequence()),
            has_string: desk.has_text(),
            can_read_image: desk.has_picture(),
        })
    }

    pub(in crate::desktop::pasteboard) fn item_contents(&self) -> (Vec<String>, Vec<FileEntry>) {
        let (kinds, addresses) = self.desk(|desk| desk.items());
        (kinds, addresses.iter().filter_map(|address| file_path(address.as_bytes())).map(|path| FileEntry { path, is_directory: false }).collect())
    }

    pub(in crate::desktop::pasteboard) fn available_type(&self, types: &[String]) -> Option<usize> {
        let found = self.desk(|desk| desk.available(&names(types)).map(str::to_owned))?;
        types.iter().position(|kind| *kind == found)
    }

    pub(in crate::desktop::pasteboard) fn read_string(&self, kind: &str) -> Option<String> {
        self.desk(|desk| desk.text(kind))
    }

    pub(in crate::desktop::pasteboard) fn read_data(&self, kind: &str) -> Option<Vec<u8>> {
        self.desk(|desk| desk.data(kind))
    }

    pub(in crate::desktop::pasteboard) fn declare_types(&self, types: Vec<String>) -> usize {
        self.desk(|desk| desk.declare(&names(&types))) as usize
    }

    pub(in crate::desktop::pasteboard) fn add_types(&self, types: Vec<String>) -> usize {
        self.desk(|desk| desk.add(&names(&types))) as usize
    }

    pub(in crate::desktop::pasteboard) fn set_data(&self, data: Option<Vec<u8>>, kind: &str) -> bool {
        self.desk(|desk| desk.set(kind, data.as_deref()))
    }

    pub(in crate::desktop::pasteboard) fn write_files_and_png(&self, files: Vec<FileEntry>, png: Option<Vec<u8>>) -> bool {
        let addresses: Vec<String> = files.iter().map(|file| address(&file.path)).collect();
        let addresses: Vec<&str> = addresses.iter().map(String::as_str).collect();
        let decoded = png.as_deref().map(premultiplied);
        let pictures: Vec<Picture> = decoded
            .iter()
            .map(|picture| match picture {
                Some((width, height, pixels)) => Picture { width: *width, height: *height, premultiplied: Some(pixels) },
                None => Picture { width: 0, height: 0, premultiplied: None },
            })
            .collect();
        self.desk(|desk| desk.write_files(&addresses, &pictures))
    }
}

#[cfg(test)]
mod tests {
    use super::{address, file_path, png, premultiplied};

    #[test]
    fn a_path_of_swift_becomes_an_address_and_comes_back_as_a_windows_path() {
        for (path, link, back) in [
            ("C:/", "file:///C:/", "C:\\"),
            ("C:/dir", "file:///C:/dir", "C:\\dir"),
            ("C:/dir/a b #1.txt", "file:///C:/dir/a%20b%20%231.txt", "C:\\dir\\a b #1.txt"),
            ("//server/share/a.txt", "file:////server/share/a.txt", "\\\\server\\share\\a.txt"),
            ("C:\\dir\\a.txt", "file:///C:/dir/a.txt", "C:\\dir\\a.txt"),
            ("\\\\server\\share\\a b", "file:////server/share/a%20b", "\\\\server\\share\\a b"),
            ("/C:/dir/a.txt", "file:///C:/dir/a.txt", "C:\\dir\\a.txt"),
        ] {
            assert_eq!(address(path), link);
            assert_eq!(file_path(link.as_bytes()).as_deref(), Some(back));
        }
        for path in ["/share/a.txt", "/C:", "dir/a.txt", ""] {
            assert_eq!(file_path(address(path).as_bytes()), None, "{path}");
        }
    }

    #[test]
    fn a_picture_keeps_every_pixel_through_its_png() {
        let mut pixels = Vec::new();
        for alpha in 0..=255u8 {
            for channel in 0..=alpha {
                pixels.extend([channel, channel / 2, alpha - channel, alpha]);
            }
        }
        let width = pixels.len() / 4;
        let encoded = png(width as u32, 1, &pixels).expect("a PNG");
        assert_eq!(premultiplied(&encoded), Some((width, 1, pixels)));
    }
}
