# The list of GPU commands of a 3D scene

*How the Mac draws `Scene3D`: Rust writes a frame as a list, and one Objective-C file carries it out.*

Related pages: [Loom3D](loom3d.md) (the module), [Unsafe code](unsafe.md) (what `CLoomMacDisplay` may do).

Rust makes the whole frame: `Draw { bytes, commands, resources }` in `rust/raster-3d/src/metal.rs`. The Mac presenter sends it through the sink that every other layer uses, so there is no new function between Swift and Rust. `LoomSceneLayer.m` in `CLoomMacDisplay` only carries it out.

## Events of the sink

| Event | What it carries | Answer |
|---|---|---|
| 30 | a mask of pipelines in the identifier; one text: the table of pipelines, an empty line, the shaders | yes if all are built. No starts the build on a background queue, then `sceneChanged` |
| 31 | the number of a mesh or a picture, its shape in `args[0..5]`, its bytes | no if the bytes do not fit the shape |
| 32 | the numbers of the resources to forget, in `children` | |
| 33 | the layer | no while two frames are on their way or all three drawables are in use, then `sceneChanged` when there is room |
| 34 | the number of a program of a document; one text: `row, vertex function, fragment function`, a line break, the shaders | yes if it is built. No starts the build on the same queue, then `sceneChanged`. Rust asks after 30 has said yes; 32 are kept |
| 35 | milliseconds | calls `sceneChanged` after that time. Rust sends it when the last scene leaves the page and drops the models and sprites when the time is over |
| 2, kind 54 | the frame: the words in `children`, the numbers in `bytes` | no if the list is refused. Rust sends it again; after three times the scene is a picture |

Shape of a mesh: `0, bytes of a corner (20, a model 64), corners, indices`; the bytes are the corners, then 32-bit indices. Shape of a picture: `format (70 RGBA8, 10 R8), width, height, layers, levels`; the bytes go layer by layer, then level by level.

## The frame

Every command is one or more 64-bit words. The low byte of the first word is the kind. Numbers of formats, load actions, compare functions, cull modes and blending are those of Metal.

| Kind | Words | Bits of the first word, then the next words |
|---|---|---|
| 1 Surface | 1 | 8 linear colour, 16 a later pass reads it, 24-31 how long the targets are kept after this frame (tenths of a second, 0 at rest), 32-47 width, 48-63 height |
| 2 Target | 2 | 8-15 slot, 16-23 samples (1 or 4), 24 used inside one pass only (memoryless on Apple GPUs), 32 width, 48 height; the format (10, 70, 80, 81 or 252) |
| 3 Pass | 5 | 8 and 16 colour slots, 24 slot to resolve into, 32 depth slot (255 is none), 40 load action, 48 depth is kept; two clear colours of four floats |
| 4 End | 1 | |
| 5 Pipeline | 1 | 8-15 row of the table |
| 6 Raster | 1 | 8 depth compare (1 also writes; 3 and 7 do not), 16 cull mode, 24 depth bias (2, slope 2.5, clamp 0.02) |
| 7 Scissor | 2 | 32 left, 48 top; 32 width, 48 height |
| 8 Buffer | 2 | 8-11 index, 12 fragment stage, 16-31 bytes of a record, 32-63 offset; the number of records |
| 9 Mesh | 2 | the number of the mesh: vertex buffer 0 and the indices |
| 10 Texture | 2 | 8 index, 16 read as sRGB; the number of the picture |
| 11 Shown | 1 | 8 index, 16 slot: a target of an earlier pass as a texture |
| 12 Sampler | 1 | 8 index, 16-17 and 18-19 wrap (repeat, clamp, mirror, zero), 20 linear, 21-22 mip filter, 23 anisotropy 4, 24 compare |
| 13 Draw | 2 | 8 a strip of four corners, 32-63 corners; instances |
| 14 Indexed | 2 | 32-63 indices; instances |
| 15 Program | 2 | 8-15 row of the table; the number of the program |

Slots: 0 screen, 1 colour and 2 depth with 4 samples, 3 shadow map, 4 to 12 the passes of a scene shown with letters, 13 to 18 the steps of the blur. A pass begins with no state: a pipeline, `Raster` and all buffers come again.

`bytes` starts with the 1024 bytes of uniforms. Then come records of 80 bytes for each instance, 64-byte joints, and the records of panels, grass, particles, emitters, materials and letters. The file never reads them, it only binds ranges.

## A row of the table of pipelines

Split by spaces: vertex function, fragment function or `-`, formats of two colours and of the depth, samples, four blend factors, the bytes of a record in vertex buffers 0 to 3 and in fragment buffers 0 to 4 (0 is not read), bits of the textures, bits of the samplers, and the vertex buffer that has one record for each instance (8 is a strip whose buffers are one record for all, 9 is none). A star stands for a function of a document: `LOOM_MATERIAL`, or `LOOM_PLACE` with `LOOM_INSTANCE`. If the document isn't trusted as much as the app, its text is always the one that Rust writes from the checked program.

## What is refused

Rust checks the list before it leaves (`metal::check`), and the file checks the same again and shows nothing if one point fails:
- an unknown kind, a list that ends inside a command, a draw outside a pass, a pass that is not closed;
- a side that is 0 or above 16384, a format or a sample count that is not in the list above;
- a pass whose targets are missing, repeat, or differ in size or samples; a depth format in the place of a colour; a target of one pass that has to be loaded or kept; a pipeline made for other formats;
- a scissor outside its target;
- a buffer whose offset + records x size is above the length of `bytes`, or whose offset is not a multiple of 16;
- a draw with a buffer whose records have another size than its shaders read, with more instances than its buffer has records, with more indices than its mesh has, or with a mesh of the other kind;
- a draw before everything that its pipeline reads is bound; a texture that the same pass draws into;
- a program that is not built or was made for another row; a strip with a pipeline that draws triangles, or triangles with one that draws strips;
- a number of a mesh or a picture that is not kept; a mesh whose index points past its corners.

A scene without shadows has a shadow map of one point, so every texture that a shader names is there.
