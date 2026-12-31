#![forbid(unsafe_code)]

use crate::{LoomBridgeAnswer, bytes};
use loom_asset_values::{Limits, decode};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomAssetLimits {
    pub(crate) input_bytes: usize,
    pub(crate) nodes: usize,
    pub(crate) depth: usize,
}

impl LoomAssetLimits {
    fn known(self) -> Option<Limits> {
        Limits::known(self.input_bytes, self.nodes, self.depth)
    }
}

pub(crate) fn json(
    input: Option<&[u8]>,
    limits: LoomAssetLimits,
    requires_record: bool,
    unique_keys: bool,
) -> LoomBridgeAnswer {
    bytes(|| loom_asset_values::json(input?, limits.known()?, requires_record, unique_keys))
}

pub(crate) fn archive(input: Option<&[u8]>) -> LoomBridgeAnswer {
    bytes(|| loom_asset_values::archive(input?))
}

pub(crate) fn store(
    input: Option<&[u8]>,
    limits: LoomAssetLimits,
    is_blob: bool,
) -> LoomBridgeAnswer {
    bytes(|| loom_asset_values::store(input?, is_blob, limits.known()?))
}

pub(crate) fn check(payload: Option<&[u8]>, limits: LoomAssetLimits) -> bool {
    payload
        .zip(limits.known())
        .is_some_and(|(payload, limits)| decode(payload, limits).is_some())
}
