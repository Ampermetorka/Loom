use safer_ffi::prelude::*;
use std::cell::RefCell;

thread_local! {
    pub(super) static OPENED: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[ffi_export]
pub fn loom_file_picture_read(mut buffer: c_slice::Mut<'_, u8>) -> bool {
    let opened = OPENED.take();
    let fits = !opened.is_empty() && opened.len() == buffer.len();
    if fits {
        buffer.copy_from_slice(&opened);
    }
    fits
}

pub(super) fn opened(bytes: Vec<u8>) -> usize {
    let length = bytes.len();
    OPENED.set(bytes);
    length
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_read_once_into_a_buffer_of_its_size() {
        OPENED.set(vec![7, 9]);
        let mut small = [0u8; 1];
        assert!(!loom_file_picture_read((&mut small[..]).into()));
        OPENED.set(vec![7, 9]);
        let mut exact = [0u8; 2];
        assert!(loom_file_picture_read((&mut exact[..]).into()));
        assert_eq!(exact, [7, 9]);
        assert!(!loom_file_picture_read((&mut exact[..]).into()));
    }
}
