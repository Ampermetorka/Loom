#![forbid(unsafe_code)]

pub mod protocol;

pub use loom_physics::Kernels;

pub const LOOM_PHYSICS_OK: i32 = 0;
pub const LOOM_PHYSICS_ERR_INVALID_ARGS: i32 = -1;
pub const LOOM_PHYSICS_ERR_INVALID_HANDLE: i32 = -2;
pub const LOOM_PHYSICS_ERR_BUFFER_TOO_SMALL: i32 = -3;
pub const LOOM_PHYSICS_ERR_PROTOCOL: i32 = -4;
pub const LOOM_PHYSICS_ERR_PANIC: i32 = -5;

pub const LONGEST_INPUT: usize = 64 * 1024 * 1024;
