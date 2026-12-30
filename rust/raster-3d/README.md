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

## Inputs

The caller resolves visibility, trust budgets, clocks, camera and light transforms, model parts and materials. Supply the shadow projection, eligible contact bounds or capsules, packed terrain, visible grass fields, particle cards, sprite instances, panel pictures and 40 by 64 glyph masks. Glyph masks use the code plus 256 times the weight as their slot. Shader-generated sprite layers can be dense or sparse, behind or in front of the scene. Each sparse layer supplies one premultiplied value per touched pixel.

Document evaluation, image and model loading, simulation, text shaping and procedural generation stay with the caller, `rust/scene-3d`. `rust/render` keeps one renderer per scene of a page and draws the frames that sharpen a scene at rest.

The renderer rejects zero dimensions, sides above 16,384, and outputs above 256 MiB. It admits at most 20,000 instances, four million input triangles, twelve million projected vertices, eight million output triangles and 64 Mi band references. A lower view triangle budget skips whole meshes. Detail limits default to the untrusted profile. The caller still enforces its resource reservations across scenes.

## Verification

From the repository root, run

```sh
cargo fmt --manifest-path rust/Cargo.toml -p loom-raster-3d --check
cargo clippy --manifest-path rust/Cargo.toml -p loom-raster-3d --all-targets -- -D warnings
cargo test --manifest-path rust/Cargo.toml -p loom-raster-3d --release
```

`tests/recorded.rs` draws 463 pictures whose pixels were recorded from the Swift rasterizer of git commit `83b3c375109c64009e87b3e310ed47b1994a0a7c`. `tests/swift.zlib` holds the scenes and the answers. Every byte of the pixels, the ASCII depth and style buffers and the node sets is compared, floating-point bit patterns included, in the worker pool and on one and six scoped lanes. Most answers are one checksum for 16 rows of a buffer. Some small pictures are kept whole, so a failure there shows the values of both sides. The test runs on x86-64 Linux, where the answers were recorded.

The recorded rasterizer multiplied the camera and instance matrices with one rounding, as the Mac app did. Everything else was the Swift source as it was.
