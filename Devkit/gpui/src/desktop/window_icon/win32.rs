use super::super::notify_icon;
use image::RgbaImage;
use loom_win32_shell::caption;
use winsafe::{guard::DestroyIconGuard, prelude::*};

pub type Icons = [Option<DestroyIconGuard>; 2];

pub fn set(window: u64, icon: Option<&RgbaImage>, dpi: u32) -> Icons {
    let icons = [notify_icon::icon_side(dpi), notify_icon::large_icon_side(dpi)].map(|side| {
        let pixels = super::square(icon?, side, super::straight)?;
        notify_icon::icon_from(pixels.into_iter().flat_map(u32::to_le_bytes).collect(), side)
    });
    for (size, icon) in (0..).zip(&icons) {
        caption::set_icon(window, size, icon.as_ref().map_or(0, |icon| icon.ptr() as u64));
    }
    icons
}
