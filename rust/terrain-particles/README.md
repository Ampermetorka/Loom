# Terrain, particles and character rigs

This crate builds terrain and primitive meshes, simulates particles and updates a skeleton pose. The caller supplies resolved scene data, animation samples and ground queries. Scene parsing, trust policy, animation playback and rendering stay with the host. The crate has no external dependencies and starts no threads.

## Edge cases

- A successful direct `Heights::rebuild` invalidates the last update's center and timestamp. Swift can reuse the old metadata after a manual rebuild and leave the grid at the wrong position. A failed rebuild preserves the previous grid.
- Horizontal obstacle bounds are compared after conversion to cell indices, as in Swift. Rust skips individual obstacles with non-finite coordinates, a coordinate magnitude above `1e15` or inverted vertical bounds. Swift can still raise a cell to 4 when the lower Y bound is 5 and the upper bound is 4.
- A zero scale on one axis can make the instance transform singular. Look targets, spring directions and ground normals use the same fallback directions as Swift. If foot placement would translate the pelvis through a singular inverse, Swift can write a non-finite local translation. Rust returns `InvalidData` and restores the previous pose in that case.
- A displacement of two units over a frame interval of `1e-20` seconds can overflow the squared speed in Swift and leave acceleration as NaN. Rust discards the overflowing motion estimate and retains the last finite acceleration.
- The voxel decoder keeps Swift's acceptance of a trailing run count. On a 1×1×1 grid with a two-color palette, `B2` and `B` both produce one voxel with index 1.

`Rig::new` checks the format limit of 65,535 joints and the rig limits of four feet, four look joints, two eyes and eight spring chains of up to twelve joints each. The host still applies the tighter joint budget associated with the document's trust level.
