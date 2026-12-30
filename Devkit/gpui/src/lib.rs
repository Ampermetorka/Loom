#![forbid(unsafe_code)]
mod budget;
#[cfg(any(feature = "desktop", test))]
mod glass;
#[cfg(any(feature = "desktop", all(target_os = "macos", has_effects)))]
mod gradient;
#[cfg(feature = "desktop")]
mod desktop;
#[cfg(feature = "desktop")]
extern crate loom_bridge as _;
#[cfg(all(feature = "desktop", feature = "capture"))]
pub fn surface_lifecycle() -> bool {
    desktop::surface_lifecycle()
}
#[cfg(all(target_os = "macos", has_effects))]
mod effects;
#[cfg(all(target_os = "macos", has_paths))]
mod paths;
#[cfg(target_os = "macos")]
mod v2;

#[cfg(feature = "desktop")]
pub use desktop::runtime_render;
