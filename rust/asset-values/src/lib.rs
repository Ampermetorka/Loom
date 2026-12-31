#![forbid(unsafe_code)]

mod archive;
pub mod document;
mod frame;
mod json;
mod record;
mod save;
mod store;
mod values;
mod writer;

pub use archive::archive;
pub use frame::answer;
pub use json::json;
pub use save::{Refusal, save, save_blob};
pub use store::store;
pub use values::{Items, Value, Values, decode};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    input_bytes: usize,
    nodes: usize,
    depth: usize,
}

impl Limits {
    pub const JSON: Self = Self::new(64 << 10, 8192, 24);
    pub const PLUGIN_METADATA: Self = Self::new(2 << 20, 65_536, 24);
    pub const STORE_REGISTRY: Self = Self::new(4 << 20, 100_000, 16);
    pub const STORE_BLOB: Self = Self::new((4 << 20) + (64 << 10), 500_001, 17);
    pub const WIDGET_STATE: Self = Self::new(16 << 10, 4097, 17);
    pub const WIDGET_CALLBACK: Self = Self::new(1 << 20, 16_384, 24);
    pub const WIDGET_RENDER_MESSAGE: Self = Self::new(4 << 20, 65_536, 24);
    pub const LOCAL_WIDGET_STORAGE: Self = Self::new(512 << 10, (512 << 10) + 2, 1);

    pub const ALL: [Self; 8] = [
        Self::JSON,
        Self::PLUGIN_METADATA,
        Self::STORE_REGISTRY,
        Self::STORE_BLOB,
        Self::WIDGET_STATE,
        Self::WIDGET_CALLBACK,
        Self::WIDGET_RENDER_MESSAGE,
        Self::LOCAL_WIDGET_STORAGE,
    ];

    pub fn known(input_bytes: usize, nodes: usize, depth: usize) -> Option<Self> {
        Self::ALL.into_iter().find(|limits| *limits == Self::new(input_bytes, nodes, depth))
    }

    const fn new(input_bytes: usize, nodes: usize, depth: usize) -> Self {
        Self { input_bytes, nodes, depth }
    }

    pub const fn reply_bytes(self) -> usize {
        16 + self.nodes * 32 + self.input_bytes
    }
}

mod tag {
    pub const NULL: u32 = 0;
    pub const NO: u32 = 1;
    pub const YES: u32 = 2;
    pub const INT: u32 = 3;
    pub const DOUBLE: u32 = 4;
    pub const STRING: u32 = 5;
    pub const LIST: u32 = 6;
    pub const RECORD: u32 = 7;
}
