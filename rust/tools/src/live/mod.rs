//! The live-reload logic of `Sources/LoomTools/Portable/LiveRegistry.swift`: which sources a file change
//! touches, rescans, the compile of a screen and the retry of a failed one. Scheduling (the checkout queue,
//! file-system events) and subscriptions stay with the host; the core here is synchronous and takes the
//! clock as an argument.

mod appearance;
pub(crate) mod baseline;
pub mod inputs;
pub(crate) mod paths;
mod poll;
mod rules;

pub use appearance::{Appearance, Font};
pub use poll::Watch;
pub use rules::{LiveChange, LiveRules};
