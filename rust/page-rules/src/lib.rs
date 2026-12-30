#![forbid(unsafe_code)]

mod addon;
mod effects;
mod features;
mod libraries;
mod overlay;
mod page;
mod particles;
mod skin;
mod views;
mod widget;

use loom_runtime::{
    binary::DecodeProfile,
    document::{Document, decode},
};

pub use features::{Feature, PARTICLES, engine_features};
pub use page::{Place, Refusal};
use views::Profile;

pub fn check(set: &str, bytes: &[u8]) -> Option<Refusal> {
    // A skin rewrites the status picture before its views are checked, so it takes the document itself.
    let skin = |replacing| read(bytes).and_then(|document| skin::check(document, bytes.len(), replacing)).err();
    match set {
        "skin" => return skin(false),
        "skinReplacement" => return skin(true),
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
    read(bytes).and_then(|document| rules(&page::Page { document: &document, bytes: bytes.len() })).err()
}

fn read(bytes: &[u8]) -> Result<Document<'_>, Refusal> {
    decode(bytes, DecodeProfile::Standard)
        .map_err(|error| Refusal::page(format!("the page cannot be read: {}", error.message)))
}
