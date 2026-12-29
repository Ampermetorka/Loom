#![forbid(unsafe_code)]

#[path = "../page_source/dice.rs"]
mod dice;
mod fixed;
mod generator;
#[path = "../../../runtime/tests/layout_support/mod.rs"]
pub mod layout_support;
#[path = "../page_source/mod.rs"]
mod page_source;
mod random;
mod text;
