# loom-raster-3d

CPU rendering for prepared Loom3D scenes. The crate has no dependencies and forbids unsafe code.

## Drawing a picture

Create each mesh and texture once. Cloning a handle shares the underlying data. A mesh made with `Mesh::model` accepts one binding per vertex. `Mesh::posed` shares the mesh and takes the current joint matrices. Use `Mesh::smooth_tile` or `Mesh::block_tile` for an already packed terrain page.

```rust
use loom_raster_3d::{IDENTITY, Instance, Mesh, Renderer, Scene, Surface, Vertex};
use std::sync::Arc;

fn draw() -> Result<(), loom_raster_3d::Error> {
    let vertices = [[-1., -1., 0.5], [1., -1., 0.5], [0., 1., 0.5]].map(|position| Vertex {
        position,
        normal: [0., 0., 1.],
        color: u32::MAX,
        uv: [0., 0.],
    });
    let mut scene = Scene::default();
    scene.instances.push(Instance {
        mesh: Mesh::new(vertices.into(), vec![0, 1, 2])?,
        transform: IDENTITY,
        color: 0xff00_00ff,
        surface: Surface::default(),
    });
    let scene = Arc::new(scene);
    let mut renderer = Renderer::default();
    let image = renderer.draw_shared(&scene, 320, 240)?;
    assert_eq!(image.pixels.len(), 320 * 240 * 4);
    Ok(())
}
```

Matrices contain four columns. Clip depth runs from zero to W. The first row of a picture is the top row. Packed colors are RGBA in little-endian byte order. Use `Panel::with_shade` for a Swift panel value. It clamps the blend to 0 through 1 and maps NaN to zero. A raw NaN in the public shade field still marks an invalid panel. Supply unpremultiplied background colors and premultiplied RGBA panel pictures. Model UVs use the source model convention. Ordinary meshes use raster UVs.

The returned image borrows the renderer. It contains premultiplied RGBA bytes. In ASCII mode it also contains centre-sample depth, four metadata bytes per pixel and eight entries each for sets and tints. The Swift ASCII pass selects and draws the letters. `animates_grass` and `animates_clouds` describe the latest prepared frame.

`draw_shared` keeps up to five workers and uses the caller as one lane. Workers own their output and scratch buffers. The caller draws bands that workers have yet to claim. A completed call leaves no worker reference to the scene. `draw` takes a borrowed scene and uses scoped threads with disjoint output slices. Both paths reuse projected triangles for unchanged opaque mesh geometry. For unlit meshes with a uniform colour per mesh, an unchanged view, background and draw mode can reuse the last output buffer. Changes to the camera or instances force a redraw. ASCII, textures, lighting, fog, sprites, cards and vignette bypass pixel reuse. `set_lanes(0)` selects by available CPUs and area, up to six lanes and the number of 16-row bands. `release` drops the worker pool and retained buffers.

## Rows of pixels

Shaded pixels wait until the row of the picture is known. Pieces of up to 64 pixels with the same surface are then shaded together, one step of the light at a time, so the compiler can take four pixels in one instruction. Each number of a pixel is a row of its own, and all rows are a multiple of 16 bytes apart. A pixel on an edge shares the piece of the run beside it. `plain.rs` keeps the calculation of one pixel at a time for the tests. Custom materials and glyphs are still shaded one pixel at a time.

## Opaque mesh layers

Small flat scenes use the span renderer. Dense meshes with a single unlit colour and back-face culling can use a second path. It projects the same vertices on the same 1/256-pixel grid. It tries to put whole meshes in a strict back-to-front order. If the boxes cannot be separated, the entire draw uses ordinary triangle depth tests in submission order. This also handles equal depths, clipping and uncertain bounds.

The ordering test maps the rounded screen positions back through a common projective basis. It expands each box to include the error of the triangle depth calculation. A gap along any axis gives a separating plane. At a fixed sample position the signed plane equation is linear in screen depth. Its depth coefficient tells which half to paint first. This argument only needs a common basis with a positive homogeneous denominator, even if the computed inverse is imprecise.

The depth bound uses screen extents W and H, depth range D and the absolute 2D determinant A. The depth slopes are bounded by HD/A and WD/A. The guard is at least `1e-6 + (2e-10 (W + H) + 2e-6 D (W + 1) (H + 1)) / A`. The first term covers rounding at unit depth. The numerator allows for the double-precision plane setup with screen coordinates bounded by 4096 and the single-precision products and sums over the box. A guard of 0.0001 or more, or a vertex within that distance of the far plane, selects the triangle path. The box expansion uses the minimum possible denominator after the depth adjustment. The basis is normalized to unit maximum coefficient. A denominator below 1e-5 or a coordinate outside ±1000 disables this path. The extra 0.0002 per side covers the double-precision coordinate divisions.

Within one layer, oppositely directed edges with identical projected endpoints cancel. A hash collision can leave extra edges for the winding calculation. Only an exact reversed pair is removed. On the screen grid a nonzero edge determinant at a sample is at least 1/65536. With the coordinate limit above, rounding the double-precision line evaluation changes the determinant by less than 1e-6. Collinear samples use the original edge divisions. Triangles with a vertex exactly on a sample keep all three edge tests. Each band fills covered intervals on four sample rows and resolves the four colours with the usual integer average.

## Inputs from Swift

The caller resolves visibility, trust budgets, clocks, camera and light transforms, model parts and materials. Supply the shadow projection, eligible contact bounds or capsules, packed terrain, visible grass fields, particle cards, sprite instances, panel pictures and 40 by 64 glyph masks. Glyph masks use the code plus 256 times the weight as their slot. Shader-generated sprite layers can be dense or sparse, behind or in front of the scene. Each sparse layer supplies one premultiplied value per touched pixel.

Document evaluation, image and model loading, simulation, text shaping, procedural generation and the Loom shader machines stay with the caller. Loom3D uses one renderer per window and writes to a borrowed RGBA buffer through [the raster bridge](../bridge/RASTER.md). Swift executes custom material programs and schedules progressive sharpening. Rust computes coverage and resolves the colors in bands for those frames.

The renderer rejects zero dimensions, sides above 16,384, and outputs above 256 MiB. It admits at most 20,000 instances, four million input triangles, twelve million projected vertices, eight million output triangles and 64 Mi band references. A lower view triangle budget skips whole meshes. Detail limits default to the untrusted profile. The caller still enforces its resource reservations across scenes.

## Verification

From the repository root, with Swift and Rust on the path, run

```sh
cargo fmt --manifest-path rust/Cargo.toml -p loom-raster-3d --check
cargo clippy --manifest-path rust/Cargo.toml -p loom-raster-3d --all-targets -- -D warnings
cargo test --manifest-path rust/Cargo.toml -p loom-raster-3d --release
python3 rust/raster-3d/compare.py /tmp/loom-raster --save /tmp/loom-raster/frames.bin
python3 rust/raster-3d/compare.py /tmp/loom-raster --replay /tmp/loom-raster/frames.bin
python3 rust/raster-3d/compare.py /tmp/loom-raster --bench 11 --rounds 3
python3 rust/raster-3d/compare.py /tmp/loom-raster --driver
```

The live Swift reference comes from git commit `83b3c375109c64009e87b3e310ed47b1994a0a7c`, which still has the Swift rasterizer. That commit must be available locally. The `--driver` option also builds the current Loom3D and the bridge. It compares direct raster output and public SceneDriver3D draws from the same seed. To time the public call, run each of the resulting `before` and `after` programs with `models 800 600 6 5` or `boxes 800 600 6 5`. The arguments select scene, width, height, lanes and subsequent draws. Output gives first draw and subsequent median in milliseconds, then Linux peak resident KiB after the first and last draws. Use zero subsequent draws to write raw pixels instead.

Use an empty scratch directory after changing the Swift toolchain. The initial build compiles the portable Loom3D sources and dependencies with `swiftc -O -wmo`. For LoomUI it takes only the needed portable files and the model source protocol. The unmodified renderer produces a length-prefixed little-endian stream of scene data and expected buffers. The Rust example checks every byte, including floating-point bit patterns, on one and six scoped lanes and in the worker pool. `--cases` controls the seeded scenes, with 2,048 by default.

The benchmark compiles an additional temporary Swift module with only the lane count overridden. It compares its output at each lane count with the unmodified renderer before timing. The simple workload draws three boxes. The heavy workload draws 231 spheres. The fixed variants measure repeated draws of the same input, including output reuse. The turn variants alternate two camera positions and rasterize every draw. Each process warms up for three draws and reports the median of the timed draws. Rounds rotate execution order. The table shows the median of those medians and the largest reported retained buffer capacity across rounds. Memory excludes input assets, thread stacks, allocator overhead and the language runtimes.
