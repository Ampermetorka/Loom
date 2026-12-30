use super::*;
use crate::tree::sway::SwaySpec;

const MAX_PUSH: usize = 8;

impl Record<'_> {
    pub(super) fn sway(self, id: Value) -> Option<SwaySpec> {
        let value = self
            .get("sway")
            .filter(|value| !matches!(value, Value::Null | Value::Bool(false)))?;
        let r = Record::new(self.values, value);
        let name = if let Value::String(id) = id {
            self.values.string(id).unwrap_or_default()
        } else {
            ""
        };
        Some(SwaySpec {
            wind: r.boolean("wind", true),
            push: r.names("push", MAX_PUSH),
            radius: r.float("radius", 1.2).clamp(0.05, 20.),
            stiffness: r.float("stiffness", 6.).clamp(0.5, 40.),
            damping: r.float("damping", 0.6).clamp(0., 2.),
            amount: r.float("amount", 1.).clamp(0., 4.),
            kick: r
                .get("kick")
                .filter(|value| *value != Value::Null)
                .and_then(|value| loom_runtime::layout::page::fingerprint(r.values, value).ok()),
            seed: name.bytes().fold(2_166_136_261, |hash: u32, byte| {
                (hash ^ u32::from(byte)).wrapping_mul(16_777_619)
            }),
        })
    }
}
