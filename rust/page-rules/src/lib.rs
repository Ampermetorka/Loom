#![forbid(unsafe_code)]

mod addon;
mod effects;
mod libraries;
mod overlay;
mod page;
mod particles;
mod skin;
mod views;
mod widget;

use loom_runtime::{binary::DecodeProfile, document::decode};

pub use page::{Place, Refusal};
use views::Profile;

pub fn check(set: &str, bytes: &[u8]) -> Option<Refusal> {
    // A skin rewrites the status picture before its views are checked, so it takes the page itself.
    match set {
        "skin" => return read(bytes).and_then(|mut page| skin::check(&mut page, false)).err(),
        "skinReplacement" => return read(bytes).and_then(|mut page| skin::check(&mut page, true)).err(),
        _ => {}
    }
    let rules: fn(&page::Page) -> page::Verdict = match set {
        "widget" => widget::check,
        "plugin" => |page| {
            Profile::Plugin.views(page)?;
            effects::check(page)?;
            Profile::Plugin.surfaces(page)?;
            addon::limits(page, false)
        },
        "pluginBackground" => |page| {
            Profile::Background.views(page)?;
            Profile::Background.surfaces(page)?;
            addon::limits(page, true)
        },
        "overlay" => |page| {
            Profile::Overlay.views(page)?;
            Profile::Overlay.surfaces(page)?;
            overlay::check(page)?;
            addon::limits(page, false)
        },
        _ => return Some(Refusal::page(format!("unknown rule set {set}"))),
    };
    read(bytes).and_then(|page| rules(&page)).err()
}

fn read(bytes: &[u8]) -> Result<page::Page<'_>, Refusal> {
    match decode(bytes, DecodeProfile::Standard) {
        Ok(document) => Ok(page::Page { document, bytes: bytes.len() }),
        Err(error) => Err(Refusal::page(format!("the page cannot be read: {}", error.message))),
    }
}
