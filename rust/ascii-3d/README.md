# Loom ASCII 3D

This crate computes portable ASCII tables and RGBA images. It has no dependencies.
The Rust page draws its `.ascii` scenes with it.

## Data

Use `Config::normalized` on numeric settings from a document.
`Grid::desktop` fits the grid and scene to the remaining byte budget.
`Grid::fine_rects` takes projected rectangles in normalized coordinates.

`Frame` borrows RGBA pixels, depth values and four info bytes per pixel
(distance, style, node set and facing). The raster dimensions are limited to
16,384 per axis. Depth is required for edges or outlines. The first eight
node sets and tints drive analysis. Set entries hold exposure, fill, edge
suppression and detail. Tints are Oklab plus strength. Packed colours store
red in the low byte.

Call `Analyzer::analyze_cells` for the coarse grid alone. It traces only
sampled rows and keeps eight rows of edge codes per band. On machines with two or more cores,
a grid with at least 1,024 cells and two rows uses two bands. Above 4,096
cells it uses one band per 2,048 cells, rounded up, limited by available
parallelism, the row count and a maximum of eight bands. The caller takes
the top band. Each helper has its own reusable edge buffers and reads the
original raster across band boundaries for the blur and gradient. The bands
write disjoint rows.
When the grid uses at most one third of a row, only sampled columns need a gradient.
`Analyzer::analyze_detail` adds fine cells from the same eight rows. It traces
the full map only if they sample other rows or columns. For the full edge map,
call `Analyzer::analyze`. All take glyph counts after font filtering
and an output slice of exactly `cols * rows` cells. Each eight-byte
cell holds RGB ink, the glyph index, RGB paper and a mode byte (0 ordinary,
1 divided, 2 plain). The full table borrows the output, the edge map
and detail cells in parent order, then row order. Pass fine glyph counts
to refine up to 4,096 marked parents at levels two to four.

`Composer::compose` uses those cells and the supplied alpha masks. Each
atlas holds consecutive row-major slots in glyph order. Missing glyphs
have zero coverage. The caller supplies four bytes per output pixel.
Keep the analyzer, composer and output buffers across frames. Scratch
storage grows on demand. After a full analysis the analyzer retains
space for the full edge map. A standalone coarse analyzer needs only
eight rows of codes per band.

## Shortcuts

Five all-sky rows out of eight guarantee a sky majority in each cell.
A tie still needs the edge votes. On smooth rows the gradient filter
requires equal depth bits, no active detail and matching high bits of
the facing values across the neighbourhood. Each facing value then
differs by at most 1/16. Each Sobel component is at most 4/16, so the
magnitude stays below 0.55. Other neighbourhoods use the full test.
Angles near a direction boundary still go through `atan2`.

The coarse pass takes 48 samples. Each count fits in one byte of a
packed counter. Repeated columns contribute the same number of colour
additions in the same order. The previous colour is reused only when
the input bits match. Each display lookup uses the high bits of a float
to select a bucket. A comparison of the low bits handles the one possible
byte transition in that bucket. Tests check both sides of the transitions.

The ordinary compositor prepares masks by scanline for cells of at most
1,024 pixels. It blends adjacent paper rows before applying the ink.
A row with no active glyphs needs only paper. Fine cells are painted over
the finished row. Crisp cells can share a
finished span if the cells are equal and no position-dependent effect
applies. Plain cells sample the raster at their own coordinates.
`unit_blend` requires zero vignette and no level quantization.
The general path clamps scaled colours, including at cropped corners.

## Checks

Run from this directory with Rust and Swift installed.

```sh
cargo test --release
cargo fmt --check
cargo clippy --all-targets -- -D warnings
python3 -B compare.py ./scratch
```

The driver reads the pre-switch ASCII files and their Swift tests from Git at
d39f8946, including the neutral-gray tint and cropped vignette fixes from #4019.
A shallow checkout needs that commit.
It captures inputs while running the cell, fast path and reference tests.
It also exercises seeded pictures, malformed buffers, numeric limits and
layout budgets. The numeric tests extract the Swift assignments and use
plain scalars in place of runtime values. Rust compares every edge byte,
cell, output pixel and layout result.

The reference uses the portable test harness without XCTest.

Swift takes its cube root from the C library, and the last bit of `cbrtf` is not the same in all of them.
`f32::cbrt` is no way out: on Windows it is the function of the system too. The crate has a cube root of
its own, a few additions, multiplications and divisions that give the nearest number on every system.
The reference rounds a cube root of double precision. Everything else is the Swift source as it is.
A second run uses the cube root of the system and counts the cells that change.

## Linux benchmark

```sh
python3 -B benchmark.py ./scratch --runs 9
python3 -B benchmark.py ./scratch --runs 9 --noise
```

Choose a free core. The default picture has gradients, sky and
several surface styles. The noise option varies RGB, depth and facing
per pixel. Each run discards two warmups and takes the median of three
calls each for `analyze_cells` with edges and drawing with 6×10 masks.
The driver alternates process order, compares all cell and RGBA bytes
and reports medians across runs. Swift supplies the same deterministic mask atlas to both programs.
Peak RSS includes the executable, runtime, raster, scratch storage, table
and RGBA image. Generation of inputs and file I/O are outside the timers.
