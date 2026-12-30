# Poses, blending and morphs of 3D models

This crate prepares a model that `loom-model-payload` has read, and poses it: tracks of a clip, crossfades, layers, additive layers, joint and skin matrices, morph weights, moved vertices and bounds. It has no outside packages and starts no threads.

The joints are the ones of the character rigs: `LocalPose`, `Skeleton` and the matrix functions come from `loom-terrain-particles`. The result of `Player::pose` can go straight into `Rig::apply`.

Decode with the limits for the scene's trust level. Pass the same trust level to `Model::new`. It keeps one `loom_scene_3d::ModelAsset` with the materials, textures, meshes and skeleton. The asset uses the range of morph weights when it computes mesh and part bounds. For each scene node, call `Poses::bind` with its full ID, asset number and model. The returned player controls playback. Pass `Poses` to the scene as its `ModelPoses`. It advances the matching players, keeps their skin matrices and reports changes to bounds. Rebind when the asset changes and call `remove` when the node goes away.

The cache of loaded models, drawing and the events of a clip stay with the host. `Player::advance` returns the span of time that it passed, so the host can find the events in it. Clips and joints are numbers. `Model::clip` and `Model::joint` find them by name, a path like `a/b/hand` works too.

## The recorded answers of Swift

`tests/recorded.rs` plays 93 random models whose results were recorded from the Swift of git commit `d190a4e6e413d63fc66375c9331dc7fefa5fc6b2`. `tests/swift.zlib` holds the models, the steps of their players and 6801 answers. The test compares the bit patterns of meshes, bounds, parts, poses, skin matrices, morph weights, moved vertices and the state of the player. All NaNs use one encoding. The states, the bounds and some small models are kept whole, everything else as a checksum.

Apple's `simd` and the portable vectors of Loom round differently. On a Mac with arm64 `simd` uses fused products, another formula for the matrix of a quaternion and an estimate for reciprocals. The functions in `rig_math.rs` follow the one that Swift uses on the same system. The recorded answers come from the portable vectors on x86-64 Linux, so the test runs only there.
