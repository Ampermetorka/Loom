#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FileEntry {
    pub(super) path: String,
    pub(super) is_directory: bool,
}

impl FileEntry {
    pub(super) fn display_path(&self) -> &str {
        match self.path.trim_end_matches('/') {
            "" => "/",
            trimmed => trimmed,
        }
    }
}

pub(super) struct QuickState {
    pub(super) change_count: i64,
    pub(super) has_string: bool,
    pub(super) can_read_image: bool,
}

pub(super) fn unpack_strings(mut bytes: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    while bytes.len() >= 4 {
        let len = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
        bytes = &bytes[4..];
        let Some((chunk, rest)) = bytes.split_at_checked(len) else {
            break;
        };
        if let Ok(text) = std::str::from_utf8(chunk) {
            out.push(text.to_owned());
        }
        bytes = rest;
    }
    out
}

pub(super) fn unpack_files(mut bytes: &[u8]) -> Vec<FileEntry> {
    let mut out = Vec::new();
    while bytes.len() >= 5 {
        let is_directory = bytes[0] != 0;
        let len = u32::from_le_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]) as usize;
        bytes = &bytes[5..];
        let Some((chunk, rest)) = bytes.split_at_checked(len) else {
            break;
        };
        if let Ok(path) = std::str::from_utf8(chunk) {
            out.push(FileEntry { path: path.to_owned(), is_directory });
        }
        bytes = rest;
    }
    out
}

pub(super) fn pack_items(types: &[String], files: &[FileEntry]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(types.len() as u32).to_le_bytes());
    for kind in types {
        let bytes = kind.as_bytes();
        out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(bytes);
    }
    out.extend_from_slice(&(files.len() as u32).to_le_bytes());
    for file in files {
        let path = file.display_path().as_bytes();
        out.push(u8::from(file.is_directory));
        out.extend_from_slice(&(path.len() as u32).to_le_bytes());
        out.extend_from_slice(path);
    }
    out
}
