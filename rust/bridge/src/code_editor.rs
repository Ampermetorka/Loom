#![forbid(unsafe_code)]

use crate::{LoomBridgeAnswer, bytes};

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Frame {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

pub use loom_code_editor::palette;

pub fn chrome(dark: bool) -> LoomBridgeAnswer {
    use loom_compiler::{Record, Value, json};
    bytes(|| {
        let mut colors = Record::empty();
        for (name, color) in palette::chrome_colors(dark) {
            let mut value = Record::empty();
            value.set("hex", Value::Int(color.hex as i64));
            value.set("alpha", Value::Double(color.alpha));
            colors.set(name, Value::Record(value));
        }
        let mut text = String::new();
        json::write_value(&Value::Record(colors), &mut text);
        Some(text.into_bytes())
    })
}

#[cfg(not(feature = "language-server"))]
#[allow(dead_code, unused_imports)]
#[path = "../../tools/src/preview/swift.rs"]
pub(crate) mod swift;
#[cfg(not(feature = "language-server"))]
use swift::double_description;
#[cfg(not(feature = "language-server"))]
#[allow(dead_code)]
#[path = "../../tools/src/editor_window/literal_prefix.rs"]
mod literals;
#[cfg(feature = "language-server")]
use loom_tools::editor_window as literals;

pub fn literal(limit: u64, input: &[u8]) -> LoomBridgeAnswer {
    bytes(|| literals::packet_literal(input, limit.try_into().ok()?))
}
