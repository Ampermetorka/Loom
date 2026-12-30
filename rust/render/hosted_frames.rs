use super::HostPicture;
use crate::desktop::media::{loom_image_session, still};
use loom_media::{loom_media_clock, loom_media_close, loom_media_duration, loom_media_open_path, loom_media_take_frame};
use safer_ffi::prelude::*;
use std::{cell::RefCell, collections::HashMap, path::PathBuf};

#[path = "bench_frames.rs"]
mod bench_frames;

#[derive(Default)]
struct Frames {
    stamp: (u64, u64),
    bytes: usize,
    images: HashMap<(String, u32), (still::DerivedImage, HostPicture)>,
}

thread_local! { static FRAMES: RefCell<Frames> = RefCell::default(); }

fn sample(name: &str, edge: f64, seconds: f64) -> Option<HostPicture> {
    if !seconds.is_finite() || seconds < 0. || !edge.is_finite() || !(0.0..=2048.).contains(&edge) {
        return None;
    }
    if name.len() > 512 {
        return None;
    }
    let bench = std::env::var_os("LOOM_PROOF_BENCH_PICTURES").is_some()
        && (name.starts_with("emoji:") || name.starts_with("sticker:"));
    let edge = if bench {
        152
    } else {
        edge.ceil().max(1.) as u32
    };
    FRAMES.with_borrow_mut(|cache| {
        let stamp = (loom_image_session(), seconds.to_bits());
        if cache.stamp != stamp {
            for (_, (image, _)) in cache.images.drain() {
                still::loom_image_close_derived(image);
            }
            cache.stamp = stamp;
            cache.bytes = 0;
        }
        let key = (name.to_owned(), edge);
        if let Some((_, value)) = cache.images.get(&key) {
            return Some(*value);
        }
        if cache.images.len() >= 256 || cache.bytes + 4 * (edge as usize).pow(2) > 64 << 20 {
            return None;
        }
        let result = if bench {
            bench_frames::sticker(name, seconds)
        } else {
            animation(name, edge, seconds)
        };
        let (w, h, mut bytes) = result?;
        for pixel in bytes.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        let length = bytes.len();
        let image = still::derived(bytes.into(), w);
        if image.id == 0 {
            return None;
        }
        let value = HostPicture {
            id: image.id,
            width: f64::from(w),
            height: f64::from(h),
            ..Default::default()
        };
        cache.bytes += length;
        cache.images.insert(key, (image, value));
        Some(value)
    })
}

#[ffi_export]
pub fn loom_host_fixture_animation(name: char_p::Ref<'_>, edge: f64, seconds: f64) -> HostPicture {
    sample(name.to_str(), edge, seconds).unwrap_or_default()
}

pub(super) fn fixture(name: &str, edge: f64, seconds: f64) -> HostPicture {
    sample(name, edge, seconds).unwrap_or_default()
}

fn animation(name: &str, edge: u32, seconds: f64) -> Option<(u32, u32, Vec<u8>)> {
    let source = name.strip_prefix("lottie:")?;
    let registered = source.strip_prefix("data:");
    let mut parts = registered.unwrap_or(source).split(':');
    let mut last = false;
    let mut colors = None;
    let file = parts.next()?;
    let (mut menu, mut once, mut still_frame, mut looping) = (false, false, false, false);
    let mut flags = parts.enumerate();
    while let Some((index, flag)) = flags.next() {
        match flag {
            "menu" if index == 0 => menu = true,
            "recolor" => {
                let rgb = flags.next()?.1.parse::<u32>().ok()?;
                let paths = flags.map(|(_, key)| key).collect::<Vec<_>>();
                if !paths.is_empty() && !once && !still_frame {
                    colors = Some((rgb, paths));
                }
                break;
            }
            "once" => once = true,
            "still" => still_frame = true,
            "last" => last = true,
            "from=0" if registered.is_some() => once = true,
            "loop" => looping = true,
            "tint" | "plain" => (),
            _ => return None,
        }
    }
    if file.is_empty()
        || file.len() > 128
        || !file.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return None;
    }
    let root = PathBuf::from(std::env::var_os("LOOM_PROOF_SLOT_ROOT")?)
        .canonicalize()
        .ok()?;
    let root = if menu { root.join("menu") } else { root };
    let path = root.join(file).with_extension("tgs").canonicalize().ok()?;
    if path.parent()? != root {
        return None;
    }
    let id = if let Some((rgb, keys)) = colors {
        loom_media::loom_media_open_sticker_path(&path, |json| {
            loom_render::runtime::recolor_animation(json, rgb, &keys)
        })
    } else {
        loom_media_open_path(path.to_str()?.as_bytes().into())
    };
    if id == 0 {
        return None;
    }
    let time = if last {
        loom_media_duration(id)
    } else if menu || (still_frame && !once) {
        0.
    } else {
        let play_once = !looping
            && std::env::var("LOOM_PROOF_SLOT_ONCE")
                .is_ok_and(|names| names.split(',').any(|name| name == file));
        loom_media_clock(id, seconds, !once && !play_once)
    };
    let result = loom_media_take_frame(id, time, edge);
    loom_media_close(id);
    result
}
