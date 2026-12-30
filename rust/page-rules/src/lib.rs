#![forbid(unsafe_code)]

mod libraries;
mod page;
mod views;
mod widget;

use loom_runtime::{binary::DecodeProfile, document::decode};

pub use page::{Place, Refusal};

pub fn check(set: &str, bytes: &[u8]) -> Option<Refusal> {
    let rules = match set {
        "widget" => widget::check,
        _ => return Some(Refusal::page(format!("unknown rule set {set}"))),
    };
    match decode(bytes, DecodeProfile::Standard) {
        Ok(document) => rules(&page::Page { document, bytes: bytes.len() }).err(),
        Err(error) => Some(Refusal::page(format!("the page cannot be read: {}", error.message))),
    }
}
